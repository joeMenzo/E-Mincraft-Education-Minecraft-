use emc_core::schemas::{
    KnowledgeUnitDto, MindMapPayload, MindMapSkipReason, QuizItemDto, WorldManifest,
};
use emc_core::theme::WorldTheme;

#[test]
fn test_prd_20_2_knowledge_unit_roundtrip_and_page_numbers_only() {
    let raw = r#"{
      "id": "ku_photosynthesis_light_reactions",
      "document_id": "doc_9f27",
      "node_id": "cn_112",
      "title": "The Light Reactions",
      "page_span": [12, 14],
      "confidence": 0.93,
      "levels": {
        "8": "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water molecules apart, which releases the oxygen you're breathing right now. The captured energy gets packed into two carrier molecules, ATP and NADPH — think of them as charged batteries. Those batteries then power the next stage, the Calvin cycle, where sugar actually gets built. So the light reactions don't make food directly; they make the energy that makes food.",
        "5": "Leaves catch sunlight like tiny solar panels. The sunlight splits water and lets out oxygen. It also charges two little energy batteries called ATP and NADPH. Later, the plant spends those batteries to build sugar.",
        "eli5": "Sunlight hits the leaf. The leaf goes 'zap!' Water splits, oxygen floats out, and two tiny batteries fill up. The plant saves the batteries to cook its sugar later."
      },
      "analogy": "Solar panels charging batteries for a kitchen that cooks later.",
      "example": "The oxygen from a pond plant's bubbles comes from this water-splitting step.",
      "connection_hook": "Follow the batteries: the Calvin Cycle ore is deeper in this forest.",
      "claims": [
        {"text": "Light reactions occur in thylakoid membranes", "page_span": [12, 12]},
        {"text": "Water splitting releases oxygen", "page_span": [13, 13]},
        {"text": "ATP and NADPH power the Calvin cycle", "page_span": [14, 14]}
      ],
      "gate_results": {"lexical": "pass", "meaning_sim": 0.84, "faithfulness": "pass", "reading_grade": 7.6},
      "quiz_ids": ["qz_301", "qz_302"],
      "mindmap_available": true
    }"#;

    let ku: KnowledgeUnitDto = serde_json::from_str(raw).unwrap();
    assert_eq!(ku.id, "ku_photosynthesis_light_reactions");
    assert_eq!(ku.page_span, [12, 14]);
    assert_eq!(ku.claims.len(), 3);
    assert_eq!(
        ku.ai_disclosure,
        "AI-generated study aid — verify with your source."
    );

    let serialized = serde_json::to_value(&ku).unwrap();
    assert!(serialized.get("source_quote").is_none());
}

#[test]
fn test_prd_20_3_world_manifest_roundtrip_and_theme_alias() {
    let raw = r#"{
      "world_id": "w_4a11",
      "document_id": "doc_9f27",
      "seed": "9f27c0de",
      "pipeline_version": "1.0.0",
      "size": {"x": 128, "z": 128, "y": 64},
      "theme": "enchanted_forest_science",
      "spawn": {"x": 64, "y": 34, "z": 64, "structure": "library_hub"},
      "coverage": {"sections_total": 42, "covered": 42, "exclusions": []},
      "regions": [
        {
          "id": "r1",
          "name": "Forest of Cells",
          "chapter_ref": "ch_1",
          "biome": "crystal_forest",
          "polygon": [[8,8],[60,8],[60,72],[8,72]],
          "gate": {"type": "rune_door", "requires_learned_pct": 0, "at": [60,40]},
          "landmarks": [{"type": "grove", "heading_ref": "h_1_2", "at": [30,30]}],
          "beacon_plaza": [45, 55]
        }
      ],
      "placements": [
        {"ku_id": "ku_photosynthesis_light_reactions", "block": "knowledge_ore",
         "cluster": [[28,33,14],[29,33,15],[28,34,15],[30,33,14]]},
        {"type": "quiz_chest", "region": "r1", "at": [40, 22]},
        {"type": "guardian_shrine", "at": [118, 118]}
      ],
      "validation": {"min_size_ok": true, "all_kus_placed": true, "all_reachable": true}
    }"#;

    let manifest: WorldManifest = serde_json::from_str(raw).unwrap();
    assert_eq!(manifest.world_id, "w_4a11");
    assert_eq!(manifest.seed, "9f27c0de");
    assert_eq!(manifest.size.x, 128);
    assert_eq!(manifest.placements.len(), 3);

    // Also verify WorldTheme alias deserialization (`INC-33`)
    let theme: WorldTheme = serde_json::from_str("\"enchanted_forest_science\"").unwrap();
    assert_eq!(theme, WorldTheme::EnchantedForest);
}

