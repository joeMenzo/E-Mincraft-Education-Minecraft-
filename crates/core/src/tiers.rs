use crate::schemas::ToolTier;

/// Computes the highest unlocked pickaxe tier per PRD §9.2 and ADR-006 (`INC-03`, `INC-04`).
/// - Wooden: default (0)
/// - Stone: `learned_or_mastered >= min(5, ceil(0.2 * T))`
/// - Iron: `learned_or_mastered >= min(15, ceil(0.5 * T))` — unlocks Insight Crystals
/// - Diamond: `mastered >= min(30, T)` — unlocks Knowledge Guardian Shrine
pub fn evaluate_tool_tier(
    learned_or_mastered_count: usize,
    mastered_count: usize,
    total_world_kus: usize,
) -> ToolTier {
    let t = total_world_kus.max(1);
    let diamond_req = 30usize.min(t);
    let iron_req = 15usize.min(t.div_ceil(2));
    let stone_req = 5usize.min(t.div_ceil(5));

    if mastered_count >= diamond_req {
        ToolTier::Diamond
    } else if learned_or_mastered_count >= iron_req {
        ToolTier::Iron
    } else if learned_or_mastered_count >= stone_req {
        ToolTier::Stone
    } else {
        ToolTier::Wooden
    }
}

pub const fn can_break_insight_crystal(tier: ToolTier) -> bool {
    matches!(tier, ToolTier::Iron | ToolTier::Diamond)
}

pub const fn can_challenge_guardian(tier: ToolTier) -> bool {
    matches!(tier, ToolTier::Diamond)
}

/// Checks if a region Rune Door should unlock (≥ 60% of previous region KUs learned/mastered, or `free_roam`).
pub fn is_region_gate_unlocked(
    prev_region_learned_or_mastered: usize,
    prev_region_total_kus: usize,
    requires_learned_pct: u8,
    free_roam: bool,
) -> bool {
    if free_roam || requires_learned_pct == 0 || prev_region_total_kus == 0 {
        return true;
    }
    let pct = (prev_region_learned_or_mastered * 100) / prev_region_total_kus;
    pct >= usize::from(requires_learned_pct)
}
