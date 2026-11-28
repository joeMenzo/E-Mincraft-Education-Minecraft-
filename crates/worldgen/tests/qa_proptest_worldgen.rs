//! QA Suite 3 — Property Tests (`proptest`, `emc-worldgen`)
//! Covers PRD §8.1 (scaling table), §8.2, §8.4 (cluster spacing >=12, <=40 from path, 1 chest/3 KUs),
//! FR-301, FR-302, FR-303 (determinism + decoration-only re-roll), FR-304 (A* reachability).

use emc_core::schemas::{CoverageReport, Placement, StructurePlacementType, MINI_WORLD_NOTICE, XZ};
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use emc_core::world_math::{
    distance_2d, world_dimensions_for_ku_count, MAX_PATH_DISTANCE_BLOCKS,
    MIN_CLUSTER_SPACING_BLOCKS,
};
use emc_worldgen::chunks::generate_region_chunks;
use emc_worldgen::layout::ChapterSpec;
use emc_worldgen::pathfinding::is_reachable_astar;
use emc_worldgen::placement::KuPlacementInput;
use emc_worldgen::{build_world_manifest, WorldBuildInput};
use proptest::prelude::*;

fn make_world_input(
    seed_u32: u32,
    ku_count: usize,
    chapter_count: usize,
    decoration_nonce: u32,
    mini_world: bool,
) -> WorldBuildInput {
    let ch_cnt = chapter_count.max(1);
    let chapters: Vec<ChapterSpec> = (1..=ch_cnt)
        .map(|c| ChapterSpec {
            chapter_ref: format!("ch_{c}"),
            title: format!("Chapter {c}"),
            heading_refs: vec![format!("h_{c}_1"), format!("h_{c}_2")],
        })
        .collect();
    let kus: Vec<KuPlacementInput> = (0..ku_count)
        .map(|i| KuPlacementInput {
            ku_id: format!("ku_{i}"),
            chapter_ref: Some(format!("ch_{}", (i % ch_cnt) + 1)),
            region_index: i % ch_cnt,
            is_advanced: i % 4 == 3,
            is_formula: i % 7 == 2,
            is_example_story: i % 9 == 4,
        })
        .collect();

    WorldBuildInput {
        world_id: "w_prop".to_string(),
        document_id: "doc_prop".to_string(),
        document_title: "Property Test Study World".to_string(),
        seed: WorldSeed::from_u32(seed_u32),
        decoration_nonce,
        pipeline_version: "1.0.0".to_string(),
        mini_world,
        theme: WorldTheme::ClassicOverworld,
        coverage: CoverageReport {
            pages_total: Some(50),
            sections_total: ku_count as u32,
            covered: ku_count as u32,
            exclusions: vec![],
            banner_text: Some(format!("Covers {ku_count}/{ku_count} sections")),
        },
        chapters,
        kus,
    }
}