#[test]
fn test_prd_20_4_mindmap_boolean_available_and_skip_contract() {
    let available_raw = r#"{
      "available": true,
      "center": "cn_photosynthesis",
      "nodes": [
        {"id": "cn_photosynthesis", "label": "Photosynthesis", "style": "grass_block"},
        {"id": "cn_light", "label": "Light Reactions", "style": "knowledge_ore"},
        {"id": "cn_calvin", "label": "Calvin Cycle", "style": "knowledge_ore"},
        {"id": "cn_thylakoid", "label": "Thylakoids", "style": "plinth"},
        {"id": "cn_atp", "label": "ATP + NADPH", "style": "crystal"},
        {"id": "cn_oxygen", "label": "Oxygen Out", "style": "sign"},
        {"id": "cn_sugar", "label": "Sugar Built", "style": "sign"}
      ],
      "edges": [
        {"from": "cn_photosynthesis", "to": "cn_light", "label": "stage 1"},
        {"from": "cn_photosynthesis", "to": "cn_calvin", "label": "stage 2"},
        {"from": "cn_light", "to": "cn_thylakoid", "label": "happens in"},
        {"from": "cn_light", "to": "cn_atp", "label": "charges"},
        {"from": "cn_light", "to": "cn_oxygen", "label": "releases"},
        {"from": "cn_atp", "to": "cn_calvin", "label": "powers"},
        {"from": "cn_calvin", "to": "cn_sugar", "label": "builds"}
      ],
      "depth": 3
    }"#;

    let parsed: MindMapPayload = serde_json::from_str(available_raw).unwrap();
    assert!(parsed.is_available());
    let val = serde_json::to_value(&parsed).unwrap();
    assert_eq!(val["available"], serde_json::Value::Bool(true));

    let skipped_raw = r#"{ "available": false, "reason": "fewer_than_3_related_concepts" }"#;
    let skipped: MindMapPayload = serde_json::from_str(skipped_raw).unwrap();
    assert!(!skipped.is_available());
    assert_eq!(
        skipped,
        MindMapPayload::Skipped {
            reason: MindMapSkipReason::FewerThan3RelatedConcepts
        }
    );
    let skipped_val = serde_json::to_value(&skipped).unwrap();
    assert_eq!(skipped_val["available"], serde_json::Value::Bool(false));
    assert_eq!(skipped_val["reason"], "fewer_than_3_related_concepts");
}

#[test]
fn test_prd_20_7_quiz_item_and_redaction() {
    let raw = r#"{
      "id": "qz_301",
      "ku_id": "ku_photosynthesis_light_reactions",
      "question": "What do the light reactions hand over to the Calvin cycle?",
      "options": ["Charged energy carriers (ATP and NADPH)", "Finished sugar", "Carbon dioxide", "Chlorophyll"],
      "correct_index": 0,
      "explanations": [
        "Right — the light stage charges the 'batteries' the sugar-building stage spends.",
        "Sugar is built later, in the Calvin cycle — not here.",
        "CO2 enters the Calvin cycle; the light stage doesn't produce it.",
        "Chlorophyll captures light; it isn't passed on as a product."
      ],
      "claim_refs": [{"page_span": [14, 14]}]
    }"#;

    let item: QuizItemDto = serde_json::from_str(raw).unwrap();
    assert_eq!(item.correct_index, Some(0));

    let redacted = item.redact_answers();
    let redacted_json = serde_json::to_value(&redacted).unwrap();
    assert!(redacted_json.get("correct_index").is_none());
    assert!(redacted_json.get("explanations").is_none());
}
