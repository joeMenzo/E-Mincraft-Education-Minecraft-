//! Compatibility helpers shared by the HTTP server and the build pipeline.
//!
//! These are additive wrappers around the canonical XP / tier rules so both
//! callers can use the vocabulary from `BACKEND-PLAN.md` without duplicating
//! progression math.

use crate::xp::{MAX_REBREAK_XP_COUNT, XP_KU_POOL_MAX, XP_REBREAK_ORE};

/// Returns the updated one-time KU XP pool and the amount still payable (ADR-006).
pub fn claim_ku_pool_xp(ku_xp_awarded: u8) -> (u8, u32) {
    let pool = u32::from(XP_KU_POOL_MAX);
    let paid = u32::from(ku_xp_awarded).min(pool);
    (pool as u8, pool - paid)
}

/// Returns the updated re-break counter and the XP awarded for re-breaking a block.
pub fn compute_rebreak_xp(rebreak_count: u8) -> (u8, u32) {
    if rebreak_count < MAX_REBREAK_XP_COUNT as u8 {
        (rebreak_count + 1, XP_REBREAK_ORE)
    } else {
        (rebreak_count, 0)
    }
}

/// Region unlock check with the default 60% threshold (FR-306).
pub fn is_region_gate_unlocked(
    learned_or_mastered: usize,
    total_kus: usize,
    free_roam: bool,
) -> bool {
    crate::tiers::is_region_gate_unlocked(learned_or_mastered, total_kus, 60, free_roam)
}

impl KuState {
    pub const fn is_learned_or_mastered(self) -> bool {
        matches!(self, Self::Learned | Self::Mastered)
    }
}

impl ToolTier {
    pub const fn hotbar_item_id(self) -> &'static str {
        match self {
            Self::Wooden => "wooden_pickaxe",
            Self::Stone => "stone_pickaxe",
            Self::Iron => "iron_pickaxe",
            Self::Diamond => "diamond_pickaxe",
        }
    }

    pub const fn can_break_insight_crystal(self) -> bool {
        matches!(self, Self::Iron | Self::Diamond)
    }

    pub const fn can_challenge_guardian(self) -> bool {
        matches!(self, Self::Diamond)
    }
}

use crate::schemas::{KuState, ToolTier};
