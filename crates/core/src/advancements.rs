use crate::schemas::{AdvancementFrame, AdvancementToast};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancementSpec {
    pub id: u8,
    pub slug: &'static str,
    pub name: &'static str,
    pub frame: AdvancementFrame,
    pub xp: u32,
    pub major_auto_open: bool,
    pub hint: &'static str,
}

/// Canonical 22 launch advancements per PRD §9.3 and `docs/CONTRACTS.md` §7.
pub const ADVANCEMENT_CATALOG: [AdvancementSpec; 22] = [
    AdvancementSpec {
        id: 1,
        slug: "adv_01_education",
        name: "Getting an Education",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Break your first block in the world",
    },
    AdvancementSpec {
        id: 2,
        slug: "adv_02_power",
        name: "Knowledge Is Power",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Break your first Knowledge Ore",
    },
    AdvancementSpec {
        id: 3,
        slug: "adv_03_curious",
        name: "Curious Mind",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Open your first Mind Map",
    },
    AdvancementSpec {
        id: 4,
        slug: "adv_04_bookworm",
        name: "Bookworm",
        frame: AdvancementFrame::Task,
        xp: 30,
        major_auto_open: true,
        hint: "Learn 5 Knowledge Units",
    },
    AdvancementSpec {
        id: 5,
        slug: "adv_05_simplifier",
        name: "Simplifier",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Use Explain Simpler 3 times",
    },
    AdvancementSpec {
        id: 6,
        slug: "adv_06_quiz_whiz",
        name: "Quiz Whiz",
        frame: AdvancementFrame::Goal,
        xp: 40,
        major_auto_open: false,
        hint: "Answer 5 quiz questions correctly in a row",
    },
    AdvancementSpec {
        id: 7,
        slug: "adv_07_second_chance",
        name: "Second Chance",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Pass a quiz after an earlier miss",
    },
    AdvancementSpec {
        id: 8,
        slug: "adv_08_map_maker",
        name: "Map Maker",
        frame: AdvancementFrame::Goal,
        xp: 30,
        major_auto_open: false,
        hint: "View 5 Mind Maps",
    },
    AdvancementSpec {
        id: 9,
        slug: "adv_09_region_rover",
        name: "Region Rover",
        frame: AdvancementFrame::Task,
        xp: 30,
        major_auto_open: true,
        hint: "Unlock a 2nd biome region",
    },
    AdvancementSpec {
        id: 10,
        slug: "adv_10_crystal_clear",
        name: "Crystal Clear",
        frame: AdvancementFrame::Goal,
        xp: 30,
        major_auto_open: false,
        hint: "Break your first Insight Crystal with an Iron Pickaxe",
    },
    AdvancementSpec {
        id: 11,
        slug: "adv_11_chapter_champ",
        name: "Chapter Champion",
        frame: AdvancementFrame::Challenge,
        xp: 60,
        major_auto_open: true,
        hint: "Learn 100% of Knowledge Units in any region",
    },
    AdvancementSpec {
        id: 12,
        slug: "adv_12_deep_slate",
        name: "Deep Slate Scholar",
        frame: AdvancementFrame::Goal,
        xp: 50,
        major_auto_open: true,
        hint: "Learn 15 Knowledge Units",
    },
    AdvancementSpec {
        id: 13,
        slug: "adv_13_historian",
        name: "Hotbar Historian",
        frame: AdvancementFrame::Task,
        xp: 30,
        major_auto_open: false,
        hint: "Collect 10 Codex cards",
    },
    AdvancementSpec {
        id: 14,
        slug: "adv_14_beacon_builder",
        name: "Beacon Builder",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Place a Beacon of Recall",
    },
    AdvancementSpec {
        id: 15,
        slug: "adv_15_full_stack",
        name: "Full Stack of Facts",
        frame: AdvancementFrame::Challenge,
        xp: 100,
        major_auto_open: true,
        hint: "Learn 64 Knowledge Units (or all KUs in a smaller world)",
    },
    AdvancementSpec {
        id: 16,
        slug: "adv_16_explorer",
        name: "Explorer",
        frame: AdvancementFrame::Goal,
        xp: 40,
        major_auto_open: false,
        hint: "Visit every region in the world",
    },
    AdvancementSpec {
        id: 17,
        slug: "adv_17_comeback_kid",
        name: "Comeback Kid",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Return to study on a new day",
    },
    AdvancementSpec {
        id: 18,
        slug: "adv_18_efficient",
        name: "Efficient Miner",
        frame: AdvancementFrame::Goal,
        xp: 30,
        major_auto_open: false,
        hint: "Learn 3 Knowledge Units within 10 minutes",
    },
    AdvancementSpec {
        id: 19,
        slug: "adv_19_night_owl",
        name: "Night Owl",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Study during in-game night or late evening",
    },
    AdvancementSpec {
        id: 20,
        slug: "adv_20_marathon",
        name: "Marathon Miner",
        frame: AdvancementFrame::Task,
        xp: 20,
        major_auto_open: false,
        hint: "Study for a 30-minute session (time for a stretch!)",
    },
    AdvancementSpec {
        id: 21,
        slug: "adv_21_guardian",
        name: "The Guardian's Respect",
        frame: AdvancementFrame::Challenge,
        xp: 250,
        major_auto_open: true,
        hint: "Pass the Knowledge Guardian's 10-question quiz (>= 80%)",
    },
    AdvancementSpec {
        id: 22,
        slug: "adv_22_world_mastered",
        name: "World Mastered",
        frame: AdvancementFrame::Challenge,
        xp: 100,
        major_auto_open: true,
        hint: "Pass the Guardian and master 100% of Knowledge Units",
    },
];

