//! QA Suite 9 (Engine Microbenchmarks) — Pure-Rust statistical benchmarks (`NFR-03`)
//! Measures greedy meshing throughput, world simulation 60 fps / 30 fps Lite frame budgets,
//! and lexical/style gate latency with p50/p95 reporting.

use emc_core::gates::{verify_lexical_gate, verify_style_gate};
use emc_core::schemas::{
    CoverageReportDto, ReadingLevel, RegionManifest, RuneDoorGate, SpawnPoint, ValidationSummary,
    WorldManifest,
};
use emc_core::world_math::WorldDimensions;
use emc_engine::{greedy_mesh_halo_slab, DecodedChunk, Frustum, VoxelId, WorldSimulation};
use std::time::Instant;

fn bench_manifest() -> WorldManifest {
    WorldManifest {
        world_id: "w_perf".to_string(),
        document_id: "doc_perf".to_string(),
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
            document_title: Some("Perf World".to_string()),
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
            name: "Region 1".to_string(),
            signpost_line: None,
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
fn nfr03_bench_greedy_meshing_and_60fps_frame_budget_p95() {
    let manifest = bench_manifest();
    let mut sim = WorldSimulation::from_manifest(&manifest);
    for cz in 0..8 {
        for cx in 0..8 {
            let mut ch = DecodedChunk::new_empty(cx, cz);
            for lx in 0..16 {
                for lz in 0..16 {
                    let sy = 32 + ((cx * 16 + lx as i32 + cz * 16 + lz as i32) % 3) as usize;
                    for y in 0..=sy {
                        ch.set(
                            lx,
                            y,
                            lz,
                            if y == sy {
                                VoxelId::GrassBlock
                            } else {
                                VoxelId::StoneBlock
                            },
                        );
                    }
                }
            }
            sim.world.chunks.insert((cx, cz), ch);
        }
    }

    // 1. Greedy mesh per-chunk timing distribution
    let mut chunk_us = Vec::with_capacity(64);
    let mut aabbs = Vec::with_capacity(64);
    for cz in 0..8 {
        for cx in 0..8 {
            let slab = sim.world.extract_halo_slab(cx, cz);
            let t0 = Instant::now();
            let mesh = greedy_mesh_halo_slab(cx, cz, 1, &slab, false);
            chunk_us.push(t0.elapsed().as_micros());
            aabbs.push((mesh.aabb_min, mesh.aabb_max));
        }
    }
    chunk_us.sort_unstable();
    let mesh_p50_ms = chunk_us[31] as f64 / 1000.0;
    let mesh_p95_ms = chunk_us[60] as f64 / 1000.0;

    // 2. 240 frames main-thread sim + frustum cull budget (< 16.6ms for 60 fps, < 33.3ms Lite)
    let mut frame_us = Vec::with_capacity(240);
    sim.input.forward = true;
    for _ in 0..240 {
        let t0 = Instant::now();
        let _ = sim.step(1.0 / 60.0);
        let vp = sim.player.proj_matrix(16.0 / 9.0, 128.0) * sim.player.view_matrix();
        let frustum = Frustum::from_view_proj(vp);
        let mut vis = 0usize;
        for &(min, max) in &aabbs {
            if frustum.intersects_aabb(min, max) {
                vis += 1;
            }
        }
        assert!(vis <= 64);
        frame_us.push(t0.elapsed().as_micros());
    }
    frame_us.sort_unstable();
    let frame_p50_ms = frame_us[119] as f64 / 1000.0;
    let frame_p95_ms = frame_us[227] as f64 / 1000.0;
    eprintln!(
        "[BENCH NFR-03] greedy_mesh p50={mesh_p50_ms:.2}ms p95={mesh_p95_ms:.2}ms | sim+cull frame p50={frame_p50_ms:.3}ms p95={frame_p95_ms:.3}ms (budget <16.6ms)"
    );
    assert!(
        frame_p95_ms < 16.6,
        "NFR-03 breach: main-thread p95 {frame_p95_ms:.3}ms >= 16.6ms (60 fps)"
    );
}

#[test]
fn nfr03_bench_cpu_gates_under_5ms_per_ku() {
    let source = vec![
        "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy."
            .to_string(),
    ];
    let cand = "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water apart — releasing the oxygen you're breathing right now — and charges two carrier molecules, ATP and NADPH.";
    let wl = vec![
        "thylakoid".to_string(),
        "ATP".to_string(),
        "NADPH".to_string(),
    ];

    let mut samples_us = Vec::with_capacity(200);
    for _ in 0..200 {
        let t0 = Instant::now();
        let _ = verify_lexical_gate(cand, &source, &wl);
        let _ = verify_style_gate(cand, ReadingLevel::Grade8, 0.4);
        samples_us.push(t0.elapsed().as_micros());
    }
    samples_us.sort_unstable();
    let p95_ms = samples_us[189] as f64 / 1000.0;
    eprintln!("[BENCH ADR-003] lexical+style CPU gate p95={p95_ms:.3}ms (budget <5ms)");
    assert!(p95_ms < 5.0, "CPU gates p95 {p95_ms:.3}ms exceeded 5ms");
}
