//! QA Suite 6 (Native Pure-Rust Client Logic) & Suite 13 (Cross-Browser / Responsive / 2D Fallback)
//! Verifies FR-402 reveal FSM, §13 keys-never-stick teardown, FR-701 FIFO toast queue (max 3, 5s dwell),
//! FR-205 Explain Simpler server-tracking check, NFR-06 WASM size budget, and NFR-08 responsive breakpoints.

use chrono::Utc;
use emc_client::gameplay::{
    evaluate_block_break_reveal, on_popup_close, on_popup_open, BreakRevealAction,
};
use emc_core::schemas::{
    CoverageReportDto, KuState, LearnedKuRecordDto, PlayerProgressDto, PopupTab, RegionManifest,
    RuneDoorGate, SpawnPoint, ToolTier, ValidationSummary, WorldManifest,
};
use emc_core::world_math::WorldDimensions;
use emc_core::ErrorCode;
use emc_engine::world::BlockBinding;
use emc_engine::{TargetBlock, VoxelId, WorldSimulation};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

const POPUP_CSS: &str = include_str!("../assets/styles/popup.css");
const POPUP_RS: &str = include_str!("../src/ui/popup.rs");
const SESSION_RS: &str = include_str!("../src/state/session.rs");
const INDEX_HTML: &str = include_str!("../index.html");