#[derive(Clone, Debug, Default)]
pub struct AdvancementEvalContext {
    pub total_world_kus: usize,
    pub total_regions: usize,
    pub blocks_broken: u32,
    pub kus_discovered: usize,
    pub kus_learned_or_mastered: usize,
    pub kus_mastered: usize,
    pub mindmaps_viewed: u32,
    pub simpler_used: u32,
    pub consecutive_quiz_correct: u32,
    pub passed_after_missed_quiz: bool,
    pub unlocked_regions_count: usize,
    pub visited_regions_count: usize,
    pub insight_crystals_broken: u32,
    pub any_region_100_pct_learned: bool,
    pub beacons_placed: u32,
    pub returned_later_day: bool,
    pub learned_3_within_10_min: bool,
    pub night_owl_triggered: bool,
    pub active_session_secs: u64,
    pub guardian_passed: bool,
}

impl AdvancementEvalContext {
    /// Trigger rules for the 22 catalogued advancements (PRD §9.3, `docs/CONTRACTS.md` §7).
    pub fn is_triggered(&self, id: u8) -> bool {
        let c = self;
        let t = c.total_world_kus.max(1);
        match id {
            1 => c.blocks_broken >= 1,
            2 => c.kus_discovered >= 1,
            3 => c.mindmaps_viewed >= 1,
            4 => c.kus_learned_or_mastered >= 5usize.min(t),
            5 => c.simpler_used >= 3,
            6 => c.consecutive_quiz_correct >= 5,
            7 => c.passed_after_missed_quiz,
            8 => c.mindmaps_viewed >= 5,
            9 => c.unlocked_regions_count >= 2,
            10 => c.insight_crystals_broken >= 1,
            11 => c.any_region_100_pct_learned,
            12 => c.kus_learned_or_mastered >= 15usize.min(t),
            13 => c.kus_discovered >= 10usize.min(t),
            14 => c.beacons_placed >= 1,
            15 => c.kus_learned_or_mastered >= 64usize.min(t),
            16 => c.total_regions > 0 && c.visited_regions_count >= c.total_regions,
            17 => c.returned_later_day,
            18 => c.learned_3_within_10_min,
            19 => c.night_owl_triggered,
            20 => c.active_session_secs >= 1800,
            21 => c.guardian_passed,
            22 => c.guardian_passed && c.total_world_kus > 0 && c.kus_mastered >= c.total_world_kus,
            _ => false,
        }
    }
}

/// Evaluates newly earned advancements from the current progression context.
pub fn evaluate_new_advancements(
    ctx: &AdvancementEvalContext,
    already_earned: &BTreeSet<u8>,
) -> Vec<AdvancementToast> {
    evaluate_new_advancements_with_insight(
        ctx,
        already_earned,
        "each verified concept builds on the last",
    )
}

/// Variant that lets a caller supply a custom insight sentence (used by the build pipeline).
pub fn evaluate_new_advancements_with_insight(
    ctx: &AdvancementEvalContext,
    already_earned: &BTreeSet<u8>,
    default_insight: &str,
) -> Vec<AdvancementToast> {
    let mut newly_earned = Vec::new();
    for spec in &ADVANCEMENT_CATALOG {
        if !already_earned.contains(&spec.id) && ctx.is_triggered(spec.id) {
            newly_earned.push(AdvancementToast {
                id: spec.id,
                slug: spec.slug.to_string(),
                name: spec.name.to_string(),
                frame: spec.frame,
                xp: spec.xp,
                insight_text: format!("{} — {}", spec.name, default_insight),
                auto_open_modal: spec.major_auto_open,
            });
        }
    }
    newly_earned
}
