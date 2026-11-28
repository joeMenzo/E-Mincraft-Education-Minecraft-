use emc_core::advancements::{AdvancementEvalContext, ADVANCEMENT_CATALOG};
use std::collections::BTreeSet;

#[test]
fn test_all_22_advancement_triggers() {
    assert_eq!(ADVANCEMENT_CATALOG.len(), 22);

    let full_ctx = AdvancementEvalContext {
        total_world_kus: 30,
        total_regions: 4,
        blocks_broken: 10,
        kus_discovered: 15,
        kus_learned_or_mastered: 30,
        kus_mastered: 30,
        mindmaps_viewed: 5,
        simpler_used: 3,
        consecutive_quiz_correct: 5,
        passed_after_missed_quiz: true,
        unlocked_regions_count: 4,
        visited_regions_count: 4,
        insight_crystals_broken: 2,
        any_region_100_pct_learned: true,
        beacons_placed: 1,
        returned_later_day: true,
        learned_3_within_10_min: true,
        night_owl_triggered: true,
        active_session_secs: 1805,
        guardian_passed: true,
    };

    let earned = BTreeSet::new();
    let toasts = emc_core::evaluate_new_advancements_with_insight(
        &full_ctx,
        &earned,
        "Chloroplasts convert solar energy into chemical bonds.",
    );
    assert_eq!(toasts.len(), 22);
}
