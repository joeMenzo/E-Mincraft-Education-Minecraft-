use emc_worldgen::structures::build_library_hub;

#[test]
fn test_spawn_library_hub_structure() {
    let hub = build_library_hub(128, 128, "Photosynthesis & Cellular Energy");
    assert_eq!(hub.spawn.x, 64);
    assert_eq!(hub.spawn.y, 34);
    assert_eq!(hub.spawn.z, 64);
    assert_eq!(hub.spawn.structure, "library_hub");
    assert_eq!(
        hub.spawn.document_title.as_deref(),
        Some("Photosynthesis & Cellular Energy")
    );
    assert_eq!(hub.tutorial_signs.len(), 3);
}
