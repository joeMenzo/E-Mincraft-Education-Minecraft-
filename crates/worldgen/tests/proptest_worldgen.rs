use emc_core::schemas::{CoverageReport, Placement};
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use emc_core::world_math::{distance_2d, MIN_CLUSTER_SPACING_BLOCKS};
use emc_worldgen::chunks::generate_region_chunks;
use emc_worldgen::layout::ChapterSpec;
use emc_worldgen::pathfinding::is_reachable_astar;
use emc_worldgen::placement::KuPlacementInput;
use emc_worldgen::{build_world_manifest, WorldBuildInput};
use proptest::prelude::*;

fn make_input(
    seed_u32: u32,
    ku_count: usize,
    chapter_count: usize,
    decoration_nonce: u32,
    mini_world: bool,
) -> WorldBuildInput {
    let chapters: Vec<ChapterSpec> = (1..=chapter_count.max(1))
        .map(|c| ChapterSpec {
            chapter_ref: format!("ch_{c}"),
            title: format!("Chapter {c}"),
            heading_refs: vec![format!("h_{c}_1"), format!("h_{c}_2")],
        })
        .collect();
    let kus: Vec<KuPlacementInput> = (0..ku_count)
        .map(|i| KuPlacementInput {
            ku_id: format!("ku_{i}"),
            chapter_ref: None,
            region_index: i % chapters.len(),
            is_advanced: i % 4 == 0,
            is_formula: i % 7 == 0,
            is_example_story: i % 9 == 0,
        })
        .collect();

    WorldBuildInput {
        world_id: "w_test".to_string(),
        document_id: "doc_test".to_string(),
        document_title: "Test Document".to_string(),
        seed: WorldSeed::from_u32(seed_u32),
        decoration_nonce,
        pipeline_version: "1.0.0".to_string(),
        mini_world,
        theme: WorldTheme::CrystalCavesLabs,
        coverage: CoverageReport {
            pages_total: Some(50),
            sections_total: 42,
            covered: 42,
            exclusions: vec![],
            banner_text: Some("Covers 42 / 42 sections (100% of 50 pages)".to_string()),
        },
        chapters,
        kus,
    }
}

#[test]
fn test_mini_world_150w_is_100x100() {
    let input = make_input(0x9f27_c0de, 1, 1, 0, true);
    let (manifest, _) = build_world_manifest(&input);
    assert_eq!(manifest.size.x, 100);
    assert_eq!(manifest.size.z, 100);
    assert_eq!(manifest.size.y, 64);
    assert!(manifest.mini_world);
    assert_eq!(
        manifest.mini_world_notice.as_deref(),
        Some("Small parchment, small quarry!")
    );
    assert!(manifest.validation.min_size_ok);
    assert!(manifest.validation.all_kus_placed);
    assert!(manifest.validation.all_reachable);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn proptest_worldgen_structure_mapping_and_all_clusters_reachable_astar(
        seed_u32 in any::<u32>(),
        ku_count in 1usize..=120,
        chapter_count in 1usize..=8,
    ) {
        let input = make_input(seed_u32, ku_count, chapter_count, 0, ku_count <= 2);
        let (manifest, heightmap) = build_world_manifest(&input);

        // 1. Minimum size >= 100x100x64 always
        prop_assert!(manifest.size.x >= 100);
        prop_assert!(manifest.size.z >= 100);
        prop_assert_eq!(manifest.size.y, 64);
        prop_assert!(manifest.validation.min_size_ok);
        prop_assert!(manifest.validation.all_kus_placed);
        prop_assert!(manifest.validation.all_reachable);

        // 2. All KUs placed with 3..=5 blocks per cluster and >= 12.0 block centroid spacing
        let mut centroids = Vec::new();
        for p in &manifest.placements {
            if let Placement::KuCluster { cluster, .. } = p {
                prop_assert!(cluster.len() >= 3 && cluster.len() <= 5);
                let first = cluster[0];
                centroids.push([first[0], first[2]]);
            }
        }
        prop_assert_eq!(centroids.len(), ku_count);

        for i in 0..centroids.len() {
            for j in (i + 1)..centroids.len() {
                let d = distance_2d(centroids[i], centroids[j]);
                prop_assert!(d >= MIN_CLUSTER_SPACING_BLOCKS - 1e-6);
            }
            // Verify A* foot reachability from spawn
            let spawn_xz = [manifest.spawn.x, manifest.spawn.z];
            prop_assert!(is_reachable_astar(&heightmap, spawn_xz, centroids[i]));
        }
    }

    #[test]
    fn proptest_determinism_and_reroll_isolation(
        seed_u32 in any::<u32>(),
        ku_count in 4usize..=30,
    ) {
        let input_a = make_input(seed_u32, ku_count, 3, 0, false);
        let input_b = make_input(seed_u32, ku_count, 3, 0, false);
        let (man_a, hm_a) = build_world_manifest(&input_a);
        let (man_b, _hm_b) = build_world_manifest(&input_b);

        // Same seed + inputs -> byte-identical manifest JSON
        let json_a = serde_json::to_string(&man_a).unwrap();
        let json_b = serde_json::to_string(&man_b).unwrap();
        prop_assert_eq!(json_a, json_b);

        // Decoration re-roll (nonce 1) keeps all curriculum placements & regions identical
        let input_reroll = make_input(seed_u32, ku_count, 3, 1, false);
        let (man_reroll, hm_reroll) = build_world_manifest(&input_reroll);
        prop_assert_eq!(&man_a.placements, &man_reroll.placements);
        prop_assert_eq!(&man_a.regions, &man_reroll.regions);

        // While chunk decoration voxels differ when decoration_nonce changes
        let chunks_0 = generate_region_chunks(
            input_a.seed,
            0,
            &hm_a,
            &man_a.regions[0],
            &man_a.placements,
        );
        let chunks_1 = generate_region_chunks(
            input_reroll.seed,
            1,
            &hm_reroll,
            &man_reroll.regions[0],
            &man_reroll.placements,
        );
        prop_assert_eq!(chunks_0.len(), chunks_1.len());
        let any_diff = chunks_0
            .iter()
            .zip(chunks_1.iter())
            .any(|(c0, c1)| c0.rle_base64 != c1.rle_base64);
        prop_assert!(any_diff);
    }
}
