//! QA Suite 1 — Core Unit Tests (`emc-core`)
//! Covers PRD §6.7/§6.8/§9.1/§9.2/§9.3/§20, ADR-005, ADR-006.
//! Every test name carries its requirement ID.

use chrono::{TimeZone, Utc};
use emc_core::advancements::{
    evaluate_new_advancements, AdvancementEvalContext, ADVANCEMENT_CATALOG,
};
use emc_core::blocks::BlockKind;
use emc_core::error::ErrorCode;
use emc_core::mastery::{FixedClock, MasterySchedule, MIN_MASTERY_SPACING_SECS};
use emc_core::schemas::{
    KnowledgeUnitDto, KuState, MindMapPayload, QuizItemDto, ToolTier, WorldManifest,
    AI_DISCLOSURE_TEXT,
};
use emc_core::seed::WorldSeed;
use emc_core::theme::{is_block_placeable, WorldTheme};
use emc_core::tiers::{
    can_break_insight_crystal, can_challenge_guardian, evaluate_tool_tier, is_region_gate_unlocked,
};
use emc_core::xp::{
    claim_ku_xp_pool, compute_level_progress, evaluate_ore_break_xp, xp_cost_for_level,
    MAX_REBREAK_XP_COUNT, XP_BEACON_REVIEW_CARD, XP_FIRST_BREAK_CRYSTAL, XP_FIRST_BREAK_ORE,
    XP_GUARDIAN_PASS, XP_KU_POOL_MAX, XP_QUIZ_CORRECT_ITEM, XP_REBREAK_ORE,
    XP_WRONG_ANSWER_PENALTY,
};
use std::collections::BTreeSet;

#[test]
fn fr704_xp_economy_awards_and_no_wrong_deduction() {
    assert_eq!(XP_FIRST_BREAK_ORE, 10);
    assert_eq!(XP_FIRST_BREAK_CRYSTAL, 15);
    assert_eq!(XP_REBREAK_ORE, 2);
    assert_eq!(XP_KU_POOL_MAX, 25);
    assert_eq!(XP_QUIZ_CORRECT_ITEM, 5);
    assert_eq!(XP_BEACON_REVIEW_CARD, 25);
    assert_eq!(XP_GUARDIAN_PASS, 250);
    // FR-802 / §9.1: Wrong answers NEVER deduct XP.
    assert_eq!(XP_WRONG_ANSWER_PENALTY, 0);

    // One-time 25 XP pool per KU (ADR-006)
    let mut pool = 0u16;
    assert_eq!(claim_ku_xp_pool(&mut pool), 25);
    assert_eq!(pool, 25);
    assert_eq!(claim_ku_xp_pool(&mut pool), 0);
}

#[test]
fn fr402_rebreak_xp_plus2_capped_at_5_no_popup() {
    let mut rebreaks = 0u16;
    let (first_xp, first_popup) = evaluate_ore_break_xp(false, &mut rebreaks);
    assert_eq!(first_xp, 10);
    assert!(first_popup, "First break of new ore must open popup");
    assert_eq!(rebreaks, 0);

    for i in 1..=MAX_REBREAK_XP_COUNT {
        let (xp, popup) = evaluate_ore_break_xp(true, &mut rebreaks);
        assert_eq!(xp, 2, "Re-break #{i} must yield +2 XP");
        assert!(!popup, "FR-402: Re-break #{i} must NEVER open popup");
        assert_eq!(rebreaks, i);
    }

    // 6th+ re-break: 0 XP, still no popup
    let (xp6, popup6) = evaluate_ore_break_xp(true, &mut rebreaks);
    assert_eq!(xp6, 0);
    assert!(!popup6);
}

