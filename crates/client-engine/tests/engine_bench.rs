//! Phase 2 Engine verification & 128x128 benchmark proof (M0 exit criterion, FR-403/405/406).

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use emc_core::schemas::{
    ChunkPayload, CoverageReportDto, CurriculumBlockType, Placement, RegionManifest, RuneDoorGate,
    SpawnPoint, ValidationSummary, WorldManifest,
};
use emc_core::world_math::WorldDimensions;
use emc_core::ToolTier;
use emc_engine::{
    break_duration_ms, decode_chunk_payload, greedy_mesh_halo_slab, pick_column_block,
    raycast_voxel, DecodedChunk, Frustum, SimEvent, VoxelId, WorldSimulation, WorldState,
};
use glam::Vec3;
use std::time::Instant;

fn make_128x128_fixture_manifest() -> WorldManifest {
    WorldManifest {
        world_id: "w_bench_128".to_string(),
        document_id: "doc_bench_128".to_string(),
        seed: "9f27c0de".to_string(),
        seed_display: Some("9F27C0DE".to_string()),
        decoration_nonce: 0,
        pipeline_version: "1.0.0".to_string(),
        mini_world: false,
        mini_world_notice: None,
        size: WorldDimensions {
            x: 128,
            z: 128,
            y: 64,
        },
        theme: "classic_overworld".to_string(),
        spawn: SpawnPoint {
            x: 64,
            y: 35,
            z: 64,
            structure: "library_hub".to_string(),
            document_title: Some("Benchmark World".to_string()),
        },
        coverage: CoverageReportDto {
            pages_total: Some(50),
            sections_total: 42,
            covered: 42,
            exclusions: vec![],
            banner_text: None,
        },
        regions: vec![RegionManifest {
            id: "r1".to_string(),
            name: "Forest of Cells".to_string(),
            signpost_line: Some("Explore the fundamentals.".to_string()),
            chapter_ref: "ch_1".to_string(),
            biome: "meadow_hills".to_string(),
            polygon: vec![[0, 0], [127, 0], [127, 127], [0, 127]],
            gate: RuneDoorGate {
                gate_type: "rune_door".to_string(),
                requires_learned_pct: 0,
                at: [60, 40],
            },
            landmarks: vec![],
            beacon_plaza: [64, 60],
            streamed_ready: true,
        }],
        placements: vec![Placement::KuCluster {
            ku_id: "ku_light".to_string(),
            block: CurriculumBlockType::KnowledgeOre,
            cluster: vec![[64, 34, 61], [65, 34, 61], [64, 34, 60]],
        }],
        validation: ValidationSummary {
            min_size_ok: true,
            all_kus_placed: true,
            all_reachable: true,
        },
    }
}

fn populate_128x128_world(ws: &mut WorldState) {
    for cz in 0..8 {
        for cx in 0..8 {
            let mut ch = DecodedChunk::new_empty(cx, cz);
            for lx in 0..16 {
                for lz in 0..16 {
                    let wx = cx * 16 + lx as i32;
                    let wz = cz * 16 + lz as i32;
                    let is_border = wx == 0 || wz == 0 || wx == 127 || wz == 127;
                    let surf_y = 32 + ((wx / 8 + wz / 8) % 3) as usize;
                    for y in 0..=surf_y {
                        let v = if is_border || y == 0 {
                            VoxelId::BorderBedrock
                        } else if y < surf_y - 3 {
                            VoxelId::DeepslateBlock
                        } else if y < surf_y - 1 {
                            VoxelId::StoneBlock
                        } else if y == surf_y - 1 {
                            VoxelId::DirtBlock
                        } else {
                            VoxelId::GrassBlock
                        };
                        ch.set(lx, y, lz, v);
                    }
                }
            }
            ws.chunks.insert((cx, cz), ch);
        }
    }
}

#[test]
fn test_rle_decode_matches_wire_format() {
    // 10 air, 4 grass_block, rest air
    let mut rle = Vec::new();
    rle.push(0u8);
    rle.extend_from_slice(&10u16.to_le_bytes());
    rle.push(1u8);
    rle.extend_from_slice(&4u16.to_le_bytes());
    let payload = ChunkPayload {
        cx: 1,
        cz: 2,
        palette: vec!["air".to_string(), "grass_block".to_string()],
        rle_base64: BASE64.encode(&rle),
    };
    let decoded = decode_chunk_payload(&payload).expect("valid RLE decode");
    assert_eq!(decoded.get(0, 9, 0), VoxelId::Air);
    assert_eq!(decoded.get(0, 10, 0), VoxelId::GrassBlock);
    assert_eq!(decoded.get(0, 13, 0), VoxelId::GrassBlock);
    assert_eq!(decoded.get(0, 14, 0), VoxelId::Air);
}

