//! Exact `FR-402` New-Block Reveal State Machine (`ADR-006`, `FRONTEND-PLAN.md` §6.1).
//! Zero DOM dependencies — verified directly by native unit tests and E2E.

use emc_core::{ErrorCode, PlayerProgressDto};
use emc_engine::{TargetBlock, VoxelId};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BreakRevealAction {
    /// First break of an untaught Knowledge Ore / Insight Crystal / Formula Plinth / Campfire.
    OpenKuPopup {
        ku_id: String,
        optimistic_xp: u32,
        is_crystal: bool,
    },
    /// Re-break of an already-discovered/learned/mastered ore: +2 XP (capped at 5), NEVER opens popup!
    RebreakRewardOnly { ku_id: String, optimistic_xp: u32 },
    /// First break of an ordinary/chapter block TYPE within `region_id` -> region micro-card (+10 XP).
    OpenRegionMicroCard {
        region_id: String,
        block_type: String,
        optimistic_xp: u32,
    },
    /// Subsequent break of an already-taught ordinary block type in `region_id`.
    SilentBreak,
    /// Blocked (unbreakable Bedrock/RuneDoor/GuardianShrine or Insight Crystal without Iron Pickaxe).
    Rejected { code: ErrorCode },
}

pub fn evaluate_block_break_reveal(
    target: &TargetBlock,
    progress: &PlayerProgressDto,
    session_rebreaks: &HashMap<String, u16>,
) -> BreakRevealAction {
    if target.voxel.is_unbreakable() {
        return BreakRevealAction::Rejected {
            code: ErrorCode::Forbidden,
        };
    }

    if target.voxel == VoxelId::InsightCrystal
        && !emc_core::tiers::can_break_insight_crystal(progress.tool_tier)
    {
        return BreakRevealAction::Rejected {
            code: ErrorCode::InsightCrystalRequiresIron,
        };
    }

    if let Some(ku_id) = target.binding.as_ref().and_then(|b| b.ku_id.as_ref()) {
        let already_known = progress.ku_states.contains_key(ku_id);
        if !already_known {
            let is_crystal = target.voxel == VoxelId::InsightCrystal;
            let xp = if is_crystal {
                emc_core::xp::XP_FIRST_BREAK_CRYSTAL
            } else {
                emc_core::xp::XP_FIRST_BREAK_ORE
            };
            return BreakRevealAction::OpenKuPopup {
                ku_id: ku_id.clone(),
                optimistic_xp: xp,
                is_crystal,
            };
        } else {
            let mut count = *session_rebreaks.get(ku_id).unwrap_or(&0);
            let (xp, open_popup) = emc_core::xp::evaluate_ore_break_xp(true, &mut count);
            debug_assert!(!open_popup);
            return BreakRevealAction::RebreakRewardOnly {
                ku_id: ku_id.clone(),
                optimistic_xp: xp,
            };
        }
    }

    // Non-ore block: world-wide per-block-type "already taught" check so ONLY breaking a
    // genuinely NEW block type in this world opens info (never repeated across regions).
    let wire = target.voxel.wire_name();
    let already_taught = progress
        .taught_block_types
        .values()
        .any(|list| list.iter().any(|b| b == wire));

    if !already_taught {
        BreakRevealAction::OpenRegionMicroCard {
            region_id: target.region_id.clone(),
            block_type: wire.to_string(),
            optimistic_xp: emc_core::xp::XP_FIRST_BREAK_MICRO_CARD,
        }
    } else {
        BreakRevealAction::SilentBreak
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use emc_core::{KuState, LearnedKuRecordDto, PopupTab, ToolTier};
    use emc_engine::BlockBinding;
    use std::collections::BTreeMap;

    fn empty_progress() -> PlayerProgressDto {
        PlayerProgressDto {
            world_id: "w_test".to_string(),
            revision: 1,
            updated_at: Utc::now(),
            position: [50.0, 34.0, 50.0],
            yaw_pitch: [0.0, 0.0],
            total_xp: 0,
            level: 1,
            xp_in_level: 0,
            xp_for_next_level: 100,
            tool_tier: ToolTier::Wooden,
            kus_learned_count: 0,
            kus_mastered_count: 0,
            advancements_earned_count: 0,
            simpler_used_count: 0,
            mindmaps_viewed_count: 0,
            consecutive_quiz_correct: 0,
            streak_days: 0,
            free_roam: false,
            guardian_passed: false,
            unlocked_regions: vec!["r1".to_string()],
            visited_regions: vec!["r1".to_string()],
            taught_block_types: BTreeMap::new(),
            ku_states: Default::default(),
            placed_blocks: vec![],
            hotbar: vec![None; 9],
            settings: serde_json::json!({}),
        }
    }

    #[test]
    fn test_fr402_five_rebreaks_yield_zero_extra_popups() {
        let mut progress = empty_progress();
        let ore = TargetBlock {
            pos: [28, 33, 14],
            adjacent_place_pos: [28, 34, 14],
            voxel: VoxelId::KnowledgeOre,
            region_id: "r1".to_string(),
            binding: Some(BlockBinding {
                region_id: "r1".to_string(),
                ku_id: Some("ku_light".to_string()),
                structure: None,
                is_beacon_plaza: false,
                gate_for_region: None,
            }),
        };

        let mut rebreaks = HashMap::new();

        // First break: opens popup (+10 XP)
        let first = evaluate_block_break_reveal(&ore, &progress, &rebreaks);
        assert_eq!(
            first,
            BreakRevealAction::OpenKuPopup {
                ku_id: "ku_light".to_string(),
                optimistic_xp: 10,
                is_crystal: false,
            }
        );

        // Record KU as learned
        progress.ku_states.insert(
            "ku_light".to_string(),
            LearnedKuRecordDto {
                state: KuState::Learned,
                ku_xp_awarded: 25,
                rebreak_count: 0,
                had_missed_quiz: false,
                last_active_tab: PopupTab::Learn,
                next_review_due_at: None,
            },
        );

        // 5 subsequent rebreaks -> 0 extra popups, +2 XP each time!
        let mut extra_popups = 0usize;
        let mut rebreak_xp_total = 0u32;
        for _ in 0..5 {
            match evaluate_block_break_reveal(&ore, &progress, &rebreaks) {
                BreakRevealAction::OpenKuPopup { .. }
                | BreakRevealAction::OpenRegionMicroCard { .. } => {
                    extra_popups += 1;
                }
                BreakRevealAction::RebreakRewardOnly { optimistic_xp, .. } => {
                    rebreak_xp_total += optimistic_xp;
                    *rebreaks.entry("ku_light".to_string()).or_insert(0) += 1;
                }
                other => panic!("Unexpected action on rebreak: {other:?}"),
            }
        }
        assert_eq!(extra_popups, 0, "5 rebreaks must produce ZERO extra popups");
        assert_eq!(rebreak_xp_total, 10, "5 rebreaks earn 5 * +2 XP = 10 XP");

        // 6th rebreak caps at 0 XP and still 0 popups
        assert_eq!(
            evaluate_block_break_reveal(&ore, &progress, &rebreaks),
            BreakRevealAction::RebreakRewardOnly {
                ku_id: "ku_light".to_string(),
                optimistic_xp: 0,
            }
        );
    }

    #[test]
    fn test_insight_crystal_gated_by_iron_pickaxe_and_region_micro_card() {
        let mut progress = empty_progress();
        let crystal = TargetBlock {
            pos: [30, 33, 20],
            adjacent_place_pos: [30, 34, 20],
            voxel: VoxelId::InsightCrystal,
            region_id: "r1".to_string(),
            binding: Some(BlockBinding {
                region_id: "r1".to_string(),
                ku_id: Some("ku_calvin".to_string()),
                structure: None,
                is_beacon_plaza: false,
                gate_for_region: None,
            }),
        };

        // Wooden/Stone -> Rejected(InsightCrystalRequiresIron)
        assert_eq!(
            evaluate_block_break_reveal(&crystal, &progress, &HashMap::new()),
            BreakRevealAction::Rejected {
                code: ErrorCode::InsightCrystalRequiresIron
            }
        );

        // Iron -> Allowed (+15 XP)
        progress.tool_tier = ToolTier::Iron;
        assert_eq!(
            evaluate_block_break_reveal(&crystal, &progress, &HashMap::new()),
            BreakRevealAction::OpenKuPopup {
                ku_id: "ku_calvin".to_string(),
                optimistic_xp: 15,
                is_crystal: true,
            }
        );

        // Ordinary block: first break in r1 opens micro-card; second break is silent
        let stone = TargetBlock {
            pos: [10, 32, 10],
            adjacent_place_pos: [10, 33, 10],
            voxel: VoxelId::ChapterStone,
            region_id: "r1".to_string(),
            binding: None,
        };
        assert_eq!(
            evaluate_block_break_reveal(&stone, &progress, &HashMap::new()),
            BreakRevealAction::OpenRegionMicroCard {
                region_id: "r1".to_string(),
                block_type: "chapter_stone".to_string(),
                optimistic_xp: 10,
            }
        );
        progress
            .taught_block_types
            .entry("r1".to_string())
            .or_default()
            .push("chapter_stone".to_string());
        assert_eq!(
            evaluate_block_break_reveal(&stone, &progress, &HashMap::new()),
            BreakRevealAction::SilentBreak
        );

        // Breaking the same block type in ANOTHER region must also stay silent (only NEW block types reveal!)
        let mut stone_r2 = stone;
        stone_r2.region_id = "r2".to_string();
        assert_eq!(
            evaluate_block_break_reveal(&stone_r2, &progress, &HashMap::new()),
            BreakRevealAction::SilentBreak
        );
    }
}