#[test]
fn fr704_level_curve_100_times_n_marginal_and_cumulative() {
    // PRD §9.1 + ADR-006: level(n) -> level(n+1) requires 100 * n XP.
    // Cumulative XP to reach level L is 50 * L * (L - 1).
    for level in 1..=20u32 {
        assert_eq!(xp_cost_for_level(level), 100 * level);
        let exact_start_xp = 50 * level * (level - 1);
        let lp = compute_level_progress(exact_start_xp);
        assert_eq!(lp.level, level);
        assert_eq!(lp.xp_in_level, 0);
        assert_eq!(lp.xp_for_next_level, 100 * level);

        if level > 1 {
            let one_below = compute_level_progress(exact_start_xp - 1);
            assert_eq!(one_below.level, level - 1);
            assert_eq!(one_below.xp_in_level, 100 * (level - 1) - 1);
        }
    }
}

#[test]
fn fr705_tool_tiers_wooden_stone5_iron15_learned_diamond30_mastered() {
    let t = 58usize; // standard 50-page textbook world
    assert_eq!(evaluate_tool_tier(0, 0, t), ToolTier::Wooden);
    assert_eq!(evaluate_tool_tier(4, 0, t), ToolTier::Wooden);
    assert_eq!(evaluate_tool_tier(5, 0, t), ToolTier::Stone);
    assert_eq!(evaluate_tool_tier(14, 0, t), ToolTier::Stone);
    // Iron = 15 LEARNED (even with 0 mastered)
    assert_eq!(evaluate_tool_tier(15, 0, t), ToolTier::Iron);
    assert_eq!(evaluate_tool_tier(30, 29, t), ToolTier::Iron);
    // Diamond = 30 MASTERED (not merely learned!)
    assert_eq!(evaluate_tool_tier(30, 30, t), ToolTier::Diamond);

    assert!(!can_break_insight_crystal(ToolTier::Wooden));
    assert!(!can_break_insight_crystal(ToolTier::Stone));
    assert!(can_break_insight_crystal(ToolTier::Iron));
    assert!(can_break_insight_crystal(ToolTier::Diamond));

    assert!(!can_challenge_guardian(ToolTier::Wooden));
    assert!(!can_challenge_guardian(ToolTier::Stone));
    assert!(!can_challenge_guardian(ToolTier::Iron));
    assert!(can_challenge_guardian(ToolTier::Diamond));
}

#[test]
fn fr705_small_world_diamond_scales_to_min_30_t() {
    // ADR-006 INC-04: Mini world with T=4 KUs unlocks Diamond at min(30, 4) = 4 mastered
    assert_eq!(evaluate_tool_tier(4, 3, 4), ToolTier::Iron);
    assert_eq!(evaluate_tool_tier(4, 4, 4), ToolTier::Diamond);
}

#[test]
fn fr306_region_gate_60pct_and_free_roam_bypass() {
    assert!(!is_region_gate_unlocked(5, 10, 60, false));
    assert!(is_region_gate_unlocked(6, 10, 60, false));
    assert!(!is_region_gate_unlocked(2, 5, 60, false));
    assert!(is_region_gate_unlocked(3, 5, 60, false));
    // Free Roam always unlocks
    assert!(is_region_gate_unlocked(0, 10, 60, true));
}

#[test]
fn fr803_sm2_lite_mastery_requires_2_correct_ge_1_day_apart_injected_clock() {
    let t0 = Utc.with_ymd_and_hms(2026, 11, 1, 9, 0, 0).unwrap();
    let mut clock = FixedClock::new(t0);
    let mut sched = MasterySchedule::default();

    // 1st correct answer -> Learned
    let s1 = sched.record_quiz_outcome(KuState::Discovered, true, &clock);
    assert_eq!(s1, KuState::Learned);
    assert!(!sched.is_due(&clock));

    // 2nd correct answer at 23h 59m 59s (< 86,400s) -> MUST remain Learned
    clock.advance_secs(MIN_MASTERY_SPACING_SECS - 1);
    assert!(!sched.is_due(&clock));
    let s2 = sched.record_quiz_outcome(s1, true, &clock);
    assert_eq!(
        s2,
        KuState::Learned,
        "FR-803: <1 day spacing must NOT grant Mastered"
    );

    // Advance exactly >= 86,400s from last_correct_at -> now due, correct -> Mastered
    clock.advance_secs(MIN_MASTERY_SPACING_SECS);
    assert!(sched.is_due(&clock));
    let s3 = sched.record_quiz_outcome(s2, true, &clock);
    assert_eq!(s3, KuState::Mastered);
    assert!(
        sched.interval_days > 1.0,
        "SM-2-lite interval must expand after mastery"
    );
}