#[test]
fn test_128x128_greedy_meshing_and_60fps_frame_budget() {
    let manifest = make_128x128_fixture_manifest();
    let mut sim = WorldSimulation::from_manifest(&manifest);
    populate_128x128_world(&mut sim.world);
    sim.world.apply_manifest_overlay(&manifest, None);

    // 1. Greedy mesh all 64 chunks of the 128x128x64 world and verify speed & VRAM compactness
    let t_mesh = Instant::now();
    let mut total_quads = 0usize;
    let mut total_bytes = 0usize;
    let mut aabbs = Vec::with_capacity(64);
    for cz in 0..8 {
        for cx in 0..8 {
            let slab = sim.world.extract_halo_slab(cx, cz);
            let mesh = greedy_mesh_halo_slab(cx, cz, 1, &slab, false);
            total_quads += mesh.quad_count;
            total_bytes += mesh.opaque_vertices.len() * 8 + mesh.opaque_indices.len() * 4;
            aabbs.push((mesh.aabb_min, mesh.aabb_max));
        }
    }
    let mesh_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;
    assert!(total_quads > 64, "world has visible geometry");
    assert!(
        total_bytes < 10 * 1024 * 1024,
        "128x128 world mesh VRAM ({total_bytes} bytes) must fit well under 10 MB"
    );

    // 2. Simulate 120 frames of physics + raycast + frustum culling -> must stay well under 16.6 ms/frame (60 fps)
    sim.input.forward = true;
    let t_sim = Instant::now();
    let mut culled_count = 0usize;
    for _ in 0..120 {
        let _ = sim.step(1.0 / 60.0);
        let vp = sim.player.proj_matrix(16.0 / 9.0, 128.0) * sim.player.view_matrix();
        let frustum = Frustum::from_view_proj(vp);
        for &(min, max) in &aabbs {
            if !frustum.intersects_aabb(min, max) {
                culled_count += 1;
            }
        }
    }
    let avg_frame_ms = (t_sim.elapsed().as_secs_f64() * 1000.0) / 120.0;
    assert!(
        culled_count > 0,
        "Frustum culling must cull chunks outside camera view"
    );
    assert!(
        avg_frame_ms < 4.0,
        "Main-thread sim+cull took {avg_frame_ms:.3} ms/frame (budget <4.0 ms for 60 fps); mesh 64 chunks={mesh_ms:.1} ms"
    );
}

#[test]
fn test_hold_to_break_tier_scaling_placement_and_cozy_respawn() {
    let manifest = make_128x128_fixture_manifest();
    let mut sim = WorldSimulation::from_manifest(&manifest);
    populate_128x128_world(&mut sim.world);
    sim.world.apply_manifest_overlay(&manifest, None);

    // Tier speed scaling (FR-405)
    let wood_ms = break_duration_ms(VoxelId::KnowledgeOre, ToolTier::Wooden);
    let stone_ms = break_duration_ms(VoxelId::KnowledgeOre, ToolTier::Stone);
    let iron_ms = break_duration_ms(VoxelId::KnowledgeOre, ToolTier::Iron);
    let diamond_ms = break_duration_ms(VoxelId::KnowledgeOre, ToolTier::Diamond);
    assert!(wood_ms > stone_ms && stone_ms > iron_ms && iron_ms > diamond_ms);

    // Placement rules (FR-406): ores rejected, decoratives & beacons allowed
    assert!(sim.try_place_block([62, 36, 62], "knowledge_ore").is_err());
    assert!(sim
        .try_place_block([62, 36, 62], "insight_crystal")
        .is_err());
    assert!(sim.try_place_block([62, 36, 62], "oak_planks").is_ok());
    assert!(sim
        .try_place_block([63, 36, 62], "beacon_of_recall")
        .is_ok());

    // Raycast hits the Knowledge Ore cluster stamped at [64, 34, 61]
    let hit = raycast_voxel(
        &sim.world,
        Vec3::new(64.5, 34.5, 63.5),
        Vec3::new(0.0, 0.0, -1.0),
        5.0,
    )
    .expect("raycast hits knowledge ore");
    assert_eq!(hit.voxel, VoxelId::KnowledgeOre);
    assert_eq!(
        hit.binding.as_ref().and_then(|b| b.ku_id.as_deref()),
        Some("ku_light")
    );

    // 2D Expedition Map pick + hold-to-break completes the identical break event!
    sim.player.position = Vec3::new(64.5, 35.0, 62.5);
    let tgt_2d = pick_column_block(&sim, 64, 61).expect("2D pick finds knowledge ore");
    assert_eq!(tgt_2d.voxel, VoxelId::KnowledgeOre);
    let mut broke = false;
    for _ in 0..60 {
        let evs = sim.step_2d_break(Some(tgt_2d.clone()), true, 0.04);
        if evs.iter().any(|e| matches!(e, SimEvent::BlockBroken(_))) {
            broke = true;
            break;
        }
    }
    assert!(
        broke,
        "2D hold-to-break must complete breaking Knowledge Ore"
    );
    assert_eq!(sim.world.get_voxel(64, 34, 61), VoxelId::Air);

    // Cozy respawn (FR-403): falling below y=-4 teleports to Beacon without penalty
    sim.player.position = Vec3::new(64.5, -5.0, 64.5);
    let evs = sim.step(0.016);
    assert!(
        evs.iter()
            .any(|e| matches!(e, SimEvent::CozyRespawned { .. })),
        "Falling off world must trigger cozy Beacon respawn"
    );
    assert!(sim.player.position.y > 0.0);
}