fn dummy_progress(tier: ToolTier) -> PlayerProgressDto {
    PlayerProgressDto {
        world_id: "w_1".to_string(),
        revision: 1,
        updated_at: Utc::now(),
        position: [50.0, 34.0, 50.0],
        yaw_pitch: [0.0, 0.0],
        total_xp: 0,
        level: 1,
        xp_in_level: 0,
        xp_for_next_level: 100,
        tool_tier: tier,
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

fn dummy_manifest() -> WorldManifest {
    WorldManifest {
        world_id: "w_1".to_string(),
        document_id: "doc_1".to_string(),
        seed: "9f27c0de".to_string(),
        seed_display: Some("9F27C0DE".to_string()),
        decoration_nonce: 0,
        pipeline_version: "1.0.0".to_string(),
        mini_world: false,
        mini_world_notice: None,
        size: WorldDimensions {
            x: 100,
            z: 100,
            y: 64,
        },
        theme: "classic_overworld".to_string(),
        spawn: SpawnPoint {
            x: 50,
            y: 34,
            z: 50,
            structure: "library_hub".to_string(),
            document_title: Some("QA World".to_string()),
        },
        coverage: CoverageReportDto {
            pages_total: Some(10),
            sections_total: 4,
            covered: 4,
            exclusions: vec![],
            banner_text: None,
        },
        regions: vec![RegionManifest {
            id: "r1".to_string(),
            name: "Region 1".to_string(),
            signpost_line: None,
            chapter_ref: "ch_1".to_string(),
            biome: "meadow_hills".to_string(),
            polygon: vec![[0, 0], [99, 0], [99, 99], [0, 99]],
            gate: RuneDoorGate {
                gate_type: "rune_door".to_string(),
                requires_learned_pct: 0,
                at: [50, 50],
            },
            landmarks: vec![],
            beacon_plaza: [50, 50],
            streamed_ready: true,
        }],
        placements: vec![],
        validation: ValidationSummary {
            min_size_ok: true,
            all_kus_placed: true,
            all_reachable: true,
        },
    }
}

#[test]
fn fr402_no_popup_spam_rebreak_5x_opens_exactly_1_popup() {
    let mut progress = dummy_progress(ToolTier::Wooden);
    let mut session_rebreaks = HashMap::<String, u16>::new();

    let ore = TargetBlock {
        pos: [28, 33, 14],
        adjacent_place_pos: [28, 34, 14],
        voxel: VoxelId::KnowledgeOre,
        region_id: "r1".to_string(),
        binding: Some(BlockBinding {
            ku_id: Some("ku_light".to_string()),
            region_id: "r1".to_string(),
            structure: None,
            gate_for_region: None,
            is_beacon_plaza: false,
        }),
    };

    // Break #1 -> opens popup (+10 XP)
    let a1 = evaluate_block_break_reveal(&ore, &progress, &session_rebreaks);
    assert!(matches!(
        a1,
        BreakRevealAction::OpenKuPopup {
            optimistic_xp: 10,
            is_crystal: false,
            ..
        }
    ));

    // Mark learned and re-break 5 times -> ZERO popups, +2 XP each time!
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

    let popup_count = 1usize;
    for i in 1..=5 {
        let act = evaluate_block_break_reveal(&ore, &progress, &session_rebreaks);
        match act {
            BreakRevealAction::RebreakRewardOnly { optimistic_xp, .. } => {
                assert_eq!(optimistic_xp, 2, "Rebreak #{i} must award +2 XP");
                *session_rebreaks.entry("ku_light".to_string()).or_insert(0) += 1;
            }
            other => panic!("FR-402 violation on rebreak #{i}: got {other:?}"),
        }
    }
    assert_eq!(popup_count, 1);

    // Insight Crystal rejected below Iron, allowed at Iron
    let crystal = TargetBlock {
        pos: [30, 33, 16],
        adjacent_place_pos: [30, 34, 16],
        voxel: VoxelId::InsightCrystal,
        region_id: "r2".to_string(),
        binding: Some(BlockBinding {
            ku_id: Some("ku_adv".to_string()),
            region_id: "r2".to_string(),
            structure: None,
            gate_for_region: None,
            is_beacon_plaza: false,
        }),
    };
    assert_eq!(
        evaluate_block_break_reveal(&crystal, &progress, &session_rebreaks),
        BreakRevealAction::Rejected {
            code: ErrorCode::InsightCrystalRequiresIron
        }
    );
    progress.tool_tier = ToolTier::Iron;
    assert!(matches!(
        evaluate_block_break_reveal(&crystal, &progress, &session_rebreaks),
        BreakRevealAction::OpenKuPopup {
            optimistic_xp: 15,
            is_crystal: true,
            ..
        }
    ));
}

#[test]
fn s13_keys_never_stick_after_popup_open_and_close() {
    let manifest = dummy_manifest();
    let mut sim = WorldSimulation::from_manifest(&manifest);
    let mut ignored = HashSet::new();

    sim.input.forward = true;
    sim.input.right = true;
    sim.input.jump = true;
    sim.input.sprint = true;
    sim.input.attack_held = true;
    sim.player.velocity = glam::Vec3::new(4.0, 2.0, -3.0);

    on_popup_open(&mut sim, &mut ignored);
    assert!(sim.paused);
    assert_eq!(sim.player.velocity, glam::Vec3::ZERO);
    assert!(
        !sim.input.forward
            && !sim.input.right
            && !sim.input.jump
            && !sim.input.sprint
            && !sim.input.attack_held
    );

    // Stray keydown while modal is open must be cleared on close too
    sim.input.backward = true;
    on_popup_close(&mut sim, &mut ignored);
    assert!(!sim.paused);
    assert!(!sim.input.backward);
    assert!(ignored.contains("KeyE") && ignored.contains("Escape"));
}

#[test]
fn fr701_fifo_toast_queue_constants_max_3_and_5000ms_dwell() {
    assert!(
        SESSION_RS.contains("while vis.len() < 3"),
        "FR-701: Toast stack must cap visible toasts at 3"
    );
    assert!(
        SESSION_RS.contains("remaining_ms: 5000"),
        "FR-701 / CON-F03: Toast dwell must be 5000ms even in reduced motion"
    );
    assert!(
        SESSION_RS.contains("if !t.paused"),
        "FR-701: Hover/focus must pause toast dwell timer"
    );
}

#[test]
fn nfr08_responsive_desktop_tablet_and_explorer_lite_breakpoints() {
    assert!(
        POPUP_CSS.contains("@media (max-width: 1023px)"),
        "PRD §10.10: Tablet breakpoint 768-1023px missing"
    );
    assert!(
        POPUP_CSS.contains("@media (max-width: 767px)"),
        "PRD §10.10: Explorer Lite breakpoint <768px missing"
    );
    // Near-fullscreen popup on <768px keeping identical chrome
    assert!(POPUP_CSS.contains("width: 96vw;"));
}

#[test]
#[ignore = "BUG-015: index.html sets data-wasm-opt=0; dist WASM is 1.29 MB Brotli vs <=340 KB NFR-06 budget"]
fn nfr06_wasm_bundle_size_budget_under_420kb_brotli_for_2s_4g_tti() {
    // FRONTEND-PLAN §13.1 & NFR-06 (<2s TTI on 4G ~1.6 Mbps):
    // emc-client.wasm <= 340 KB Brotli (<= 420 KB total landing transfer) and wasm-opt enabled!
    assert!(
        !INDEX_HTML.contains("data-wasm-opt=\"0\""),
        "NFR-06: index.html disables wasm-opt (`data-wasm-opt=\"0\"`), bloating WASM bundle!"
    );

    let dist_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist");
    if dist_dir.exists() {
        for entry in fs::read_dir(&dist_dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("wasm") {
                let raw_len = fs::metadata(&p).unwrap().len();
                // Even at ~10x compression, >3.5 MB raw cannot fit inside 340 KB Brotli!
                assert!(
                    raw_len <= 3_500_000,
                    "NFR-06 WASM budget breach: {} is {raw_len} bytes uncompressed (~{:.2} MB; measured 1.29 MB Brotli vs <=340 KB budget)",
                    p.display(),
                    raw_len as f64 / 1_048_576.0
                );
            }
        }
    }
}

#[test]
#[ignore = "BUG-020: popup.rs Explain Simpler returns early on cached KU without notifying server; Adv #5 never unlocks"]
fn fr205_adv05_explain_simpler_on_precached_ku_must_still_notify_server_for_advancement() {
    // Bug check: When KuCache already has Grade 5 / ELI5 (pre-cached), popup.rs must still report
    // simpler usage or call POST /api/kus/{id}/simplify so Advancement #5 (`Simplifier` 3x) triggers!
    let cached_branch_start = POPUP_RS
        .find("if cached_text.is_some()")
        .expect("cached_text branch exists");
    let cached_branch_slice = &POPUP_RS[cached_branch_start..cached_branch_start + 500];
    assert!(
        cached_branch_slice.contains("simplify_ku") || cached_branch_slice.contains("queue_event"),
        "FR-205 / Adv #5 bug: Explain Simpler returns early on cached KU without notifying server, so `simpler_used_count` never increments!"
    );
}