#[test]
fn fr803_sm2_lite_wrong_resets_streak_never_demotes_state() {
    let t0 = Utc.with_ymd_and_hms(2026, 11, 1, 9, 0, 0).unwrap();
    let mut clock = FixedClock::new(t0);
    let mut sched = MasterySchedule::default();

    let s1 = sched.record_quiz_outcome(KuState::Discovered, true, &clock);
    assert_eq!(s1, KuState::Learned);
    clock.advance_secs(3600);
    let s_wrong = sched.record_quiz_outcome(s1, false, &clock);
    assert_eq!(s_wrong, KuState::Learned);
    assert_eq!(sched.correct_streak, 0);
    assert!(sched.easiness_factor >= 1.3);
}

#[test]
fn fr303_seed_derivation_deterministic_blake3_casing_parity() {
    let bytes_a = b"%PDF-1.5 deterministic fixture payload";
    let bytes_b = b"%PDF-1.5 different fixture payload";

    let s1 = WorldSeed::derive(bytes_a, "1.0.0");
    let s2 = WorldSeed::derive(bytes_a, "1.0.0");
    let s3 = WorldSeed::derive(bytes_a, "2.0.0");
    let s4 = WorldSeed::derive(bytes_b, "1.0.0");

    assert_eq!(
        s1, s2,
        "Identical bytes + pipeline version -> identical seed"
    );
    assert_ne!(s1, s3, "Pipeline version change must change seed");
    assert_ne!(s1, s4, "Different PDF bytes must change seed");

    let lower = s1.to_manifest_hex();
    let upper = s1.to_display_hex();
    assert_eq!(lower.len(), 8);
    assert_eq!(upper.len(), 8);
    assert_eq!(lower.to_ascii_uppercase(), upper);
    assert_eq!(WorldSeed::from_hex(&lower), Some(s1));
    assert_eq!(WorldSeed::from_hex(&upper), Some(s1));
}

#[test]
fn fr703_all_22_advancements_catalog_names_xp_and_triggers() {
    assert_eq!(ADVANCEMENT_CATALOG.len(), 22);
    let ids: Vec<u8> = ADVANCEMENT_CATALOG.iter().map(|a| a.id).collect();
    assert_eq!(ids, (1..=22u8).collect::<Vec<_>>());
    assert_eq!(ADVANCEMENT_CATALOG[0].name, "Getting an Education");
    assert_eq!(ADVANCEMENT_CATALOG[0].xp, 20);
    assert_eq!(ADVANCEMENT_CATALOG[20].name, "The Guardian's Respect");
    assert_eq!(ADVANCEMENT_CATALOG[20].xp, 250);
    assert_eq!(ADVANCEMENT_CATALOG[21].name, "World Mastered");
    assert_eq!(ADVANCEMENT_CATALOG[21].xp, 100);

    let full_ctx = AdvancementEvalContext {
        total_world_kus: 64,
        total_regions: 4,
        blocks_broken: 10,
        kus_discovered: 64,
        kus_learned_or_mastered: 64,
        kus_mastered: 64,
        mindmaps_viewed: 5,
        simpler_used: 3,
        consecutive_quiz_correct: 5,
        passed_after_missed_quiz: true,
        unlocked_regions_count: 4,
        visited_regions_count: 4,
        insight_crystals_broken: 1,
        any_region_100_pct_learned: true,
        beacons_placed: 1,
        returned_later_day: true,
        learned_3_within_10_min: true,
        night_owl_triggered: true,
        active_session_secs: 1800,
        guardian_passed: true,
    };
    let earned = evaluate_new_advancements(&full_ctx, &BTreeSet::new());
    assert_eq!(earned.len(), 22, "All 22 advancements must be triggerable");
}

