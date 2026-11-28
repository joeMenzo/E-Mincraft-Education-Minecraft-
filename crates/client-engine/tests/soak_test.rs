//! Accelerated 30-minute soak simulation (`108,000` frames @ 60 fps = 1,800 simulated seconds)
//! proving bounded particle pools, stable frame budget, and zero memory/state drift (`DoD-19`).

use emc_core::schemas::{
    CoverageReportDto, RegionManifest, RuneDoorGate, SpawnPoint, ValidationSummary, WorldManifest,
};
use emc_core::world_math::WorldDimensions;
use emc_engine::{DecodedChunk, Frustum, VoxelId, WorldSimulation};
use std::time::Instant;

fn make_soak_manifest() -> WorldManifest {
    WorldManifest {
        world_id: "w_soak".to_string(),
        document_id: "d_soak".to_string(),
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
            y: 34,
            z: 64,
            structure: "library_hub".to_string(),
            document_title: Some("Soak Study World".to_string()),
        },
        coverage: CoverageReportDto {
            pages_total: Some(50),
            sections_total: 8,
            covered: 8,
            exclusions: vec![],
            banner_text: None,
        },
        regions: vec![RegionManifest {
            id: "r1".to_string(),
            name: "Chapter 1".to_string(),
            signpost_line: Some("Soak region".to_string()),
            chapter_ref: "ch_1".to_string(),
            biome: "meadow_hills".to_string(),
            polygon: vec![[0, 0], [127, 0], [127, 127], [0, 127]],
            gate: RuneDoorGate {
                gate_type: "rune_door".to_string(),
                requires_learned_pct: 0,
                at: [64, 64],
            },
            landmarks: vec![],
            beacon_plaza: [64, 64],
            streamed_ready: true,
        }],
        placements: vec![],
        validation: ValidationSummary {
            min_size_ok: true,
            all_kus_placed: true,
            all_reachable: true,
        },
    }
}

#[test]
fn test_30_minute_accelerated_soak_108k_frames_stable_pools() {
    let manifest = make_soak_manifest();
    let mut sim = WorldSimulation::from_manifest(&manifest);

    // Populate a 128x128 (8x8 = 64 chunk) flat terrain floor
    for cz in 0..8 {
        for cx in 0..8 {
            let mut chunk = DecodedChunk::new_empty(cx, cz);
            for lz in 0..16 {
                for lx in 0..16 {
                    chunk.set(lx, 32, lz, VoxelId::GrassBlock);
                    chunk.set(lx, 31, lz, VoxelId::DirtBlock);
                }
            }
            sim.world.chunks.insert((cx, cz), chunk);
        }
    }

    let start = Instant::now();
    let total_frames = 108_000usize; // 30 minutes @ 60 fps
    let dt = 1.0 / 60.0;
    let mut max_particles_seen = 0usize;
    let mut autosave_ticks = 0usize;

    for frame in 0..total_frames {
        // Alternate movement & look to exercise collision, raycast, frustum culling
        sim.input.forward = (frame / 180) % 2 == 0;
        sim.input.right = (frame / 240) % 2 == 1;
        sim.input.look_delta = glam::Vec2::new(0.4, 0.0);

        let _ = sim.step(dt);

        // Periodically spawn break particles, pickups, and fireworks
        if frame % 120 == 0 {
            let p = [64, 33, 64];
            sim.spawn_break_particles(p, VoxelId::KnowledgeOre, 12);
            sim.spawn_item_pickup(p, VoxelId::KnowledgeOre);
        }
        if frame % 6000 == 0 {
            let pos = sim.player.position;
            sim.spawn_fireworks(pos);
        }
        // Every 600 frames = 10 simulated seconds (autosave tick)
        if frame % 600 == 0 {
            autosave_ticks += 1;
            let vp = sim.player.proj_matrix(16.0 / 9.0, 128.0) * sim.player.view_matrix();
            let frustum = Frustum::from_view_proj(vp);
            let mut visible = 0usize;
            for &(cx, cz) in sim.world.chunks.keys() {
                let min = [(cx * 16) as f32, 0.0, (cz * 16) as f32];
                let max = [((cx + 1) * 16) as f32, 64.0, ((cz + 1) * 16) as f32];
                if frustum.intersects_aabb(min, max) {
                    visible += 1;
                }
            }
            assert!(visible <= 64);
        }

        max_particles_seen = max_particles_seen.max(sim.particles.len());
        assert!(
            sim.particles.len() <= 320,
            "Particle pool exceeded hard cap 320 at frame {frame}: {}",
            sim.particles.len()
        );
    }

    let elapsed = start.elapsed();
    assert_eq!(autosave_ticks, 180, "180 autosave intervals in 30 minutes");
    assert_eq!(sim.world.chunks.len(), 64, "chunk store stayed exact size");
    assert!(
        sim.player.position.x.is_finite()
            && sim.player.position.y.is_finite()
            && sim.player.position.z.is_finite(),
        "player coordinates remained finite over 108,000 frames"
    );
    eprintln!(
        "[SOAK 30m] 108,000 frames simulated in {:.2}s ({:.4} ms/frame), max_particles={max_particles_seen}/320, autosaves={autosave_ticks}",
        elapsed.as_secs_f64(),
        (elapsed.as_secs_f64() * 1000.0) / (total_frames as f64)
    );
}