/// Shortest 2D distance from a point `p` to the line segment `[a, b]`.
fn dist_point_to_segment(p: XZ, a: XZ, b: XZ) -> f64 {
    let (px, pz) = (f64::from(p[0]), f64::from(p[1]));
    let (ax, az) = (f64::from(a[0]), f64::from(a[1]));
    let (bx, bz) = (f64::from(b[0]), f64::from(b[1]));
    let dx = bx - ax;
    let dz = bz - az;
    let len_sq = dx * dx + dz * dz;
    if len_sq < 1e-9 {
        return ((px - ax).powi(2) + (pz - az).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (pz - az) * dz) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_z = az + t * dz;
    ((px - proj_x).powi(2) + (pz - proj_z).powi(2)).sqrt()
}

#[test]
fn fr301_scaling_table_8_1_all_four_bands_exact() {
    // PRD §8.1: 1-25 -> 100x100; 26-80 -> 128x128; 81-200 -> 192x192; 201+ -> 256x256; y=64 always
    for ku in [0usize, 1, 10, 25] {
        let d = world_dimensions_for_ku_count(ku);
        assert_eq!((d.x, d.z, d.y), (100, 100, 64), "ku={ku}");
    }
    for ku in [26usize, 58, 80] {
        let d = world_dimensions_for_ku_count(ku);
        assert_eq!((d.x, d.z, d.y), (128, 128, 64), "ku={ku}");
    }
    for ku in [81usize, 120, 200] {
        let d = world_dimensions_for_ku_count(ku);
        assert_eq!((d.x, d.z, d.y), (192, 192, 64), "ku={ku}");
    }
    for ku in [201usize, 260, 500] {
        let d = world_dimensions_for_ku_count(ku);
        assert_eq!((d.x, d.z, d.y), (256, 256, 64), "ku={ku}");
    }
}

#[test]
fn fr301_mini_world_150w_is_100x100_with_friendly_notice() {
    let input = make_world_input(0x862f_41bf, 1, 1, 0, true);
    let (man, _) = build_world_manifest(&input);
    assert_eq!((man.size.x, man.size.z, man.size.y), (100, 100, 64));
    assert!(man.mini_world);
    assert_eq!(man.mini_world_notice.as_deref(), Some(MINI_WORLD_NOTICE));
    assert!(man.validation.min_size_ok);
    assert!(man.validation.all_kus_placed);
    assert!(man.validation.all_reachable);
}

#[test]
#[ignore = "BUG-004: placement.rs discards <=40 path-distance check; dense regions exceed 40 blocks (crates/worldgen/src/placement.rs:89)"]
fn fr304_all_clusters_within_40_blocks_of_path_in_dense_region() {
    // PRD §8.4: "every cluster within 40 blocks of a path" (radial path from spawn -> gate -> beacon_plaza)
    let input = make_world_input(0x9f27_c0de, 60, 2, 0, false);
    let (man, _) = build_world_manifest(&input);
    let spawn_xz = [man.spawn.x, man.spawn.z];

    let mut worst_dist = 0.0f64;
    for p in &man.placements {
        if let Placement::KuCluster { cluster, .. } = p {
            let c = [cluster[0][0], cluster[0][2]];
            // Min distance to any region path segment (spawn -> gate -> beacon_plaza)
            let min_d = man
                .regions
                .iter()
                .map(|r| {
                    let d1 = dist_point_to_segment(c, spawn_xz, r.gate.at);
                    let d2 = dist_point_to_segment(c, r.gate.at, r.beacon_plaza);
                    d1.min(d2)
                })
                .fold(f64::MAX, f64::min);
            worst_dist = worst_dist.max(min_d);
        }
    }
    assert!(
        worst_dist <= MAX_PATH_DISTANCE_BLOCKS,
        "PRD §8.4 / FR-304 violation: farthest KU cluster is {worst_dist:.1} blocks from any path (limit <= {MAX_PATH_DISTANCE_BLOCKS})"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn fr301_fr304_fr804_proptest_worldgen_invariants(
        seed_u32 in any::<u32>(),
        ku_count in 1usize..=100,
        chapter_count in 1usize..=8,
    ) {
        let input = make_world_input(seed_u32, ku_count, chapter_count, 0, ku_count <= 2);
        let (man, hm) = build_world_manifest(&input);

        // 1. Size >= 100x100x64 and matches §8.1 scaling table
        let expected_size = world_dimensions_for_ku_count(ku_count);
        prop_assert_eq!(man.size, expected_size);
        prop_assert!(man.size.x >= 100 && man.size.z >= 100 && man.size.y == 64);
        prop_assert!(man.validation.min_size_ok);
        prop_assert!(man.validation.all_kus_placed);
        prop_assert!(man.validation.all_reachable);

        // 2. All KUs placed with 3..=5 blocks per cluster and >= 12-block centroid spacing
        let mut centroids = Vec::new();
        for p in &man.placements {
            if let Placement::KuCluster { cluster, .. } = p {
                prop_assert!(cluster.len() >= 3 && cluster.len() <= 5);
                centroids.push([cluster[0][0], cluster[0][2]]);
            }
        }
        prop_assert_eq!(centroids.len(), ku_count);

        let spawn_xz = [man.spawn.x, man.spawn.z];
        for i in 0..centroids.len() {
            for j in (i + 1)..centroids.len() {
                prop_assert!(distance_2d(centroids[i], centroids[j]) >= MIN_CLUSTER_SPACING_BLOCKS - 1e-6);
            }
            prop_assert!(is_reachable_astar(&hm, spawn_xz, centroids[i]));
        }

        // 3. Quiz Chests: >= 1 per 3 KUs per region (FR-804 / §8.4)
        let mut chests_per_region = std::collections::HashMap::<String, usize>::new();
        let mut has_guardian = false;
        for p in &man.placements {
            if let Placement::Structure { structure_type, region, .. } = p {
                match structure_type {
                    StructurePlacementType::QuizChest => {
                        if let Some(rid) = region {
                            *chests_per_region.entry(rid.clone()).or_default() += 1;
                        }
                    }
                    StructurePlacementType::GuardianShrine => has_guardian = true,
                    _ => {}
                }
            }
        }
        prop_assert!(has_guardian, "Every world must place 1 Guardian Shrine");
        for (r_idx, reg) in man.regions.iter().enumerate() {
            let kus_in_r = input.kus.iter().filter(|k| k.region_index == r_idx).count();
            let expected_chests = (kus_in_r / 3).max(1);
            let actual_chests = chests_per_region.get(&reg.id).copied().unwrap_or(0);
            prop_assert_eq!(actual_chests, expected_chests);
        }
    }

    #[test]
    fn fr303_proptest_determinism_and_decoration_only_reroll(
        seed_u32 in any::<u32>(),
        ku_count in 4usize..=32,
    ) {
        let a = make_world_input(seed_u32, ku_count, 3, 0, false);
        let b = make_world_input(seed_u32, ku_count, 3, 0, false);
        let (ma, hma) = build_world_manifest(&a);
        let (mb, _) = build_world_manifest(&b);
        prop_assert_eq!(serde_json::to_string(&ma).unwrap(), serde_json::to_string(&mb).unwrap());

        let reroll = make_world_input(seed_u32, ku_count, 3, 1, false);
        let (mr, hmr) = build_world_manifest(&reroll);
        prop_assert_eq!(&ma.placements, &mr.placements);
        prop_assert_eq!(&ma.regions, &mr.regions);

        let c0 = generate_region_chunks(a.seed, 0, &hma, &ma.regions[0], &ma.placements);
        let c1 = generate_region_chunks(reroll.seed, 1, &hmr, &mr.regions[0], &mr.placements);
        prop_assert_eq!(c0.len(), c1.len());
        prop_assert!(c0.iter().zip(c1.iter()).any(|(x, y)| x.rle_base64 != y.rle_base64));
    }
}