#[test]
fn fr406_block_placement_rules_decoratives_and_beacon_allowed_ores_blocked() {
    assert!(!BlockKind::KnowledgeOre.is_placeable_by_player());
    assert!(!BlockKind::InsightCrystal.is_placeable_by_player());
    assert!(!BlockKind::RuneDoor.is_placeable_by_player());
    assert!(!BlockKind::BedrockBorder.is_placeable_by_player());
    assert!(BlockKind::BeaconOfRecall.is_placeable_by_player());
    assert!(BlockKind::OakPlanks.is_placeable_by_player());

    assert!(!is_block_placeable("knowledge_ore"));
    assert!(!is_block_placeable("insight_crystal"));
    assert!(is_block_placeable("beacon_of_recall"));
    assert!(is_block_placeable("oak_planks"));
}

#[test]
fn schema_20_2_ku_json_roundtrip_and_provenance_pages_only() {
    let raw = r#"{
      "id": "ku_photosynthesis_light_reactions",
      "document_id": "doc_9f27",
      "node_id": "cn_112",
      "title": "The Light Reactions",
      "page_span": [12, 14],
      "confidence": 0.93,
      "levels": {
        "8": "Inside every leaf, tiny panels called thylakoids catch sunlight.",
        "5": "Leaves catch sunlight like tiny solar panels.",
        "eli5": "Sunlight hits the leaf."
      },
      "analogy": "Solar panels charging batteries for a kitchen that cooks later.",
      "example": "The oxygen from a pond plant's bubbles comes from this water-splitting step.",
      "connection_hook": "Follow the batteries: the Calvin Cycle ore is deeper in this forest.",
      "claims": [
        {"text": "Light reactions occur in thylakoid membranes", "page_span": [12, 12]}
      ],
      "gate_results": {"lexical": "pass", "meaning_sim": 0.84, "faithfulness": "pass", "reading_grade": 7.6},
      "quiz_ids": ["qz_301", "qz_302"],
      "mindmap_available": true
    }"#;
    let ku: KnowledgeUnitDto = serde_json::from_str(raw).expect("PRD §20.2 must deserialize");
    assert_eq!(ku.page_span, [12, 14]);
    assert_eq!(ku.ai_disclosure, AI_DISCLOSURE_TEXT);
    let ser = serde_json::to_string(&ku).expect("serialize KU");
    let ku2: KnowledgeUnitDto = serde_json::from_str(&ser).expect("roundtrip KU");
    assert_eq!(ku, ku2);
}

#[test]
fn schema_20_3_world_manifest_json_roundtrip_and_theme_alias() {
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
    let man: WorldManifest = serde_json::from_str(raw).expect("PRD §20.3 must deserialize");
    assert_eq!(man.size.x, 128);
    assert_eq!(man.size.y, 64);
    let ser = serde_json::to_string(&man).expect("serialize manifest");
    let man2: WorldManifest = serde_json::from_str(&ser).expect("roundtrip manifest");
    assert_eq!(man, man2);

    // CONTRACTS §2: enchanted_forest_science aliases EnchantedForest
    let aliased: WorldTheme =
        serde_json::from_str("\"enchanted_forest_science\"").expect("alias parse");
    assert_eq!(aliased, WorldTheme::EnchantedForest);
}

