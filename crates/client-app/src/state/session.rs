//! Fine-grained reactive `WorldSessionStore` managing manifest, progress, KU/MindMap caches,
//! single-popup state, FIFO advancement toasts (max 3 visible), settings, captions, and offline outbox.

use crate::gameplay::{KeymapConfig, PlayerInventory};
use crate::net::ApiClient;
use crate::state::{read_storage, write_storage};
use chrono::Utc;
use emc_core::{
    AdvancementDto, AdvancementToast, GameplayEvent, GameplayEventType, KnowledgeUnitDto, KuState,
    LearnedKuRecordDto, MindMapPayload, PlayerProgressDto, PopupTab, ProgressSyncRequest,
    ReadingLevel, SignErrorEnvelope, ToolTier, WorldManifest,
};
use emc_engine::{
    global_audio_settings, play_global_sound, set_global_muted, set_global_popup_ducked,
    set_global_volumes, GraphicsPreset, RenderBackendKind, SoundCue, TextureLayer,
};
use leptos::prelude::*;
use std::collections::{HashMap, VecDeque};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PopupSource {
    Ku {
        ku_id: String,
        icon: TextureLayer,
        insight_banner: Option<String>,
    },
    RegionMicroCard {
        region_id: String,
        region_name: String,
        block_type: String,
        signpost_line: String,
    },
    QuizChest {
        region_id: String,
        region_name: String,
    },
    AdvancementInsight {
        toast: AdvancementToast,
        linked_ku_id: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub struct ActivePopup {
    pub id: u64,
    pub source: PopupSource,
    pub opened_at_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlDeviceMode {
    Pc,
    Mobile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    Online,
    Saving,
    Offline { queued: usize },
}

#[derive(Clone, Debug)]
pub struct CaptionPulse {
    pub id: u64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct VisibleToast {
    pub toast: AdvancementToast,
    pub paused: bool,
    pub remaining_ms: u32,
}

#[derive(Clone, Debug)]
pub struct ClientSettings {
    pub muted: bool,
    pub master_vol: f32,
    pub sfx_vol: f32,
    pub ambience_vol: f32,
    pub graphics_preset: GraphicsPreset,
    pub view_distance: i32,
    pub fov_deg: f32,
    pub sensitivity: f32,
    pub captions_mode: bool,
    pub force_2d: bool,
    pub keymap: KeymapConfig,
    pub difficulty: emc_core::DifficultyMode,
}

impl Default for ClientSettings {
    fn default() -> Self {
        let a = global_audio_settings();
        Self {
            muted: a.muted,
            master_vol: a.master_volume,
            sfx_vol: a.sfx_volume,
            ambience_vol: a.ambience_volume,
            graphics_preset: GraphicsPreset::Fancy,
            view_distance: 6,
            fov_deg: 72.0,
            sensitivity: 0.0022,
            captions_mode: false,
            force_2d: false,
            keymap: KeymapConfig::default(),
            difficulty: emc_core::DifficultyMode::Scholar,
        }
    }
}

/// Complete live session store provided as Leptos context on `/world/:world_id`.
#[derive(Clone, Copy)]
pub struct WorldSessionStore {
    pub world_id: RwSignal<String>,
    pub manifest: RwSignal<Option<WorldManifest>>,
    pub progress: RwSignal<Option<PlayerProgressDto>>,
    pub kus: RwSignal<HashMap<String, KnowledgeUnitDto>>,
    pub mindmaps: RwSignal<HashMap<String, MindMapPayload>>,
    pub advancements: RwSignal<Vec<AdvancementDto>>,
    pub active_popup: RwSignal<Option<ActivePopup>>,
    pub active_popup_tab: RwSignal<PopupTab>,
    pub active_popup_level: RwSignal<ReadingLevel>,
    pub active_popup_require_quiz: RwSignal<bool>,
    pub active_popup_quiz_passed: RwSignal<bool>,
    pub next_popup_id: RwSignal<u64>,
    pub visible_toasts: RwSignal<Vec<VisibleToast>>,
    pub pending_toasts: RwSignal<VecDeque<AdvancementToast>>,
    pub pending_major_insight: RwSignal<Option<AdvancementToast>>,
    pub inventory: RwSignal<PlayerInventory>,
    pub inventory_open: RwSignal<bool>,
    pub crafting_table_open: RwSignal<bool>,
    pub codex_open: RwSignal<bool>,
    pub adv_tree_open: RwSignal<bool>,
    pub pause_open: RwSignal<bool>,
    pub map_open: RwSignal<bool>,
    pub guardian_open: RwSignal<bool>,
    pub coverage_board_open: RwSignal<bool>,
    pub settings: RwSignal<ClientSettings>,
    pub sync_status: RwSignal<SyncStatus>,
    pub outbox: RwSignal<Vec<GameplayEvent>>,
    pub session_rebreaks: RwSignal<HashMap<String, u16>>,
    pub waypoint_ku_id: RwSignal<Option<String>>,
    pub waypoint_pos: RwSignal<Option<[f32; 3]>>,
    pub active_hotbar_slot: RwSignal<usize>,
    pub backend_kind: RwSignal<Option<RenderBackendKind>>,
    pub sign_error: RwSignal<Option<SignErrorEnvelope>>,
    pub captions: RwSignal<Vec<CaptionPulse>>,
    pub xp_flash_text: RwSignal<Option<String>>,
    pub target_callout: RwSignal<Option<String>>,
    pub streaming_banner: RwSignal<Option<String>>,
    pub due_review_count: RwSignal<usize>,
    pub next_caption_id: RwSignal<u64>,
    pub block_break_ku_cursor: RwSignal<usize>,
    pub last_opened_ku_id: RwSignal<Option<String>>,
    pub pdf_completed: RwSignal<bool>,
    pub hand_swinging: RwSignal<bool>,
    pub hand_moving: RwSignal<bool>,
    pub is_crouching: RwSignal<bool>,
    pub device_mode: RwSignal<Option<ControlDeviceMode>>,
}

impl WorldSessionStore {
    pub fn new(world_id: String) -> Self {
        let mut settings = ClientSettings::default();
        if read_storage("emc_muted_v1").as_deref() == Some("true") {
            settings.muted = true;
            set_global_muted(true);
        }
        if read_storage("emc_captions_v1").as_deref() == Some("true") {
            settings.captions_mode = true;
        }
        if read_storage("emc_force_2d_v1").as_deref() == Some("true") {
            settings.force_2d = true;
        }
        if let Some(raw_km) = read_storage("emc_keymap_v1") {
            if let Ok(mut km) = serde_json::from_str::<KeymapConfig>(&raw_km) {
                km.normalize_legacy();
                settings.keymap = km;
            }
        }
        let saved_outbox = read_storage(&outbox_storage_key(&world_id))
            .and_then(|s| serde_json::from_str::<Vec<GameplayEvent>>(&s).ok())
            .unwrap_or_default();

        Self {
            world_id: RwSignal::new(world_id),
            manifest: RwSignal::new(None),
            progress: RwSignal::new(None),
            kus: RwSignal::new(HashMap::new()),
            mindmaps: RwSignal::new(HashMap::new()),
            advancements: RwSignal::new(Vec::new()),
            active_popup: RwSignal::new(None),
            active_popup_tab: RwSignal::new(PopupTab::Learn),
            active_popup_level: RwSignal::new(ReadingLevel::Grade8),
            active_popup_require_quiz: RwSignal::new(false),
            active_popup_quiz_passed: RwSignal::new(true),
            next_popup_id: RwSignal::new(1),
            visible_toasts: RwSignal::new(Vec::new()),
            pending_toasts: RwSignal::new(VecDeque::new()),
            pending_major_insight: RwSignal::new(None),
            inventory: RwSignal::new(PlayerInventory::empty()),
            inventory_open: RwSignal::new(false),
            crafting_table_open: RwSignal::new(false),
            codex_open: RwSignal::new(false),
            adv_tree_open: RwSignal::new(false),
            pause_open: RwSignal::new(false),
            map_open: RwSignal::new(false),
            guardian_open: RwSignal::new(false),
            coverage_board_open: RwSignal::new(false),
            settings: RwSignal::new(settings),
            sync_status: RwSignal::new(if saved_outbox.is_empty() {
                SyncStatus::Online
            } else {
                SyncStatus::Offline {
                    queued: saved_outbox.len(),
                }
            }),
            outbox: RwSignal::new(saved_outbox),
            session_rebreaks: RwSignal::new(HashMap::new()),
            waypoint_ku_id: RwSignal::new(None),
            waypoint_pos: RwSignal::new(None),
            active_hotbar_slot: RwSignal::new(0),
            backend_kind: RwSignal::new(None),
            sign_error: RwSignal::new(None),
            captions: RwSignal::new(Vec::new()),
            xp_flash_text: RwSignal::new(None),
            target_callout: RwSignal::new(None),
            streaming_banner: RwSignal::new(None),
            due_review_count: RwSignal::new(0),
            next_caption_id: RwSignal::new(1),
            block_break_ku_cursor: RwSignal::new(0),
            last_opened_ku_id: RwSignal::new(None),
            pdf_completed: RwSignal::new(false),
            hand_swinging: RwSignal::new(false),
            hand_moving: RwSignal::new(false),
            is_crouching: RwSignal::new(false),
            device_mode: RwSignal::new(None),
        }
    }

    pub fn sync_hotbar_from_inventory(&self) {
        let hotbar_ids = self.inventory.get_untracked().hotbar_wire_ids();
        self.progress.update(|opt| {
            if let Some(p) = opt {
                p.hotbar = hotbar_ids;
            }
        });
    }

    pub fn any_modal_open(&self) -> bool {
        self.device_mode.get().is_none()
            || self.active_popup.get().is_some()
            || self.inventory_open.get()
            || self.crafting_table_open.get()
            || self.codex_open.get()
            || self.adv_tree_open.get()
            || self.pause_open.get()
            || self.map_open.get()
            || self.guardian_open.get()
            || self.coverage_board_open.get()
            || self.sign_error.get().is_some()
            || self.pdf_completed.get()
    }

    pub fn play_cue(&self, cue: &SoundCue) {
        let cap = play_global_sound(cue);
        if self.settings.get_untracked().captions_mode {
            if let Some(text) = cap {
                self.push_caption(text);
            }
        }
    }

    pub fn push_caption(&self, text: String) {
        let id = self.next_caption_id.get_untracked();
        self.next_caption_id.set(id + 1);
        self.captions.update(|list| {
            list.push(CaptionPulse { id, text });
            if list.len() > 3 {
                list.remove(0);
            }
        });
        #[cfg(target_arch = "wasm32")]
        {
            let captions = self.captions;
            gloo_timers::callback::Timeout::new(2600, move || {
                captions.update(|list| list.retain(|c| c.id != id));
            })
            .forget();
        }
    }

    pub fn toggle_mute(&self) {
        let mut next = self.settings.get_untracked();
        next.muted = !next.muted;
        set_global_muted(next.muted);
        write_storage("emc_muted_v1", if next.muted { "true" } else { "false" });
        self.settings.set(next);
    }

    pub fn update_volumes(&self, master: f32, sfx: f32, ambience: f32) {
        let mut next = self.settings.get_untracked();
        next.master_vol = master.clamp(0.0, 1.0);
        next.sfx_vol = sfx.clamp(0.0, 1.0);
        next.ambience_vol = ambience.clamp(0.0, 1.0);
        set_global_volumes(next.master_vol, next.sfx_vol, next.ambience_vol);
        self.settings.set(next);
    }

    /// Opens a KU Knowledge Popup (`<150 ms`), remembering per-KU `last_active_tab` (`FR-503`).
    pub fn open_ku_popup(
        &self,
        ku_id: String,
        icon: TextureLayer,
        forced_tab: Option<PopupTab>,
        insight_banner: Option<String>,
    ) {
        let ku_opt = self.kus.get_untracked().get(&ku_id).cloned();
        // Flash Cards are available for every Knowledge Unit!
        let flashcards_avail = ku_opt.is_some();
        let remembered = self
            .progress
            .get_untracked()
            .and_then(|p| p.ku_states.get(&ku_id).map(|r| r.last_active_tab))
            .unwrap_or(PopupTab::Learn);
        let tab = forced_tab
            .unwrap_or(remembered)
            .normalized(flashcards_avail);

        let require_quiz_pass = ku_opt
            .as_ref()
            .map(|k| !k.quiz_ids.is_empty())
            .unwrap_or(true);

        let pid = self.next_popup_id.get_untracked();
        self.next_popup_id.set(pid.wrapping_add(1));

        set_global_popup_ducked(true);
        self.inventory_open.set(false);
        self.crafting_table_open.set(false);
        self.codex_open.set(false);
        self.adv_tree_open.set(false);
        self.map_open.set(false);
        self.active_popup_tab.set(tab);
        self.active_popup_level.set(ReadingLevel::Grade8);
        self.active_popup_require_quiz.set(require_quiz_pass);
        self.active_popup_quiz_passed.set(!require_quiz_pass);
        self.last_opened_ku_id.set(Some(ku_id.clone()));
        self.active_popup.set(Some(ActivePopup {
            id: pid,
            source: PopupSource::Ku {
                ku_id,
                icon,
                insight_banner,
            },
            opened_at_ms: now_ms(),
        }));
        self.play_cue(&SoundCue::PopupOpen);
    }

    /// Picks the next UNLEARNED Knowledge Unit from the uploaded PDF in natural chapter order.
    /// Returns `None` once all loaded KUs have been learned (never repeats completed quizzes!).
    pub fn next_pdf_ku_for_block_break(&self) -> Option<String> {
        let kus_map = self.kus.get_untracked();
        if kus_map.is_empty() {
            return None;
        }
        // Order KUs in manifest placement order so the player walks through the PDF sequentially
        let mut ordered_ids: Vec<String> = Vec::new();
        if let Some(m) = self.manifest.get_untracked() {
            for p in &m.placements {
                if let emc_core::Placement::KuCluster { ku_id, .. } = p {
                    if kus_map.contains_key(ku_id) && !ordered_ids.contains(ku_id) {
                        ordered_ids.push(ku_id.clone());
                    }
                }
            }
        }
        for kid in kus_map.keys() {
            if !ordered_ids.contains(kid) {
                ordered_ids.push(kid.clone());
            }
        }

        let prog = self.progress.get_untracked();
        let unlearned: Vec<String> = ordered_ids
            .into_iter()
            .filter(|id| {
                prog.as_ref()
                    .and_then(|p| p.ku_states.get(id))
                    .map(|r| !r.state.is_learned_or_mastered())
                    .unwrap_or(true)
            })
            .collect();

        if unlearned.is_empty() {
            return None;
        }

        // Prefer a KU different from the last one opened so consecutive quizzes are always distinct!
        let last = self.last_opened_ku_id.get_untracked();
        let chosen = unlearned
            .iter()
            .find(|id| last.as_deref() != Some(id.as_str()))
            .cloned()
            .unwrap_or_else(|| unlearned[0].clone());
        let cursor = self.block_break_ku_cursor.get_untracked();
        self.block_break_ku_cursor.set(cursor.wrapping_add(1));
        Some(chosen)
    }

    /// Returns `true` when EVERY Knowledge Unit across ALL chapters/regions of the uploaded PDF
    /// has been learned (quizzes passed).
    pub fn is_entire_pdf_completed(&self) -> bool {
        let Some(prog) = self.progress.get_untracked() else {
            return false;
        };
        let mut all_ku_ids: Vec<String> = Vec::new();
        if let Some(m) = self.manifest.get_untracked() {
            for p in &m.placements {
                if let emc_core::Placement::KuCluster { ku_id, .. } = p {
                    if !all_ku_ids.contains(ku_id) {
                        all_ku_ids.push(ku_id.clone());
                    }
                }
            }
        }
        if all_ku_ids.is_empty() {
            all_ku_ids = self.kus.get_untracked().keys().cloned().collect();
        }
        if all_ku_ids.is_empty() {
            return false;
        }
        all_ku_ids.iter().all(|id| {
            prog.ku_states
                .get(id)
                .map(|r| r.state.is_learned_or_mastered())
                .unwrap_or(false)
        })
    }

    pub fn can_close_active_popup(&self) -> bool {
        if self.active_popup.get_untracked().is_none() {
            return true;
        }
        !self.active_popup_require_quiz.get_untracked()
            || self.active_popup_quiz_passed.get_untracked()
    }

    /// Reactive version of `can_close_active_popup` for UI lock indicators.
    pub fn is_active_popup_locked(&self) -> bool {
        self.active_popup_require_quiz.get() && !self.active_popup_quiz_passed.get()
    }

    pub fn mark_active_popup_quiz_passed(&self) {
        self.active_popup_quiz_passed.set(true);
    }

    pub fn open_region_micro_card(&self, region_id: String, block_type: String) {
        let (region_name, signpost_line) = self
            .manifest
            .get_untracked()
            .and_then(|m| m.regions.into_iter().find(|r| r.id == region_id))
            .map(|r| {
                (
                    r.name,
                    r.signpost_line.unwrap_or_else(|| {
                        "Explore this chapter's glowing Knowledge Ores!".to_string()
                    }),
                )
            })
            .unwrap_or_else(|| {
                (
                    "New Region".to_string(),
                    "Break glowing ores to learn!".to_string(),
                )
            });
        let pid = self.next_popup_id.get_untracked();
        self.next_popup_id.set(pid.wrapping_add(1));
        set_global_popup_ducked(true);
        self.active_popup_tab.set(PopupTab::Learn);
        self.active_popup_level.set(ReadingLevel::Grade8);
        self.active_popup_require_quiz.set(false);
        self.active_popup_quiz_passed.set(true);
        self.active_popup.set(Some(ActivePopup {
            id: pid,
            source: PopupSource::RegionMicroCard {
                region_id,
                region_name,
                block_type,
                signpost_line,
            },
            opened_at_ms: now_ms(),
        }));
        self.play_cue(&SoundCue::PopupOpen);
    }

    pub fn open_quiz_chest(&self, region_id: String) {
        let region_name = self
            .manifest
            .get_untracked()
            .and_then(|m| m.regions.into_iter().find(|r| r.id == region_id))
            .map(|r| r.name)
            .unwrap_or_else(|| "Chapter".to_string());
        let pid = self.next_popup_id.get_untracked();
        self.next_popup_id.set(pid.wrapping_add(1));
        set_global_popup_ducked(true);
        self.active_popup_tab.set(PopupTab::Quiz);
        self.active_popup_level.set(ReadingLevel::Grade8);
        self.active_popup_require_quiz.set(true);
        self.active_popup_quiz_passed.set(false);
        self.active_popup.set(Some(ActivePopup {
            id: pid,
            source: PopupSource::QuizChest {
                region_id,
                region_name,
            },
            opened_at_ms: now_ms(),
        }));
        self.play_cue(&SoundCue::PopupOpen);
    }

    pub fn open_advancement_insight(&self, toast: AdvancementToast, linked_ku_id: Option<String>) {
        let pid = self.next_popup_id.get_untracked();
        self.next_popup_id.set(pid.wrapping_add(1));
        set_global_popup_ducked(true);
        self.adv_tree_open.set(false);
        self.active_popup_tab.set(PopupTab::Learn);
        self.active_popup_level.set(ReadingLevel::Grade8);
        self.active_popup_require_quiz.set(false);
        self.active_popup_quiz_passed.set(true);
        self.active_popup.set(Some(ActivePopup {
            id: pid,
            source: PopupSource::AdvancementInsight {
                toast,
                linked_ku_id,
            },
            opened_at_ms: now_ms(),
        }));
        self.play_cue(&SoundCue::PopupOpen);
    }

    pub fn close_popup(&self) {
        set_global_popup_ducked(false);
        self.active_popup.set(None);
        // If the learner just completed the entire PDF & every quiz, exit the world!
        if self.is_entire_pdf_completed() && !self.pdf_completed.get_untracked() {
            self.pending_major_insight.set(None);
            self.play_cue(&SoundCue::Advancement {
                name: "You're all set up!".to_string(),
            });
            self.pdf_completed.set(true);
            return;
        }
        // If a major advancement queued for auto-open while another popup was open (FR-702), show it now!
        if let Some(major) = self.pending_major_insight.get_untracked() {
            self.pending_major_insight.set(None);
            self.open_advancement_insight(major, None);
        }
    }

    /// Strict FIFO Advancement Toast Queue (`FR-701 / §10.5`): max 3 visible, rest queued politely!
    pub fn enqueue_advancements(&self, toasts: Vec<AdvancementToast>) {
        for toast in toasts {
            let name = toast.name.clone();
            let tid = toast.id;
            let insight = toast.insight_text.clone();
            self.advancements.update(|list| {
                if let Some(a) = list.iter_mut().find(|a| a.id == tid) {
                    a.earned = true;
                    a.insight_text = Some(insight);
                }
            });
            if toast.auto_open_modal {
                if self.active_popup.get_untracked().is_none() {
                    self.open_advancement_insight(toast.clone(), None);
                } else {
                    self.pending_major_insight.set(Some(toast.clone()));
                }
            }
            self.pending_toasts.update(|q| q.push_back(toast));
            self.play_cue(&SoundCue::Advancement { name });
        }
        self.pump_toast_queue();
    }

    pub fn pump_toast_queue(&self) {
        let mut vis = self.visible_toasts.get_untracked();
        let mut q = self.pending_toasts.get_untracked();
        let mut changed = false;
        while vis.len() < 3 {
            if let Some(next) = q.pop_front() {
                vis.push(VisibleToast {
                    toast: next,
                    paused: false,
                    remaining_ms: 5000, // Full 5000ms dwell even in reduced-motion (`CON-F03`)
                });
                changed = true;
            } else {
                break;
            }
        }
        if changed {
            self.visible_toasts.set(vis);
            self.pending_toasts.set(q);
        }
    }

    pub fn tick_toasts(&self, dt_ms: u32) {
        let mut removed = false;
        self.visible_toasts.update(|vis| {
            for t in vis.iter_mut() {
                if !t.paused {
                    t.remaining_ms = t.remaining_ms.saturating_sub(dt_ms);
                }
            }
            let before = vis.len();
            vis.retain(|t| t.remaining_ms > 0);
            if vis.len() != before {
                removed = true;
            }
        });
        if removed {
            self.pump_toast_queue();
        }
    }

    pub fn dismiss_toast(&self, id: u8) {
        self.visible_toasts
            .update(|vis| vis.retain(|t| t.toast.id != id));
        self.pump_toast_queue();
    }

    pub fn set_toast_paused(&self, id: u8, paused: bool) {
        self.visible_toasts.update(|vis| {
            if let Some(t) = vis.iter_mut().find(|t| t.toast.id == id) {
                t.paused = paused;
            }
        });
    }

    /// Sets a compass waypoint to `ku_id`'s cluster position in `WorldManifest.placements` (`FR-505`).
    pub fn set_waypoint_to_ku(&self, ku_id: &str) -> bool {
        let Some(manifest) = self.manifest.get_untracked() else {
            return false;
        };
        for p in &manifest.placements {
            if let emc_core::Placement::KuCluster {
                ku_id: pid,
                cluster,
                ..
            } = p
            {
                if pid == ku_id {
                    if let Some(first) = cluster.first() {
                        self.waypoint_ku_id.set(Some(ku_id.to_string()));
                        self.waypoint_pos.set(Some([
                            first[0] as f32 + 0.5,
                            first[1] as f32,
                            first[2] as f32 + 0.5,
                        ]));
                        self.push_caption(format!("Compass set to {ku_id}"));
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Appends a mutation event to the durable local outbox & applies optimistic `emc-core` math!
    pub fn queue_event(&self, ev: GameplayEvent, optimistic_xp: u32) {
        if optimistic_xp > 0 {
            self.apply_optimistic_xp(optimistic_xp);
        }
        self.outbox.update(|list| {
            list.push(ev);
        });
        self.persist_outbox_local();
    }

    pub fn apply_optimistic_xp(&self, delta: u32) {
        self.progress.update(|opt| {
            if let Some(p) = opt {
                p.total_xp = p.total_xp.saturating_add(delta);
                let lp = emc_core::xp::compute_level_progress(p.total_xp);
                p.level = lp.level;
                p.xp_in_level = lp.xp_in_level;
                p.xp_for_next_level = lp.xp_for_next_level;
            }
        });
        self.xp_flash_text.set(Some(format!("+{delta} XP")));
        #[cfg(target_arch = "wasm32")]
        {
            let flash = self.xp_flash_text;
            gloo_timers::callback::Timeout::new(1500, move || {
                flash.set(None);
            })
            .forget();
        }
    }

    pub fn mark_ku_optimistic_learned(&self, ku_id: &str) -> u32 {
        let mut awarded = 0u32;
        let total_kus = self.kus.get_untracked().len().max(1);
        self.progress.update(|opt| {
            if let Some(p) = opt {
                let rec =
                    p.ku_states
                        .entry(ku_id.to_string())
                        .or_insert_with(|| LearnedKuRecordDto {
                            state: KuState::Discovered,
                            ku_xp_awarded: 0,
                            rebreak_count: 0,
                            had_missed_quiz: false,
                            last_active_tab: PopupTab::Learn,
                            next_review_due_at: None,
                        });
                let (new_pool, pay) = emc_core::claim_ku_pool_xp(rec.ku_xp_awarded);
                rec.ku_xp_awarded = new_pool;
                if rec.state == KuState::Discovered {
                    rec.state = KuState::Learned;
                }
                awarded = pay;
                p.kus_learned_count = p
                    .ku_states
                    .values()
                    .filter(|r| r.state.is_learned_or_mastered())
                    .count();
                p.tool_tier = emc_core::tiers::evaluate_tool_tier(
                    p.kus_learned_count,
                    p.kus_mastered_count,
                    total_kus,
                );
            }
        });
        if awarded > 0 {
            self.apply_optimistic_xp(awarded);
        }
        awarded
    }

    /// Reconciles local reactive progress against the authoritative server `PlayerProgressDto`,
    /// firing upgrade / gate-unlock cues when tool tier or unlocked regions advance!
    pub fn reconcile_progress(
        &self,
        mut server: PlayerProgressDto,
        new_advs: Vec<AdvancementToast>,
    ) {
        let prev = self.progress.get_untracked();
        if let Some(old) = &prev {
            // Monotonically preserve taught block types so racing sync/quiz responses
            // never forget a block type the player already broke!
            for (rid, blocks) in &old.taught_block_types {
                let entry = server.taught_block_types.entry(rid.clone()).or_default();
                for b in blocks {
                    if !entry.iter().any(|x| x == b) {
                        entry.push(b.clone());
                    }
                }
            }
            if server.tool_tier > old.tool_tier {
                let tier_name = match server.tool_tier {
                    ToolTier::Wooden => "Wooden Pickaxe",
                    ToolTier::Stone => "Stone Pickaxe",
                    ToolTier::Iron => "Iron Pickaxe",
                    ToolTier::Diamond => "Diamond Scholar's Pickaxe",
                };
                self.push_caption(format!("Pickaxe upgraded: {tier_name}!"));
                self.play_cue(&SoundCue::OreReveal);
            }
            if server.unlocked_regions.len() > old.unlocked_regions.len() {
                self.play_cue(&SoundCue::RuneDoorDissolve);
            }
        }
        if let Ok(raw) = serde_json::to_string(&server) {
            let key = snapshot_storage_key(&self.world_id.get_untracked());
            write_storage(&key, &raw);
            crate::net::idb_put_async(key, raw);
        }
        self.progress.set(Some(server));
        if !new_advs.is_empty() {
            self.enqueue_advancements(new_advs);
        }
    }

    pub fn persist_outbox_local(&self) {
        let wid = self.world_id.get_untracked();
        let list = self.outbox.get_untracked();
        if let Ok(raw) = serde_json::to_string(&list) {
            let key = outbox_storage_key(&wid);
            write_storage(&key, &raw);
            crate::net::idb_put_async(key, raw);
        }
    }

    /// Flushes queued `GameplayEvent`s + current `(position, yaw_pitch, hotbar)` to `PUT /api/worlds/{id}/progress`.
    /// Handles offline queuing (`§13 Row 14`) and `409 REVISION_CONFLICT` rebase automatically (`ADR-F05`).
    pub async fn flush_sync(
        &self,
        api: &ApiClient,
        position: Option<[f32; 3]>,
        yaw_pitch: Option<[f32; 2]>,
    ) {
        let wid = self.world_id.get_untracked();
        let events = self.outbox.get_untracked();
        let prog = self.progress.get_untracked();
        let base_revision = prog.as_ref().map(|p| p.revision).unwrap_or(1);
        let hotbar = prog.as_ref().map(|p| p.hotbar.clone());
        let batch: Vec<GameplayEvent> = events.iter().take(500).cloned().collect();
        let sent_ids: Vec<Uuid> = batch.iter().map(|e| e.event_id).collect();

        self.sync_status.set(SyncStatus::Saving);
        let req = ProgressSyncRequest {
            base_revision,
            client_timestamp: Utc::now(),
            position,
            yaw_pitch,
            hotbar,
            placed_blocks: None,
            settings: None,
            events: batch,
        };

        match api.put_progress(&wid, &req).await {
            Ok(resp) => {
                self.outbox
                    .update(|list| list.retain(|e| !sent_ids.contains(&e.event_id)));
                self.persist_outbox_local();
                self.reconcile_progress(resp.progress, resp.new_advancements);
                let remaining = self.outbox.get_untracked().len();
                self.sync_status.set(if remaining == 0 {
                    SyncStatus::Online
                } else {
                    SyncStatus::Offline { queued: remaining }
                });
            }
            Err(err) if err.code() == Some("REVISION_CONFLICT") => {
                // Rebase onto server revision (`ADR-F05`)
                if let Ok(fresh) = api.get_progress(&wid).await {
                    self.progress.set(Some(fresh));
                    self.sync_status.set(SyncStatus::Online);
                }
            }
            Err(_) => {
                let queued = self.outbox.get_untracked().len();
                self.sync_status.set(SyncStatus::Offline { queued });
            }
        }
    }

    pub fn make_event(&self, event_type: GameplayEventType) -> GameplayEvent {
        GameplayEvent {
            event_id: Uuid::new_v4(),
            event_type,
            at: None,
            block: None,
            ku_id: None,
            region_id: None,
            tab: None,
            value: None,
            local_hour: None,
        }
    }
}

pub fn outbox_storage_key(world_id: &str) -> String {
    format!("emc_outbox_v1_{world_id}")
}

pub fn snapshot_storage_key(world_id: &str) -> String {
    format!("emc_snapshot_v1_{world_id}")
}

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.performance())
            .map(|p| p.now())
            .unwrap_or(0.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}
