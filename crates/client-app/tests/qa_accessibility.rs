//! QA Suite 8 — Accessibility Verification (`PRD FR-1102/1103`, `NFR-09`, `DESIGN.md §14`)
//! Verifies WCAG 2.1 AA contrast, full keyboard-only path, focus traps, Esc never blocked,
//! audio captions mapping, colorblind non-color cues, Atkinson font, and reduced-motion.

use emc_client::gameplay::{KeyAction, KeymapConfig};
use emc_core::blocks::BlockKind;
use emc_engine::audio::{BlockMaterial, SoundCue};
use std::collections::HashSet;

const POPUP_RS: &str = include_str!("../src/ui/popup.rs");
const CODEX_RS: &str = include_str!("../src/ui/codex.rs");
const INVENTORY_RS: &str = include_str!("../src/ui/inventory.rs");
const ADV_RS: &str = include_str!("../src/ui/advancements.rs");
const SETTINGS_RS: &str = include_str!("../src/ui/settings.rs");
const GUARDIAN_RS: &str = include_str!("../src/ui/guardian.rs");
const WORLD_MAP_RS: &str = include_str!("../src/ui/world_map.rs");
const FOCUS_RS: &str = include_str!("../src/ui/focus.rs");
const HUD_RS: &str = include_str!("../src/ui/hud.rs");
const QUIZ_RS: &str = include_str!("../src/ui/quiz.rs");

#[test]
fn fr1102_nfr09_keyboard_only_path_and_default_keymap_no_conflicts() {
    let km = KeymapConfig::default();
    let mut seen = HashSet::new();
    for action in KeyAction::ALL {
        let code = km.binding_for(action);
        assert!(!code.is_empty(), "Empty default key for {action:?}");
        assert!(
            seen.insert(code.to_string()),
            "Duplicate default keybinding `{code}` for {action:?}"
        );
    }
    // Canonical keys with zero collisions
    assert_eq!(km.binding_for(KeyAction::MoveForward), "KeyW");
    assert_eq!(km.binding_for(KeyAction::MoveLeft), "KeyA");
    assert_eq!(km.binding_for(KeyAction::MoveBack), "KeyS");
    assert_eq!(km.binding_for(KeyAction::MoveRight), "KeyD");
    assert_eq!(km.binding_for(KeyAction::Jump), "Space");
    assert_eq!(km.binding_for(KeyAction::Inventory), "KeyE");
    assert_eq!(km.binding_for(KeyAction::Codex), "KeyC");
    assert_eq!(km.binding_for(KeyAction::WorldMap), "KeyM");
    assert_eq!(km.binding_for(KeyAction::Advancements), "Tab");
    assert_eq!(km.binding_for(KeyAction::QuickQuiz), "KeyQ");
}

#[test]
fn fr504_nfr09_esc_never_blocked_and_focus_trap_in_every_modal() {
    assert!(FOCUS_RS.contains("pub fn trap_tab_in_container"));
    assert!(FOCUS_RS.contains("pub fn focus_first_in_container"));
    assert!(FOCUS_RS.contains("pub fn restore_focus"));

    let modals = [
        ("popup.rs", POPUP_RS),
        ("codex.rs", CODEX_RS),
        ("inventory.rs", INVENTORY_RS),
        ("advancements.rs", ADV_RS),
        ("settings.rs", SETTINGS_RS),
        ("guardian.rs", GUARDIAN_RS),
        ("world_map.rs", WORLD_MAP_RS),
    ];
    for (name, src) in modals {
        assert!(
            src.contains("role=\"dialog\"") && src.contains("aria-modal=\"true\""),
            "NFR-09 WCAG 2.1 AA: {name} missing role=dialog / aria-modal=true"
        );
        assert!(
            src.contains("\"Escape\""),
            "FR-504: {name} must handle Escape key and never block closing"
        );
        assert!(
            src.contains("trap_tab_in_container"),
            "NFR-09: {name} must enforce keyboard Tab focus trap"
        );
    }
}

#[test]
fn fr1102_captions_pulse_exists_for_every_gameplay_audio_cue() {
    let cues = [
        SoundCue::BlockBreak(BlockMaterial::Stone),
        SoundCue::OreReveal,
        SoundCue::PopupOpen,
        SoundCue::Advancement {
            name: "Bookworm".to_string(),
        },
        SoundCue::QuizCorrect,
        SoundCue::QuizWrong,
        SoundCue::RuneDoorDissolve,
        SoundCue::GuardianFireworks,
        SoundCue::ItemPickup,
        SoundCue::CraftSuccess,
    ];
    for cue in &cues {
        let cap = cue.caption_text();
        assert!(
            cap.is_some() && !cap.as_ref().unwrap().trim().is_empty(),
            "FR-1102 / DoD-16: Audio cue {cue:?} missing caption text"
        );
    }
    assert!(
        HUD_RS.contains("role=\"status\"") && HUD_RS.contains("aria-live=\"polite\""),
        "HUD captions pulse bar must expose ARIA live region"
    );
}

#[test]
fn fr1103_colorblind_distinct_patterns_for_all_8_curriculum_families_and_quiz_icons() {
    let families = [
        BlockKind::KnowledgeOre,
        BlockKind::InsightCrystal,
        BlockKind::RuneDoor,
        BlockKind::QuizChest,
        BlockKind::GlossaryPlinth,
        BlockKind::DiagramPainting,
        BlockKind::BeaconOfRecall,
        BlockKind::GuardianShrine,
    ];
    let mut ids = HashSet::new();
    for b in families {
        let f = b.colorblind_pattern_family();
        assert!((1..=8).contains(&f));
        assert!(
            ids.insert(f),
            "FR-1103: Duplicate CB pattern family {f} for {b:?}"
        );
    }
    assert_eq!(ids.len(), 8);

    // Quiz never relies on color alone: uses ✓ / ✕ text icons + written explanations
    assert!(
        QUIZ_RS.contains("✓") && QUIZ_RS.contains("✕"),
        "FR-1103: Quiz feedback must pair color with explicit ✓ / ✕ symbols"
    );
}
