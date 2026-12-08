//! Exact pointer-lock & movement-key teardown (`PRD §13 Row 16`, `FRONTEND-PLAN §5.2`)
//! plus remappable §20.6 keymap (`FR-401`).

use emc_engine::WorldSimulation;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    MoveForward,
    MoveBack,
    MoveLeft,
    MoveRight,
    Jump,
    Sneak,
    Sprint,
    Inventory,
    Codex,
    WorldMap,
    Advancements,
    QuickQuiz,
    Interact,
    Mute,
}

impl KeyAction {
    pub const ALL: [Self; 14] = [
        Self::MoveForward,
        Self::MoveBack,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Jump,
        Self::Sneak,
        Self::Sprint,
        Self::Inventory,
        Self::Codex,
        Self::WorldMap,
        Self::Advancements,
        Self::QuickQuiz,
        Self::Interact,
        Self::Mute,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "Move Forward",
            Self::MoveBack => "Move Backward",
            Self::MoveLeft => "Move Left",
            Self::MoveRight => "Move Right",
            Self::Jump => "Jump",
            Self::Sneak => "Crouch / Sneak",
            Self::Sprint => "Sprint",
            Self::Inventory => "Inventory & Crafting",
            Self::Codex => "Knowledge Codex",
            Self::WorldMap => "World Map / Atlas",
            Self::Advancements => "Advancements Tree",
            Self::QuickQuiz => "Quick Quiz on Learned Ore",
            Self::Interact => "Interact / Place (Keyboard)",
            Self::Mute => "Toggle Master Mute",
        }
    }
}

fn default_inventory_key() -> String {
    "KeyE".to_string()
}

/// Default remappable keymap (`E` = Inventory & Crafting, `C` = Codex, `M` = World Map/Atlas).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapConfig {
    pub move_forward: String,
    pub move_back: String,
    pub move_left: String,
    pub move_right: String,
    pub jump: String,
    pub sneak: String,
    pub sprint: String,
    #[serde(default = "default_inventory_key")]
    pub inventory: String,
    pub codex: String,
    pub world_map: String,
    pub advancements: String,
    pub quick_quiz: String,
    pub interact: String,
    pub mute: String,
}

impl Default for KeymapConfig {
    fn default() -> Self {
        Self {
            move_forward: "KeyW".to_string(),
            move_back: "KeyS".to_string(),
            move_left: "KeyA".to_string(),
            move_right: "KeyD".to_string(),
            jump: "Space".to_string(),
            sneak: "ShiftLeft".to_string(),
            sprint: "ControlLeft".to_string(),
            inventory: "KeyE".to_string(),
            codex: "KeyC".to_string(),
            world_map: "KeyM".to_string(),
            advancements: "Tab".to_string(),
            quick_quiz: "KeyQ".to_string(),
            interact: "KeyF".to_string(),
            mute: "KeyV".to_string(),
        }
    }
}

impl KeymapConfig {
    /// Migrates legacy saved keymaps where `codex` was bound to `KeyE` before `inventory` existed.
    pub fn normalize_legacy(&mut self) {
        if self.inventory.is_empty() {
            self.inventory = "KeyE".to_string();
        }
        if self.codex == self.inventory {
            self.codex = "KeyC".to_string();
        }
    }

    pub fn binding_for(&self, action: KeyAction) -> &str {
        match action {
            KeyAction::MoveForward => &self.move_forward,
            KeyAction::MoveBack => &self.move_back,
            KeyAction::MoveLeft => &self.move_left,
            KeyAction::MoveRight => &self.move_right,
            KeyAction::Jump => &self.jump,
            KeyAction::Sneak => &self.sneak,
            KeyAction::Sprint => &self.sprint,
            KeyAction::Inventory => &self.inventory,
            KeyAction::Codex => &self.codex,
            KeyAction::WorldMap => &self.world_map,
            KeyAction::Advancements => &self.advancements,
            KeyAction::QuickQuiz => &self.quick_quiz,
            KeyAction::Interact => &self.interact,
            KeyAction::Mute => &self.mute,
        }
    }

    pub fn set_binding(&mut self, action: KeyAction, code: String) {
        match action {
            KeyAction::MoveForward => self.move_forward = code,
            KeyAction::MoveBack => self.move_back = code,
            KeyAction::MoveLeft => self.move_left = code,
            KeyAction::MoveRight => self.move_right = code,
            KeyAction::Jump => self.jump = code,
            KeyAction::Sneak => self.sneak = code,
            KeyAction::Sprint => self.sprint = code,
            KeyAction::Inventory => self.inventory = code,
            KeyAction::Codex => self.codex = code,
            KeyAction::WorldMap => self.world_map = code,
            KeyAction::Advancements => self.advancements = code,
            KeyAction::QuickQuiz => self.quick_quiz = code,
            KeyAction::Interact => self.interact = code,
            KeyAction::Mute => self.mute = code,
        }
    }