#[test]
fn schema_20_4_mindmap_available_and_skip_bool_json_roundtrip() {
    let avail_raw = r#"{
      "available": true,
      "center": "cn_photosynthesis",
      "nodes": [
        {"id": "cn_photosynthesis", "label": "Photosynthesis", "style": "grass_block"},
        {"id": "cn_light", "label": "Light Reactions", "style": "knowledge_ore"},
        {"id": "cn_calvin", "label": "Calvin Cycle", "style": "knowledge_ore"},
        {"id": "cn_atp", "label": "ATP + NADPH", "style": "crystal"},
        {"id": "cn_sugar", "label": "Sugar Built", "style": "sign"}
      ],
      "edges": [
        {"from": "cn_photosynthesis", "to": "cn_light", "label": "stage 1"},
        {"from": "cn_photosynthesis", "to": "cn_calvin", "label": "stage 2"},
        {"from": "cn_light", "to": "cn_atp", "label": "charges"},
        {"from": "cn_calvin", "to": "cn_sugar", "label": "builds"}
      ],
      "depth": 3
    }"#;
    let avail: MindMapPayload = serde_json::from_str(avail_raw).expect("avail mindmap");
    let avail_val = serde_json::to_value(&avail).unwrap();
    assert_eq!(avail_val["available"], serde_json::Value::Bool(true));

    let skip_raw = r#"{ "available": false, "reason": "fewer_than_3_related_concepts" }"#;
    let skip: MindMapPayload = serde_json::from_str(skip_raw).expect("skip mindmap");
    let skip_val = serde_json::to_value(&skip).unwrap();
    assert_eq!(skip_val["available"], serde_json::Value::Bool(false));
    assert_eq!(skip_val["reason"], "fewer_than_3_related_concepts");
    assert_eq!(skip_val.as_object().unwrap().len(), 2);
}

#[test]
fn schema_20_7_quiz_item_roundtrip_and_without_answers_stripping() {
    let raw = r#"{
      "id": "qz_301",
      "ku_id": "ku_photosynthesis_light_reactions",
      "question": "What do the light reactions hand over to the Calvin cycle?",
      "options": ["Charged energy carriers (ATP and NADPH)", "Finished sugar", "Carbon dioxide", "Chlorophyll"],
      "correct_index": 0,
      "explanations": ["Right", "Later", "Enters Calvin", "Captures light"],
      "claim_refs": [{"page_span": [14, 14]}]
    }"#;
    let q: QuizItemDto = serde_json::from_str(raw).expect("PRD §20.7 must deserialize");
    let stripped = q.without_answers();
    assert!(stripped.correct_index.is_none());
    assert!(stripped.explanations.is_none());
    let ser = serde_json::to_string(&stripped).unwrap();
    assert!(!ser.contains("correct_index"));
    assert!(!ser.contains("explanations"));
}

#[test]
fn nfr12_locales_en_and_ar_cover_all_24_error_codes() {
    let all_codes = [
        ErrorCode::DocumentTooLarge,
        ErrorCode::PageLimitExceeded,
        ErrorCode::CorruptOrInvalidPdf,
        ErrorCode::PasswordRequired,
        ErrorCode::InvalidPdfPassword,
        ErrorCode::ScannedPdfOcrUnavailable,
        ErrorCode::ScannedPdfOcrFailed,
        ErrorCode::NonTextDocument,
        ErrorCode::EncodingCorrupt,
        ErrorCode::ContentPolicyRefusal,
        ErrorCode::Unauthenticated,
        ErrorCode::Forbidden,
        ErrorCode::GuardianRequiresDiamondPickaxe,
        ErrorCode::InsightCrystalRequiresIron,
        ErrorCode::RegionLocked,
        ErrorCode::NotFound,
        ErrorCode::RevisionConflict,
        ErrorCode::InvalidAttemptNonce,
        ErrorCode::SourceDeletedRebuildUnavailable,
        ErrorCode::ValidationFailed,
        ErrorCode::RateLimited,
        ErrorCode::LlmStageTimeout,
        ErrorCode::ManifestValidationFailed,
        ErrorCode::Internal,
    ];
    for code in all_codes {
        let (en_t, en_b) = code.localized_copy("en");
        let (ar_t, ar_b) = code.localized_copy("ar");
        assert!(
            !en_t.is_empty() && !en_b.is_empty(),
            "EN empty for {code:?}"
        );
        assert!(
            !ar_t.is_empty() && !ar_b.is_empty(),
            "AR empty for {code:?}"
        );
    }
}
