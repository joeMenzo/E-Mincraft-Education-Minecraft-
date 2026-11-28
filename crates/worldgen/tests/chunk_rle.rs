use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use emc_core::schemas::CoverageReport;
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use emc_worldgen::chunks::{decode_rle, generate_region_chunks};
use emc_worldgen::layout::ChapterSpec;
use emc_worldgen::placement::KuPlacementInput;
use emc_worldgen::{build_world_manifest, WorldBuildInput};

#[test]
fn test_chunk_rle_roundtrip_and_under_24kb_budget() {
    let input = WorldBuildInput {
        world_id: "w_rle".to_string(),
        document_id: "doc_rle".to_string(),
        document_title: "RLE Test".to_string(),
        seed: WorldSeed::from_u32(0x9f27_c0de),
        decoration_nonce: 0,
        pipeline_version: "1.0.0".to_string(),
        mini_world: false,
        theme: WorldTheme::ClassicOverworld,
        coverage: CoverageReport {
            pages_total: Some(10),
            sections_total: 4,
            covered: 4,
            exclusions: vec![],
            banner_text: None,
        },
        chapters: vec![ChapterSpec {
            chapter_ref: "ch_1".to_string(),
            title: "Chapter 1".to_string(),
            heading_refs: vec!["h_1_1".to_string()],
        }],
        kus: vec![KuPlacementInput {
            ku_id: "ku_1".to_string(),
            chapter_ref: None,
            region_index: 0,
            is_advanced: false,
            is_formula: false,
            is_example_story: false,
        }],
    };

    let (manifest, heightmap) = build_world_manifest(&input);
    let chunks = generate_region_chunks(
        input.seed,
        0,
        &heightmap,
        &manifest.regions[0],
        &manifest.placements,
    );
    assert!(!chunks.is_empty());

    for chunk in chunks {
        assert!(chunk.rle_base64.len() < 24_000);
        let raw = BASE64.decode(&chunk.rle_base64).unwrap();
        let voxels = decode_rle(&raw);
        assert_eq!(voxels.len(), 16 * 16 * 64);
    }
}
