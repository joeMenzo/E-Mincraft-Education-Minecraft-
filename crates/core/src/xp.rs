use serde::{Deserialize, Serialize};

pub const XP_FIRST_BREAK_ORE: u32 = 10;
pub const XP_FIRST_BREAK_CRYSTAL: u32 = 15;
pub const XP_REBREAK_ORE: u32 = 2;
pub const MAX_REBREAK_XP_COUNT: u16 = 5;
pub const XP_FIRST_BREAK_MICRO_CARD: u32 = 10;
pub const XP_KU_POOL_MAX: u16 = 25;
pub const XP_QUIZ_CORRECT_ITEM: u32 = 5;
pub const XP_BEACON_REVIEW_CARD: u32 = 25;
pub const XP_GUARDIAN_PASS: u32 = 250;
pub const XP_WRONG_ANSWER_PENALTY: u32 = 0;

// Server-facing XP names (same values, canonical vocabulary).
pub const ORE_FIRST_BREAK_XP: u32 = XP_FIRST_BREAK_ORE;
pub const CRYSTAL_FIRST_BREAK_XP: u32 = XP_FIRST_BREAK_CRYSTAL;
pub const NON_ORE_FIRST_BREAK_XP: u32 = XP_FIRST_BREAK_MICRO_CARD;
pub const QUIZ_CORRECT_XP: u32 = XP_QUIZ_CORRECT_ITEM;
pub const BEACON_REVIEW_XP: u32 = XP_BEACON_REVIEW_CARD;
pub const GUARDIAN_PASS_XP: u32 = XP_GUARDIAN_PASS;

/// Level state computed from total XP per ADR-006 & PRD §9.1 (`INC-15`).
/// Marginal cost from level `n` to `n + 1` is `100 * n`.
/// Cumulative XP required to reach level `L` is `50 * L * (L - 1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelProgress {
    pub total_xp: u32,
    pub level: u32,
    pub xp_in_level: u32,
    pub xp_for_next_level: u32,
}

pub const fn xp_cost_for_level(level: u32) -> u32 {
    100 * if level < 1 { 1 } else { level }
}

pub fn compute_level_progress(total_xp: u32) -> LevelProgress {
    let mut level = 1u32;
    let mut remaining = total_xp;
    loop {
        let needed = xp_cost_for_level(level);
        if remaining >= needed {
            remaining -= needed;
            level = level.saturating_add(1);
        } else {
            return LevelProgress {
                total_xp,
                level,
                xp_in_level: remaining,
                xp_for_next_level: needed,
            };
        }
    }
}

/// Computes how much of a KU's one-time 25 XP pool (`ku_xp_awarded`) can still be paid
/// when clicking `"Got it! +25 XP"` or passing its quiz (`ADR-006`).
pub fn claim_ku_xp_pool(ku_xp_awarded: &mut u16) -> u32 {
    let remaining = XP_KU_POOL_MAX.saturating_sub(*ku_xp_awarded);
    *ku_xp_awarded = XP_KU_POOL_MAX;
    u32::from(remaining)
}

/// Computes XP for breaking a Knowledge Ore (`+10` on first break, `+2` on re-break up to 5 times, no popup on re-break).
pub fn evaluate_ore_break_xp(already_discovered: bool, rebreak_count: &mut u16) -> (u32, bool) {
    if !already_discovered {
        (XP_FIRST_BREAK_ORE, true)
    } else if *rebreak_count < MAX_REBREAK_XP_COUNT {
        *rebreak_count += 1;
        (XP_REBREAK_ORE, false)
    } else {
        (0, false)
    }
}
