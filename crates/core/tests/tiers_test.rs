use emc_core::schemas::ToolTier;
use emc_core::tiers::{
    can_break_insight_crystal, can_challenge_guardian, evaluate_tool_tier, is_region_gate_unlocked,
};

#[test]
fn test_pickaxe_tier_upgrades_and_crystal_gate() {
    let total_kus = 40;
    assert_eq!(evaluate_tool_tier(0, 0, total_kus), ToolTier::Wooden);
    assert_eq!(evaluate_tool_tier(5, 0, total_kus), ToolTier::Stone);
    assert_eq!(evaluate_tool_tier(15, 0, total_kus), ToolTier::Iron);
    assert_eq!(evaluate_tool_tier(30, 30, total_kus), ToolTier::Diamond);

    assert!(!can_break_insight_crystal(ToolTier::Wooden));
    assert!(!can_break_insight_crystal(ToolTier::Stone));
    assert!(can_break_insight_crystal(ToolTier::Iron));
    assert!(can_break_insight_crystal(ToolTier::Diamond));

    assert!(!can_challenge_guardian(ToolTier::Iron));
    assert!(can_challenge_guardian(ToolTier::Diamond));

    // Small world (T = 4 KUs): Diamond unlocks at min(30, T) = 4 mastered (`INC-04`)
    assert_eq!(evaluate_tool_tier(4, 4, 4), ToolTier::Diamond);

    // Region gate unlocks at 60% learned or free_roam
    assert!(!is_region_gate_unlocked(5, 10, 60, false));
    assert!(is_region_gate_unlocked(6, 10, 60, false));
    assert!(is_region_gate_unlocked(0, 10, 60, true));
}