    pub fn action_for_code(&self, code: &str) -> Option<KeyAction> {
        KeyAction::ALL
            .into_iter()
            .find(|&a| self.binding_for(a) == code)
    }
}

/// Exact teardown on popup open: pauses world, zeroes velocity, cancels cracking, clears all keys,
/// and releases browser pointer lock cleanly (`PRD §13 Row 16`).
pub fn on_popup_open(sim: &mut WorldSimulation, ignored_until_keyup: &mut HashSet<String>) {
    sim.set_paused(true);
    sim.input.clear_all();
    ignored_until_keyup.clear();
    #[cfg(target_arch = "wasm32")]
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if doc.pointer_lock_element().is_some() {
            doc.exit_pointer_lock();
        }
    }
}

/// Exact teardown on popup close: clears all latched keys AGAIN and suppresses `KeyE`/`Escape`
/// until their `keyup` fires so movement keys never stick after close (`PRD §13 Row 16`).
pub fn on_popup_close(sim: &mut WorldSimulation, ignored_until_keyup: &mut HashSet<String>) {
    sim.input.clear_all();
    ignored_until_keyup.insert("KeyE".to_string());
    ignored_until_keyup.insert("Escape".to_string());
    sim.set_paused(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use emc_core::schemas::{
        CoverageReportDto, RegionManifest, RuneDoorGate, SpawnPoint, ValidationSummary,
        WorldManifest,
    };
    use emc_core::world_math::WorldDimensions;

    #[test]
    fn test_popup_open_and_close_clears_movement_keys_cleanly() {
        let manifest = WorldManifest {
            world_id: "w_1".to_string(),
            document_id: "d_1".to_string(),
            seed: "9f27c0de".to_string(),
            seed_display: None,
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
                document_title: None,
            },
            coverage: CoverageReportDto {
                pages_total: Some(1),
                sections_total: 1,
                covered: 1,
                exclusions: vec![],
                banner_text: None,
            },
            regions: vec![RegionManifest {
                id: "r1".to_string(),
                name: "R1".to_string(),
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
        };
        let mut sim = WorldSimulation::from_manifest(&manifest);
        let mut ignored = HashSet::new();

        // Simulate player sprinting forward while holding LMB
        sim.input.forward = true;
        sim.input.sprint = true;
        sim.input.attack_held = true;
        sim.player.velocity = glam::Vec3::new(3.0, 1.0, -4.0);

        on_popup_open(&mut sim, &mut ignored);
        assert!(sim.paused);
        assert_eq!(sim.player.velocity, glam::Vec3::ZERO);
        assert!(!sim.input.forward);
        assert!(!sim.input.sprint);
        assert!(!sim.input.attack_held);

        // Even if a stray key latched during modal, close clears everything cleanly
        sim.input.left = true;
        on_popup_close(&mut sim, &mut ignored);
        assert!(!sim.paused);
        assert!(!sim.input.left);
        assert!(ignored.contains("KeyE"));
        assert!(ignored.contains("Escape"));
    }

    #[test]
    fn test_keymap_default_m_is_world_map_not_mute() {
        let km = KeymapConfig::default();
        assert_eq!(km.action_for_code("KeyE"), Some(KeyAction::Inventory));
        assert_eq!(km.action_for_code("KeyC"), Some(KeyAction::Codex));
        assert_eq!(km.action_for_code("KeyM"), Some(KeyAction::WorldMap));
        assert_eq!(km.action_for_code("KeyQ"), Some(KeyAction::QuickQuiz));
        assert_ne!(km.world_map, km.mute);
        assert_ne!(km.inventory, km.codex);
    }

    #[test]
    fn test_keymap_legacy_migration_separates_inventory_and_codex() {
        let legacy_json = r#"{
            "move_forward": "KeyW",
            "move_back": "KeyS",
            "move_left": "KeyA",
            "move_right": "KeyD",
            "jump": "Space",
            "sneak": "ShiftLeft",
            "sprint": "ControlLeft",
            "codex": "KeyE",
            "world_map": "KeyM",
            "advancements": "Tab",
            "quick_quiz": "KeyQ",
            "interact": "KeyF",
            "mute": "KeyV"
        }"#;
        let mut km: KeymapConfig = serde_json::from_str(legacy_json).expect("legacy keymap parses");
        km.normalize_legacy();
        assert_eq!(km.binding_for(KeyAction::Inventory), "KeyE");
        assert_eq!(km.binding_for(KeyAction::Codex), "KeyC");
    }
}
