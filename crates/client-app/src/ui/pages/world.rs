//! Main World Viewport Page (`/world/:world_id`) uniting:
//! - Unified 3D (`Wgpu3dRenderer`: WebGPU -> WebGL2) & P0 2D (`ExpeditionMap2dRenderer`) rendering
//! - Server manifest/progress/region/chunk hydration + `<150 ms` KU/MindMap prefetch cache
//! - Exactly ONE `requestAnimationFrame` loop + RAII DOM listeners + 10s autosave (zero leaks)
//! - Exact `FR-402` break-reveal FSM, `§13 Row 16` popup pause & key teardown, `FR-406` placement
//! - Accessible keyboard/2D station & ore interaction bar + all HUD/modal overlays!

use crate::gameplay::{
    evaluate_block_break_reveal, lookup_item, on_popup_close, on_popup_open, BreakRevealAction,
};
#[cfg(target_arch = "wasm32")]
use crate::gameplay::{item_display_name, KeyAction};
use crate::net::ManifestFetchResult;
#[cfg(target_arch = "wasm32")]
use crate::state::SyncStatus;
use crate::state::{
    read_storage, snapshot_storage_key, AuthStore, ControlDeviceMode, ThemeStore, WorldSessionStore,
};
use crate::ui::advancements::AdvancementTreeModal;
use crate::ui::codex::CodexModal;
use crate::ui::guardian::GuardianModal;
use crate::ui::hud::WorldHud;
use crate::ui::inventory::InventoryModal;
use crate::ui::popup::KnowledgePopupModal;
use crate::ui::primitives::{McButton, McButtonVariant, McSign};
use crate::ui::settings::PauseSettingsModal;
use crate::ui::world_map::{CoverageBoardModal, WorldMapModal};
use emc_core::{
    CurriculumBlockType, ErrorCode, GameplayEventType, Placement, PlayerProgressDto, PopupTab,
    SignErrorEnvelope, StructurePlacementType, ToolTier,
};
use emc_engine::{
    play_global_sound, set_global_biome_ambience, BlockBinding, SoundCue, TargetBlock,
    TextureLayer, ThemePalette, VoxelId, WorldRenderer, WorldSimulation,
};
#[cfg(target_arch = "wasm32")]
use emc_engine::{
    render_hud_minimap, set_global_popup_ducked, BlockMaterial, ExpeditionMap2dRenderer,
    FallbackReason, SimEvent, Wgpu3dRenderer,
};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use std::collections::HashSet;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Debug, PartialEq)]
struct ActionEntry {
    label: String,
    kind: ActionKind,
    voxel: VoxelId,
    pos: [i32; 3],
    region_id: String,
    ku_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionKind {
    BreakOre,
    BreakCrystal,
    BreakChapterBlock,
    QuizChest,
    LoreBookshelf,
    StoryCampfire,
    GuardianShrine,
    CoverageBoard,
}

#[component]
pub fn WorldPage() -> impl IntoView {
    let params = use_params_map();
    let world_id = params.read_untracked().get("world_id").unwrap_or_default();

    let auth = expect_context::<AuthStore>();
    let theme_store = expect_context::<ThemeStore>();
    let session = WorldSessionStore::new(world_id.clone());
    provide_context(session);

    let canvas_ref = NodeRef::<leptos::html::Canvas>::new();
    let minimap_ref = NodeRef::<leptos::html::Canvas>::new();
    let loading = RwSignal::new(true);
    let load_error = RwSignal::new(Option::<String>::None);
    #[cfg(target_arch = "wasm32")]
    let pointer_locked = RwSignal::new(false);
    let fallback_notice = RwSignal::new(Option::<String>::None);
    let show_quick_bar = RwSignal::new(true);

    let sim_sv = StoredValue::new_local(None::<WorldSimulation>);
    let renderer_sv = StoredValue::new_local(None::<Box<dyn WorldRenderer>>);
    let ignored_keys = StoredValue::new_local(HashSet::<String>::new());
    let held_keys = StoredValue::new_local(HashSet::<String>::new());
    #[cfg(target_arch = "wasm32")]
    let hover_ndc = StoredValue::new_local(None::<[f32; 2]>);
    let last_modal_open = StoredValue::new_local(false);
    let loaded_regions = StoredValue::new_local(HashSet::<String>::new());
    let world_ready = RwSignal::new(false);
    let touch_look = StoredValue::new_local(None::<(i32, f64, f64)>);
    let likely_mobile = detect_likely_mobile();

    // 1. Hydrate from local snapshot immediately + fetch live manifest, progress, advancements, regions (with chunks)
    {
        let wid = world_id.clone();
        spawn_local(async move {
            if let Some(raw) = read_storage(&snapshot_storage_key(&wid)) {
                if let Ok(cached_prog) = serde_json::from_str::<PlayerProgressDto>(&raw) {
                    session.progress.set(Some(cached_prog));
                }
            }

            auth.load_runtime_config().await;
            let api = auth.api_client();
            let manifest = match api.get_manifest(&wid, None).await {
                Ok(ManifestFetchResult::Fresh { manifest, .. }) => *manifest,
                Ok(ManifestFetchResult::NotModified) => {
                    load_error.set(Some(
                        "World manifest was empty — please reload.".to_string(),
                    ));
                    loading.set(false);
                    return;
                }
                Err(err) => {
                    load_error.set(Some(err.to_sign_envelope().error.sign_body));
                    loading.set(false);
                    return;
                }
            };

            let world_theme = ThemePalette::parse_theme_str(&manifest.theme);
            theme_store.theme.set(world_theme);
            let mut sim = WorldSimulation::from_manifest(&manifest);

            // Fetch authoritative progress
            let mut latest_prog = session.progress.get_untracked();
            if let Ok(prog) = api.get_progress(&wid).await {
                apply_progress_to_sim(&mut sim, &prog);
                latest_prog = Some(prog.clone());
                session.progress.set(Some(prog));
            } else if let Some(cached) = &latest_prog {
                apply_progress_to_sim(&mut sim, cached);
            }

            let region_ids: Vec<String> = manifest.regions.iter().map(|r| r.id.clone()).collect();

            // Fetch unlocked regions BEFORE clearing the loading overlay so frame 1 has
            // real server voxel chunks + full KuCache (<150 ms popup open) + Quest Tracker counts!
            let mut mm_prefetch_ids = Vec::new();
            let mut initial_kus = session.kus.get_untracked();
            for rid in &region_ids {
                if let Ok(reg) = api.get_region(&wid, rid).await {
                    sim.world.load_region(&reg, &manifest, latest_prog.as_ref());
                    loaded_regions.update_value(|set| {
                        set.insert(rid.clone());
                    });
                    for ku in reg.kus {
                        if ku.mindmap_available && mm_prefetch_ids.len() < 8 {
                            mm_prefetch_ids.push(ku.id.clone());
                        }
                        initial_kus.insert(ku.id.clone(), ku);
                    }
                }
            }
            // Populate seamless baseline terrain across any still-locked regions so zero void gaps appear
            sim.world.fill_unloaded_terrain_baseline(&manifest);
            // Guarantee the player is never spawned or restored embedded inside solid blocks
            sim.ensure_safe_player_position();
            // Keep simulation paused until the device-picker / initial modal is dismissed
            sim.set_paused(session.any_modal_open());
            // Gently pitch camera slightly downward (-0.18 rad) on first load if pitch is 0
            // so the player immediately sees voxel terrain & glowing ores ahead!
            if sim.player.pitch.abs() < 0.001 {
                sim.player.pitch = -0.18;
                sim.player.target_pitch = -0.18;
            }
            session.kus.set(initial_kus);
            session.manifest.set(Some(manifest.clone()));
            sim_sv.set_value(Some(sim));
            loading.set(false);
            world_ready.set(true);

            // Start gentle theme ambience (`PRD §10.8`)
            set_global_biome_ambience(world_theme);

            // Fetch advancements + due review count
            if let Ok(advs) = api.get_advancements(&wid).await {
                session.advancements.set(advs);
            }
            if let Ok(revs) = api.get_reviews_due(&wid).await {
                session.due_review_count.set(revs.ku_ids.len());
            }

            // Flush any offline queued events from a previous session
            if !session.outbox.get_untracked().is_empty() {
                session.flush_sync(&api, None, None).await;
            }

            // Prefetch mind maps for early KUs so Mind Map tab opens instantaneously
            for kid in mm_prefetch_ids {
                if let Ok(mm) = api.get_mindmap(&kid).await {
                    session.mindmaps.update(|m| {
                        m.insert(kid, mm);
                    });
                }
            }
        });
    }

    // 2. Initialize Renderer (WebGPU -> WebGL2 -> P0 2D Expedition Map fallback) once world_ready + canvas mounted
    #[cfg(target_arch = "wasm32")]
    {
        Effect::new(move |_| {
            if !world_ready.get() {
                return;
            }
            let Some(canvas) = canvas_ref.get() else {
                return;
            };
            if renderer_sv.with_value(|r| r.is_some()) {
                return;
            }
            let Some(manifest) = session.manifest.get_untracked() else {
                return;
            };
            let settings = session.settings.get_untracked();
            let theme = theme_store.theme.get_untracked();
            let seed = u32::from_str_radix(&manifest.seed, 16).unwrap_or(0x9F27_C0DE);
            let canvas_el: web_sys::HtmlCanvasElement = canvas;

            spawn_local(async move {
                let win = web_sys::window();
                let dpr_cap = if likely_mobile {
                    settings.graphics_preset.dpr_cap().min(1.5)
                } else {
                    settings.graphics_preset.dpr_cap()
                };
                let dpr = win
                    .as_ref()
                    .map(|w| w.device_pixel_ratio() as f32)
                    .unwrap_or(1.0)
                    .min(dpr_cap);
                let w = canvas_el.client_width().max(320) as u32;
                let h = canvas_el.client_height().max(240) as u32;
                let max_px = if likely_mobile { 1920 } else { 4096 };
                canvas_el.set_width((((w as f32) * dpr).round() as u32).clamp(1, max_px));
                canvas_el.set_height((((h as f32) * dpr).round() as u32).clamp(1, max_px));

                let mut chosen: Option<Box<dyn WorldRenderer>> = None;
                if settings.force_2d {
                    if let Ok(r2d) = ExpeditionMap2dRenderer::new(
                        canvas_el.clone(),
                        theme,
                        seed,
                        FallbackReason::UserSelected2dMode,
                    ) {
                        fallback_notice.set(Some(
                            "2D Expedition Map Mode active — click any tile or use the action bar below to mine and learn."
                                .to_string(),
                        ));
                        chosen = Some(Box::new(r2d));
                    }
                } else {
                    match Wgpu3dRenderer::try_new(
                        canvas_el.clone(),
                        theme,
                        seed,
                        settings.graphics_preset,
                    )
                    .await
                    {
                        Ok(r3d) => {
                            chosen = Some(Box::new(r3d));
                        }
                        Err(err_3d) => {
                            web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(&format!(
                                "[emc] 3D renderer unavailable ({err_3d}); falling back to 2D Expedition Map"
                            )));
                            let fresh_canvas = canvas_el
                                .clone_node()
                                .ok()
                                .and_then(|n| n.dyn_into::<web_sys::HtmlCanvasElement>().ok())
                                .inspect(|fresh| {
                                    fresh.set_width(((w as f32) * dpr).round() as u32);
                                    fresh.set_height(((h as f32) * dpr).round() as u32);
                                    if let Some(parent) = canvas_el.parent_node() {
                                        let _ = parent.replace_child(fresh, &canvas_el);
                                    }
                                })
                                .unwrap_or_else(|| canvas_el.clone());
                            match ExpeditionMap2dRenderer::new(
                                fresh_canvas,
                                theme,
                                seed,
                                FallbackReason::NoWebGpuOrWebGl2,
                            ) {
                                Ok(r2d) => {
                                    fallback_notice.set(Some(
                                        "WebGL2/WebGPU unavailable — running in 2D Expedition Map Mode (all learning, quizzes, and quests work identically!)."
                                            .to_string(),
                                    ));
                                    chosen = Some(Box::new(r2d));
                                }
                                Err(err_2d) => {
                                    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(
                                        &format!(
                                            "[emc] 2D fallback renderer also failed: {err_2d}"
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                }

                if let Some(mut rend) = chosen {
                    rend.resize(w, h, dpr);
                    rend.apply_theme_and_a11y(
                        theme,
                        theme_store.colorblind_patterns.get_untracked(),
                        theme_store.reduced_motion.get_untracked(),
                        settings.graphics_preset.default_glow(),
                        4,
                    );
                    sim_sv.with_value(|sim_opt| {
                        if let Some(sim) = sim_opt.as_ref() {
                            for chunk in sim.world.chunks.values() {
                                rend.sync_chunk(sim, chunk);
                            }
                        }
                    });
                    session.backend_kind.set(Some(rend.backend_kind()));
                    renderer_sv.set_value(Some(rend));
                }
            });
        });
    }

    // 3. Watch modal open/close transitions -> exact §13 Row 16 pointer-lock & movement-key teardown
    {
        Effect::new(move |_| {
            let is_open = session.any_modal_open();
            let prev = last_modal_open.get_value();
            if is_open != prev {
                last_modal_open.set_value(is_open);
                sim_sv.update_value(|sim_opt| {
                    if let Some(sim) = sim_opt.as_mut() {
                        ignored_keys.update_value(|ig| {
                            if is_open {
                                on_popup_open(sim, ig);
                            } else {
                                on_popup_close(sim, ig);
                                // Only suppress keys that are actually held down right now, so closing
                                // a modal with a mouse click never swallows the very next `E` press!
                                held_keys.with_value(|held| {
                                    ig.retain(|k| held.contains(k));
                                });
                            }
                        });
                    }
                });
            }
        });
    }

    // 4. Sync theme, a11y, waypoint, and progress changes to simulation & renderer
    {
        Effect::new(move |_| {
            let theme = theme_store.theme.get();
            let cb = theme_store.colorblind_patterns.get();
            let rm = theme_store.reduced_motion.get();
            let settings = session.settings.get();
            let wp = session.waypoint_pos.get();
            let prog = session.progress.get();

            let mut cleared_doors = Vec::new();
            let mut regions_to_fetch = Vec::new();
            let manifest_opt = session.manifest.get_untracked();
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    sim.reduced_motion = rm;
                    sim.waypoint = wp;
                    sim.player.fov_deg = settings.fov_deg;
                    sim.player.sensitivity = settings.sensitivity;
                    if let Some(p) = &prog {
                        sim.tool_tier = p.tool_tier;
                        sim.world.free_roam = p.free_roam;
                        sim.world.guardian_gold_border = p.guardian_passed;
                        sim.world.unlocked_regions = p.unlocked_regions.iter().cloned().collect();
                        if let Some(ref m) = manifest_opt {
                            cleared_doors = sim.world.dissolve_unlocked_gates(m);
                            loaded_regions.with_value(|loaded| {
                                for r in &m.regions {
                                    let is_unlocked =
                                        p.free_roam || p.unlocked_regions.contains(&r.id);
                                    if is_unlocked && !loaded.contains(&r.id) {
                                        regions_to_fetch.push(r.id.clone());
                                    }
                                }
                            });
                        }
                    }
                }
            });
            renderer_sv.update_value(|rend_opt| {
                if let Some(rend) = rend_opt.as_mut() {
                    rend.apply_theme_and_a11y(
                        theme,
                        cb,
                        rm,
                        settings.graphics_preset.default_glow(),
                        4,
                    );
                    rend.set_waypoint(wp);
                    if !cleared_doors.is_empty() {
                        sim_sv.with_value(|sim_opt| {
                            if let Some(sim) = sim_opt.as_ref() {
                                for pos in &cleared_doors {
                                    rend.apply_block_delta(sim, *pos, VoxelId::Air);
                                }
                            }
                        });
                    }
                }
            });

            // Stream chunks & KUs for any newly unlocked regions so the world expands seamlessly!
            if !regions_to_fetch.is_empty() {
                if let Some(m) = manifest_opt {
                    let wid = session.world_id.get_untracked();
                    let prog_snap = prog.clone();
                    for rid in regions_to_fetch {
                        loaded_regions.update_value(|s| {
                            s.insert(rid.clone());
                        });
                        let wid_c = wid.clone();
                        let m_c = m.clone();
                        let p_c = prog_snap.clone();
                        spawn_local(async move {
                            auth.load_runtime_config().await;
                            let api = auth.api_client();
                            if let Ok(reg) = api.get_region(&wid_c, &rid).await {
                                let new_kus = reg.kus.clone();
                                sim_sv.update_value(|sim_opt| {
                                    if let Some(sim) = sim_opt.as_mut() {
                                        sim.world.load_region(&reg, &m_c, p_c.as_ref());
                                        sim.ensure_safe_player_position();
                                    }
                                });
                                session.kus.update(|map| {
                                    for ku in new_kus {
                                        map.insert(ku.id.clone(), ku);
                                    }
                                });
                            }
                        });
                    }
                }
            }
        });
    }

    // 5. Shared gameplay structure interaction helpers
    let execute_action_entry = Callback::new(move |entry: ActionEntry| match entry.kind {
        ActionKind::BreakOre | ActionKind::BreakCrystal | ActionKind::BreakChapterBlock => {
            let target = TargetBlock {
                pos: entry.pos,
                adjacent_place_pos: [entry.pos[0], entry.pos[1] + 1, entry.pos[2]],
                voxel: entry.voxel,
                region_id: entry.region_id.clone(),
                binding: entry.ku_id.clone().map(|kid| BlockBinding {
                    region_id: entry.region_id.clone(),
                    ku_id: Some(kid),
                    structure: None,
                    is_beacon_plaza: false,
                    gate_for_region: None,
                }),
            };
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    if !sim.reduced_motion {
                        sim.spawn_break_particles(target.pos, target.voxel, 10);
                    }
                }
            });
            handle_block_broken(target, session, auth, sim_sv, renderer_sv);
        }
        ActionKind::QuizChest => {
            session.open_quiz_chest(entry.region_id);
        }
        ActionKind::LoreBookshelf => {
            session.codex_open.set(true);
            session.play_cue(&SoundCue::UiClick);
        }
        ActionKind::StoryCampfire => {
            let kus_map = session.kus.get_untracked();
            let first_ku = kus_map
                .values()
                .find(|k| k.region_id.as_deref() == Some(entry.region_id.as_str()))
                .or_else(|| kus_map.values().next())
                .cloned();
            if let Some(ku) = first_ku {
                session.open_ku_popup(
                    ku.id,
                    TextureLayer::StoryCampfire,
                    Some(PopupTab::Learn),
                    Some(
                        "Story Campfire — Warm up by reviewing this chapter's worked analogy!"
                            .to_string(),
                    ),
                );
            }
        }
        ActionKind::GuardianShrine => {
            session.guardian_open.set(true);
            session.play_cue(&SoundCue::UiClick);
        }
        ActionKind::CoverageBoard => {
            session.coverage_board_open.set(true);
            session.play_cue(&SoundCue::UiClick);
        }
    });

    // 6. Single rAF loop + RAII DOM listeners + 10s autosave (zero leaks on cleanup!)
    #[cfg(target_arch = "wasm32")]
    {
        let raf_id = StoredValue::new_local(None::<i32>);
        let raf_cb = StoredValue::new_local(None::<Closure<dyn FnMut(f64)>>);
        let listeners = StoredValue::new_local(Vec::<gloo_events::EventListener>::new());
        let autosave_timer = StoredValue::new_local(None::<gloo_timers::callback::Interval>);

        // Launch single rAF loop
        {
            let last_ts = StoredValue::new_local(0.0f64);
            let minimap_acc = StoredValue::new_local(0.0f32);

            let closure = Closure::wrap(Box::new(move |ts: f64| {
                let prev = last_ts.get_value();
                last_ts.set_value(ts);
                let dt_secs = if prev > 0.0 {
                    ((ts - prev) / 1000.0).clamp(0.001, 0.05) as f32
                } else {
                    1.0 / 60.0
                };

                session.tick_toasts((dt_secs * 1000.0) as u32);

                let mut sim_events = Vec::new();
                let mut target_label = None;
                let is_2d = session
                    .backend_kind
                    .get_untracked()
                    .map(|b| b.is_2d())
                    .unwrap_or(false);

                let active_slot = session.active_hotbar_slot.get_untracked();
                let held_pickaxe = session
                    .inventory
                    .get_untracked()
                    .slot(active_slot)
                    .and_then(|st| lookup_item(&st.item_id))
                    .and_then(|def| def.pickaxe_tier);

                sim_sv.update_value(|sim_opt| {
                    if let Some(sim) = sim_opt.as_mut() {
                        sim.held_pickaxe = held_pickaxe;
                        if is_2d {
                            // REV-009: Run 2D movement through sim.step() so AABB collisions,
                            // locked Rune Doors, and RegionEntered events match 3D identically.
                            let ndc = hover_ndc.get_value();
                            let picked = renderer_sv.with_value(|r_opt| {
                                r_opt.as_ref().and_then(|r| r.pick_target(sim, ndc))
                            });
                            let held = sim.input.attack_held;
                            let saved_yaw = sim.player.yaw;
                            sim.player.yaw = 0.0;
                            sim.input.attack_held = false;
                            sim_events = sim.step(dt_secs);
                            sim.player.yaw = saved_yaw;
                            sim.input.attack_held = held;
                            let break_events = sim.step_2d_break(picked, held, dt_secs);
                            sim_events.extend(break_events);
                        } else {
                            sim_events = sim.step(dt_secs);
                        }

                        let is_swinging =
                            !sim.paused && (sim.input.attack_held || sim.break_state.stage > 0);
                        let is_moving = !sim.paused
                            && (sim.input.forward
                                || sim.input.backward
                                || sim.input.left
                                || sim.input.right);
                        let is_crouching = !sim.paused && sim.player.crouching;
                        if session.hand_swinging.get_untracked() != is_swinging {
                            session.hand_swinging.set(is_swinging);
                        }
                        if session.hand_moving.get_untracked() != is_moving {
                            session.hand_moving.set(is_moving);
                        }
                        if session.is_crouching.get_untracked() != is_crouching {
                            session.is_crouching.set(is_crouching);
                        }

                        if let Some(tgt) = &sim.target {
                            let label = if tgt.voxel == VoxelId::QuizChest {
                                "Quiz Chest — Click, Right-Click, or press F to open!".to_string()
                            } else if tgt.voxel == VoxelId::CraftingTable {
                                "Crafting Table — Right-Click or press F to craft (3×3)!"
                                    .to_string()
                            } else if !emc_engine::sim::can_mine_with_held_pickaxe(
                                tgt.voxel,
                                sim.held_pickaxe,
                            ) {
                                match tgt.voxel.required_pickaxe_tier() {
                                    Some(ToolTier::Wooden) => format!(
                                        "{} — Requires a Pickaxe! Craft a Wooden Pickaxe on a Crafting Table.",
                                        tgt.voxel.display_name()
                                    ),
                                    Some(ToolTier::Iron) => format!(
                                        "{} — Requires an Iron Pickaxe!",
                                        tgt.voxel.display_name()
                                    ),
                                    Some(req) => format!(
                                        "{} — Requires a {:?} Pickaxe!",
                                        tgt.voxel.display_name(),
                                        req
                                    ),
                                    None => tgt.voxel.display_name().to_string(),
                                }
                            } else if let Some(kid) =
                                tgt.binding.as_ref().and_then(|b| b.ku_id.as_ref())
                            {
                                session
                                    .kus
                                    .get_untracked()
                                    .get(kid)
                                    .map(|k| format!("{} — {}", tgt.voxel.display_name(), k.title))
                                    .unwrap_or_else(|| tgt.voxel.display_name().to_string())
                            } else {
                                tgt.voxel.display_name().to_string()
                            };
                            target_label = Some(label);
                        }

                        renderer_sv.update_value(|r_opt| {
                            if let Some(rend) = r_opt.as_mut() {
                                rend.render_frame(sim, dt_secs);
                            }
                        });

                        let next_acc = minimap_acc.get_value() + dt_secs;
                        if next_acc >= 0.1 {
                            minimap_acc.set_value(0.0);
                            if let Some(mm_canvas) = minimap_ref.get_untracked() {
                                render_hud_minimap(
                                    &mm_canvas,
                                    sim,
                                    theme_store.theme.get_untracked(),
                                );
                            }
                        } else {
                            minimap_acc.set_value(next_acc);
                        }
                    }
                });

                if session.target_callout.get_untracked() != target_label {
                    session.target_callout.set(target_label);
                }

                for ev in sim_events {
                    match ev {
                        SimEvent::BlockBroken(tgt) => {
                            handle_block_broken(tgt, session, auth, sim_sv, renderer_sv);
                        }
                        SimEvent::ItemPickedUp {
                            item_id,
                            voxel,
                            count,
                        } => {
                            let mut leftover = count;
                            session.inventory.update(|inv| {
                                leftover = inv.add_item(&item_id, count);
                            });
                            let added = count.saturating_sub(leftover);
                            if added > 0 {
                                session.sync_hotbar_from_inventory();
                                session.play_cue(&SoundCue::ItemPickup);
                                session.push_caption(format!(
                                    "+{added} {}",
                                    item_display_name(&item_id)
                                ));
                            }
                            if leftover > 0 {
                                sim_sv.update_value(|sim_opt| {
                                    if let Some(sim) = sim_opt.as_mut() {
                                        let fwd = sim.player.forward_dir();
                                        let drop_pos = sim.player.position
                                            + glam::Vec3::new(fwd.x * 1.4, 0.8, fwd.z * 1.4);
                                        sim.spawn_dropped_item_at(
                                            item_id,
                                            voxel,
                                            leftover,
                                            drop_pos,
                                            glam::Vec3::new(fwd.x * 1.5, 2.0, fwd.z * 1.5),
                                            1.0,
                                        );
                                    }
                                });
                                session.push_caption("Inventory full!".to_string());
                            }
                        }
                        SimEvent::CrackStageAdvanced { stage, .. } => {
                            if stage % 3 == 1 {
                                session.play_cue(&SoundCue::BlockBreak(BlockMaterial::Stone));
                            }
                        }
                        SimEvent::CozyRespawned { .. } => {
                            session.play_cue(&SoundCue::CozyRespawn);
                            session.push_caption(
                                "Safely returned to nearest Beacon of Recall".to_string(),
                            );
                        }
                        SimEvent::RegionEntered(rid) => {
                            if let Some(reg) = session
                                .manifest
                                .get_untracked()
                                .and_then(|m| m.regions.into_iter().find(|r| r.id == rid))
                            {
                                set_global_biome_ambience(theme_store.theme.get_untracked());
                                session.push_caption(format!("Entered {}", reg.name));
                            }
                            let mut gev = session.make_event(GameplayEventType::RegionEntered);
                            gev.region_id = Some(rid);
                            session.queue_event(gev, 0);
                        }
                        SimEvent::ToolRequired { voxel, required } => {
                            let hint = match required {
                                ToolTier::Wooden => format!(
                                    "Can't mine {} with bare hands — hold a Wooden Pickaxe!",
                                    voxel.display_name()
                                ),
                                ToolTier::Iron => {
                                    format!("{} requires an Iron Pickaxe!", voxel.display_name())
                                }
                                other => format!(
                                    "{} requires a {:?} Pickaxe!",
                                    voxel.display_name(),
                                    other
                                ),
                            };
                            session.play_cue(&SoundCue::QuizWrong);
                            session.push_caption(hint.clone());
                            session.xp_flash_text.set(Some(hint));
                        }
                    }
                }

                if let Some(win) = web_sys::window() {
                    raf_cb.with_value(|cb_opt| {
                        if let Some(cb_ref) = cb_opt.as_ref() {
                            if let Ok(next_id) =
                                win.request_animation_frame(cb_ref.as_ref().unchecked_ref())
                            {
                                raf_id.set_value(Some(next_id));
                            }
                        }
                    });
                }
            }) as Box<dyn FnMut(f64)>);

            if let Some(win) = web_sys::window() {
                if let Ok(first_id) = win.request_animation_frame(closure.as_ref().unchecked_ref())
                {
                    raf_id.set_value(Some(first_id));
                }
            }
            raf_cb.set_value(Some(closure));
        }

        // Attach RAII DOM listeners
        if let Some(win) = web_sys::window() {
            listeners.update_value(|list| {
                // keydown
                list.push(gloo_events::EventListener::new(&win, "keydown", move |e| {
                    let Ok(ke) = e.clone().dyn_into::<web_sys::KeyboardEvent>() else {
                        return;
                    };
                    if let Some(target) = ke
                        .target()
                        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let tag = target.tag_name();
                        if tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT" {
                            return;
                        }
                    }

                    let code = ke.code();
                    held_keys.update_value(|h| {
                        h.insert(code.clone());
                    });
                    if ignored_keys.with_value(|ig| ig.contains(&code)) {
                        return;
                    }

                    if code == "Escape" {
                        ke.prevent_default();
                        if ke.repeat() {
                            return;
                        }
                        if session.sign_error.get_untracked().is_some() {
                            session.sign_error.set(None);
                        } else if session.active_popup.get_untracked().is_some() {
                            if session.can_close_active_popup() {
                                session.close_popup();
                            } else {
                                session.play_cue(&SoundCue::QuizWrong);
                                session.active_popup_tab.set(PopupTab::Quiz);
                            }
                        } else if session.crafting_table_open.get_untracked() {
                            session.crafting_table_open.set(false);
                        } else if session.inventory_open.get_untracked() {
                            session.inventory_open.set(false);
                        } else if session.codex_open.get_untracked() {
                            session.codex_open.set(false);
                        } else if session.adv_tree_open.get_untracked() {
                            session.adv_tree_open.set(false);
                        } else if session.map_open.get_untracked() {
                            session.map_open.set(false);
                        } else if session.guardian_open.get_untracked() {
                            session.guardian_open.set(false);
                        } else if session.coverage_board_open.get_untracked() {
                            session.coverage_board_open.set(false);
                        } else {
                            let next = !session.pause_open.get_untracked();
                            session.pause_open.set(next);
                        }
                        return;
                    }

                    let km = session.settings.get_untracked().keymap;
                    let action = km.action_for_code(&code);

                    // Toggle Inventory or Crafting Table closed with E (or remapped key)
                    if action == Some(KeyAction::Inventory)
                        && (session.inventory_open.get_untracked()
                            || session.crafting_table_open.get_untracked())
                    {
                        ke.prevent_default();
                        if !ke.repeat() {
                            session.inventory_open.set(false);
                            session.crafting_table_open.set(false);
                        }
                        return;
                    }
                    // Toggle Codex closed with its bound key (default C)
                    if action == Some(KeyAction::Codex) && session.codex_open.get_untracked() {
                        ke.prevent_default();
                        if !ke.repeat() {
                            session.codex_open.set(false);
                        }
                        return;
                    }

                    if action == Some(KeyAction::Mute) && !session.any_modal_open() {
                        ke.prevent_default();
                        if !ke.repeat() {
                            session.toggle_mute();
                        }
                        return;
                    }

                    if session.any_modal_open() {
                        return;
                    }

                    if let Some(digit) = code
                        .strip_prefix("Digit")
                        .and_then(|d| d.parse::<usize>().ok())
                    {
                        if (1..=9).contains(&digit) {
                            session.active_hotbar_slot.set(digit - 1);
                            return;
                        }
                    }

                    match action {
                        Some(KeyAction::Inventory) => {
                            ke.prevent_default();
                            if !ke.repeat() {
                                session.inventory_open.set(true);
                            }
                            return;
                        }
                        Some(KeyAction::Codex) => {
                            ke.prevent_default();
                            if !ke.repeat() {
                                session.codex_open.set(true);
                            }
                            return;
                        }
                        Some(KeyAction::WorldMap) => {
                            ke.prevent_default();
                            if !ke.repeat() {
                                session.map_open.set(true);
                            }
                            return;
                        }
                        Some(KeyAction::Advancements) => {
                            ke.prevent_default();
                            if !ke.repeat() {
                                session.adv_tree_open.set(true);
                            }
                            return;
                        }
                        Some(KeyAction::QuickQuiz) => {
                            ke.prevent_default();
                            let target_ku = sim_sv.with_value(|s_opt| {
                                s_opt
                                    .as_ref()
                                    .and_then(|s| s.target.as_ref())
                                    .and_then(|t| t.binding.as_ref())
                                    .and_then(|b| b.ku_id.clone())
                            });
                            if let Some(kid) = target_ku {
                                session.open_ku_popup(
                                    kid,
                                    TextureLayer::KnowledgeOre,
                                    Some(PopupTab::Quiz),
                                    None,
                                );
                            }
                            return;
                        }
                        Some(KeyAction::Interact) => {
                            ke.prevent_default();
                            handle_interact_or_place(session, auth, sim_sv, renderer_sv);
                            return;
                        }
                        _ => {}
                    }

                    sim_sv.update_value(|sim_opt| {
                        if let Some(sim) = sim_opt.as_mut() {
                            match action {
                                Some(KeyAction::MoveForward) => sim.input.forward = true,
                                Some(KeyAction::MoveBack) => sim.input.backward = true,
                                Some(KeyAction::MoveLeft) => sim.input.left = true,
                                Some(KeyAction::MoveRight) => sim.input.right = true,
                                Some(KeyAction::Jump) => sim.input.jump = true,
                                Some(KeyAction::Sneak) => sim.input.sneak = true,
                                Some(KeyAction::Sprint) => sim.input.sprint = true,
                                None if code == "ShiftRight" => sim.input.sneak = true,
                                _ => {}
                            }
                            match code.as_str() {
                                "ArrowLeft" => sim.input.key_look_delta.x = -1.0,
                                "ArrowRight" => sim.input.key_look_delta.x = 1.0,
                                "ArrowUp" => sim.input.key_look_delta.y = 1.0,
                                "ArrowDown" => sim.input.key_look_delta.y = -1.0,
                                _ => {}
                            }
                        }
                    });
                }));

                // keyup
                list.push(gloo_events::EventListener::new(&win, "keyup", move |e| {
                    let Ok(ke) = e.clone().dyn_into::<web_sys::KeyboardEvent>() else {
                        return;
                    };
                    let code = ke.code();
                    held_keys.update_value(|h| {
                        h.remove(&code);
                    });
                    ignored_keys.update_value(|ig| {
                        ig.remove(&code);
                    });
                    let km = session.settings.get_untracked().keymap;
                    let action = km.action_for_code(&code);
                    sim_sv.update_value(|sim_opt| {
                        if let Some(sim) = sim_opt.as_mut() {
                            match action {
                                Some(KeyAction::MoveForward) => sim.input.forward = false,
                                Some(KeyAction::MoveBack) => sim.input.backward = false,
                                Some(KeyAction::MoveLeft) => sim.input.left = false,
                                Some(KeyAction::MoveRight) => sim.input.right = false,
                                Some(KeyAction::Jump) => sim.input.jump = false,
                                Some(KeyAction::Sneak) => sim.input.sneak = false,
                                Some(KeyAction::Sprint) => sim.input.sprint = false,
                                None if code == "ShiftRight" => sim.input.sneak = false,
                                _ => {}
                            }
                            match code.as_str() {
                                "ArrowLeft" | "ArrowRight" => sim.input.key_look_delta.x = 0.0,
                                "ArrowUp" | "ArrowDown" => sim.input.key_look_delta.y = 0.0,
                                _ => {}
                            }
                        }
                    });
                }));

                // blur -> clear latched keys if window loses focus
                list.push(gloo_events::EventListener::new(&win, "blur", move |_| {
                    held_keys.update_value(|h| h.clear());
                    ignored_keys.update_value(|ig| ig.clear());
                    sim_sv.update_value(|sim_opt| {
                        if let Some(sim) = sim_opt.as_mut() {
                            sim.input.clear_all();
                        }
                    });
                }));

                // mousemove
                list.push(gloo_events::EventListener::new(
                    &win,
                    "mousemove",
                    move |e| {
                        let Ok(me) = e.clone().dyn_into::<web_sys::MouseEvent>() else {
                            return;
                        };
                        if session.any_modal_open() {
                            return;
                        }
                        if pointer_locked.get_untracked() {
                            sim_sv.update_value(|sim_opt| {
                                if let Some(sim) = sim_opt.as_mut() {
                                    sim.input.look_delta.x += me.movement_x() as f32;
                                    sim.input.look_delta.y += me.movement_y() as f32;
                                }
                            });
                        } else if let Some(canvas) = canvas_ref.get_untracked() {
                            let rect = canvas.get_bounding_client_rect();
                            if rect.width() > 0.0 && rect.height() > 0.0 {
                                let u =
                                    ((me.client_x() as f64 - rect.left()) / rect.width()) as f32;
                                let v =
                                    ((me.client_y() as f64 - rect.top()) / rect.height()) as f32;
                                if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                                    hover_ndc.set_value(Some([u, v]));
                                }
                            }
                        }
                    },
                ));

                // mouseup
                list.push(gloo_events::EventListener::new(
                    &win,
                    "mouseup",
                    move |_| {
                        sim_sv.update_value(|sim_opt| {
                            if let Some(sim) = sim_opt.as_mut() {
                                sim.input.attack_held = false;
                            }
                        });
                    },
                ));

                // resize + mobile orientationchange
                let handle_viewport_resize = move || {
                    if let Some(canvas) = canvas_ref.get_untracked() {
                        let cap = if likely_mobile {
                            session
                                .settings
                                .get_untracked()
                                .graphics_preset
                                .dpr_cap()
                                .min(1.5)
                        } else {
                            session.settings.get_untracked().graphics_preset.dpr_cap()
                        };
                        let dpr = web_sys::window()
                            .map(|w| w.device_pixel_ratio() as f32)
                            .unwrap_or(1.0)
                            .min(cap);
                        let w = canvas.client_width().max(320) as u32;
                        let h = canvas.client_height().max(240) as u32;
                        renderer_sv.update_value(|r_opt| {
                            if let Some(rend) = r_opt.as_mut() {
                                rend.resize(w, h, dpr);
                            }
                        });
                    }
                };
                list.push(gloo_events::EventListener::new(&win, "resize", move |_| {
                    handle_viewport_resize();
                }));
                list.push(gloo_events::EventListener::new(
                    &win,
                    "orientationchange",
                    move |_| {
                        handle_viewport_resize();
                    },
                ));

                // pointerlockchange + visibilitychange
                if let Some(doc) = win.document() {
                    list.push(gloo_events::EventListener::new(
                        &doc,
                        "pointerlockchange",
                        move |_| {
                            let locked = web_sys::window()
                                .and_then(|w| w.document())
                                .and_then(|d| d.pointer_lock_element())
                                .is_some();
                            pointer_locked.set(locked);
                        },
                    ));

                    list.push(gloo_events::EventListener::new(
                        &doc,
                        "visibilitychange",
                        move |_| {
                            let hidden = web_sys::window()
                                .and_then(|w| w.document())
                                .map(|d| d.hidden())
                                .unwrap_or(false);
                            if hidden {
                                let pos_yp = snapshot_pos_yp(sim_sv);
                                spawn_local(async move {
                                    auth.load_runtime_config().await;
                                    let api = auth.api_client();
                                    session
                                        .flush_sync(&api, pos_yp.map(|x| x.0), pos_yp.map(|x| x.1))
                                        .await;
                                });
                            }
                        },
                    ));
                }

                // online / offline
                list.push(gloo_events::EventListener::new(&win, "online", move |_| {
                    let pos_yp = snapshot_pos_yp(sim_sv);
                    spawn_local(async move {
                        auth.load_runtime_config().await;
                        let api = auth.api_client();
                        session
                            .flush_sync(&api, pos_yp.map(|x| x.0), pos_yp.map(|x| x.1))
                            .await;
                    });
                }));
                list.push(gloo_events::EventListener::new(
                    &win,
                    "offline",
                    move |_| {
                        let queued = session.outbox.get_untracked().len();
                        session.sync_status.set(SyncStatus::Offline { queued });
                    },
                ));
            });
        }

        // 10-second autosave interval (`FR-1002`) — dropped cleanly in `on_cleanup`!
        autosave_timer.set_value(Some(gloo_timers::callback::Interval::new(
            10_000,
            move || {
                let pos_yp = snapshot_pos_yp(sim_sv);
                spawn_local(async move {
                    auth.load_runtime_config().await;
                    let api = auth.api_client();
                    session
                        .flush_sync(&api, pos_yp.map(|x| x.0), pos_yp.map(|x| x.1))
                        .await;
                });
            },
        )));

        // Strict zero-leak cleanup (`DoD-19`)
        on_cleanup(move || {
            raf_id.update_value(|id_opt| {
                if let Some(id) = id_opt.take() {
                    if let Some(win) = web_sys::window() {
                        let _ = win.cancel_animation_frame(id);
                    }
                }
            });
            raf_cb.update_value(|opt| {
                opt.take();
            });
            listeners.update_value(|list| list.clear());
            autosave_timer.update_value(|opt| {
                opt.take();
            });
            renderer_sv.update_value(|r_opt| {
                if let Some(mut rend) = r_opt.take() {
                    rend.dispose();
                }
            });
            set_global_popup_ducked(false);
        });
    }

    // Derive interactive nearby station & ore entries from manifest + kus (for Keyboard-Only & 2D mode)
    let action_entries = Memo::new(move |_| {
        let Some(manifest) = session.manifest.get() else {
            return Vec::<ActionEntry>::new();
        };
        let kus = session.kus.get();
        let prog = session.progress.get();
        let default_reg = manifest
            .regions
            .first()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| "r1".to_string());
        let mut out = Vec::new();
        let mut ore_count = 0usize;

        for p in &manifest.placements {
            match p {
                Placement::KuCluster {
                    ku_id,
                    block,
                    cluster,
                } => {
                    if ore_count >= 12 {
                        continue;
                    }
                    let Some(first) = cluster.first().copied() else {
                        continue;
                    };
                    let ku_opt = kus.get(ku_id);
                    let title = ku_opt
                        .map(|k| k.title.clone())
                        .unwrap_or_else(|| ku_id.clone());
                    let region_id = ku_opt
                        .and_then(|k| k.region_id.clone())
                        .unwrap_or_else(|| default_reg.clone());
                    let known = prog
                        .as_ref()
                        .map(|pr| pr.ku_states.contains_key(ku_id))
                        .unwrap_or(false);
                    let is_crystal = *block == CurriculumBlockType::InsightCrystal;
                    let badge = if known { "Re-break" } else { "Mine" };
                    let vox = match block {
                        CurriculumBlockType::InsightCrystal => VoxelId::InsightCrystal,
                        CurriculumBlockType::StoryCampfire => VoxelId::StoryCampfire,
                        CurriculumBlockType::FormulaPlinth => VoxelId::FormulaPlinth,
                        CurriculumBlockType::KnowledgeOre => VoxelId::KnowledgeOre,
                    };
                    out.push(ActionEntry {
                        label: format!("{badge}: {title}"),
                        kind: if is_crystal {
                            ActionKind::BreakCrystal
                        } else {
                            ActionKind::BreakOre
                        },
                        voxel: vox,
                        pos: first,
                        region_id,
                        ku_id: Some(ku_id.clone()),
                    });
                    ore_count += 1;
                }
                Placement::Structure {
                    structure_type,
                    region,
                    at,
                } => {
                    let rid = region.clone().unwrap_or_else(|| default_reg.clone());
                    let pos = [at[0], manifest.spawn.y, at[1]];
                    match structure_type {
                        StructurePlacementType::QuizChest => out.push(ActionEntry {
                            label: format!("Quiz Chest ({rid})"),
                            kind: ActionKind::QuizChest,
                            voxel: VoxelId::QuizChest,
                            pos,
                            region_id: rid,
                            ku_id: None,
                        }),
                        StructurePlacementType::LoreBookshelf => out.push(ActionEntry {
                            label: "Lore Bookshelf (Codex)".to_string(),
                            kind: ActionKind::LoreBookshelf,
                            voxel: VoxelId::LoreBookshelf,
                            pos,
                            region_id: rid,
                            ku_id: None,
                        }),
                        StructurePlacementType::GuardianShrine => out.push(ActionEntry {
                            label: "Knowledge Guardian Shrine".to_string(),
                            kind: ActionKind::GuardianShrine,
                            voxel: VoxelId::GuardianShrine,
                            pos,
                            region_id: rid,
                            ku_id: None,
                        }),
                        StructurePlacementType::ChapterStone => out.push(ActionEntry {
                            label: format!("Mine Chapter Stone ({rid})"),
                            kind: ActionKind::BreakChapterBlock,
                            voxel: VoxelId::ChapterStone,
                            pos,
                            region_id: rid,
                            ku_id: None,
                        }),
                    }
                }
            }
        }

        // Always expose Library Coverage Report Board + Story Campfire + Chapter Stone shortcuts
        out.push(ActionEntry {
            label: "Story Campfire (Analogy)".to_string(),
            kind: ActionKind::StoryCampfire,
            voxel: VoxelId::StoryCampfire,
            pos: [manifest.spawn.x + 1, manifest.spawn.y, manifest.spawn.z],
            region_id: default_reg.clone(),
            ku_id: None,
        });
        out.push(ActionEntry {
            label: "Coverage Report Board".to_string(),
            kind: ActionKind::CoverageBoard,
            voxel: VoxelId::ChapterStone,
            pos: [manifest.spawn.x, manifest.spawn.y, manifest.spawn.z],
            region_id: default_reg,
            ku_id: None,
        });
        out
    });

    view! {
        <main
            class="emc-world-viewport"
            data-testid="world-viewport"
            style="position:relative;width:100vw;height:100vh;height:100dvh;overflow:hidden;background:var(--bg);"
        >
            <canvas
                node_ref=canvas_ref
                data-testid="world-canvas"
                aria-label="E-Minecraft playable world canvas"
                style="width:100%;height:100%;display:block;cursor:crosshair;touch-action:none;"
                on:contextmenu=move |ev: web_sys::MouseEvent| {
                    ev.prevent_default();
                }
                on:touchstart=move |ev: web_sys::TouchEvent| {
                    if session.any_modal_open()
                        || session.device_mode.get_untracked() != Some(ControlDeviceMode::Mobile)
                    {
                        return;
                    }
                    ev.prevent_default();
                    let changed = ev.changed_touches();
                    if let Some(t) = changed.get(0) {
                        touch_look.set_value(Some((
                            t.identifier(),
                            f64::from(t.client_x()),
                            f64::from(t.client_y()),
                        )));
                    }
                }
                on:touchmove=move |ev: web_sys::TouchEvent| {
                    if session.any_modal_open()
                        || session.device_mode.get_untracked() != Some(ControlDeviceMode::Mobile)
                    {
                        return;
                    }
                    ev.prevent_default();
                    let Some((active_id, last_x, last_y)) = touch_look.get_value() else {
                        return;
                    };
                    let touches = ev.touches();
                    for i in 0..touches.length() {
                        if let Some(t) = touches.get(i) {
                            if t.identifier() == active_id {
                                let nx = f64::from(t.client_x());
                                let ny = f64::from(t.client_y());
                                let dx = (nx - last_x) as f32;
                                let dy = (ny - last_y) as f32;
                                touch_look.set_value(Some((active_id, nx, ny)));
                                sim_sv.update_value(|sim_opt| {
                                    if let Some(sim) = sim_opt.as_mut() {
                                        sim.input.look_delta.x += dx * 2.4;
                                        sim.input.look_delta.y += dy * 2.4;
                                    }
                                });
                                break;
                            }
                        }
                    }
                }
                on:touchend=move |ev: web_sys::TouchEvent| {
                    if let Some((active_id, _, _)) = touch_look.get_value() {
                        let changed = ev.changed_touches();
                        for i in 0..changed.length() {
                            if let Some(t) = changed.get(i) {
                                if t.identifier() == active_id {
                                    touch_look.set_value(None);
                                    break;
                                }
                            }
                        }
                    }
                }
                on:touchcancel=move |_| {
                    touch_look.set_value(None);
                }
                on:mousedown=move |ev: web_sys::MouseEvent| {
                    if session.any_modal_open()
                        || session.device_mode.get_untracked() == Some(ControlDeviceMode::Mobile)
                    {
                        return;
                    }
                    // Right-click (button 2): works reliably BOTH inside and outside Pointer Lock!
                    if ev.button() == 2 {
                        ev.prevent_default();
                        handle_interact_or_place(session, auth, sim_sv, renderer_sv);
                        return;
                    }
                    if ev.button() == 0 {
                        // Clicking directly on an interactive chest/station opens it immediately!
                        let interactive_hit = sim_sv.with_value(|sim_opt| {
                            sim_opt.as_ref().and_then(|s| s.target.as_ref()).and_then(|t| {
                                matches!(
                                    t.voxel,
                                    VoxelId::QuizChest
                                        | VoxelId::LoreBookshelf
                                        | VoxelId::GuardianShrine
                                )
                                .then_some(t.clone())
                            })
                        });
                        if interactive_hit.is_some() {
                            handle_interact_or_place(session, auth, sim_sv, renderer_sv);
                            return;
                        }

                        #[cfg(target_arch = "wasm32")]
                        {
                            let is_2d = session
                                .backend_kind
                                .get_untracked()
                                .map(|b| b.is_2d())
                                .unwrap_or(false);
                            if !is_2d && !pointer_locked.get_untracked() {
                                if let Some(c) = canvas_ref.get_untracked() {
                                    c.request_pointer_lock();
                                }
                            }
                        }
                        sim_sv.update_value(|sim_opt| {
                            if let Some(sim) = sim_opt.as_mut() {
                                sim.input.attack_held = true;
                            }
                        });
                    }
                }
            />

            // Pre-Join Device Picker Modal: asks PC or Mobile before entering gameplay
            {move || {
                let show_picker = !loading.get()
                    && load_error.get().is_none()
                    && session.device_mode.get().is_none();
                show_picker.then(|| view! {
                    <div
                        class="mc-scrim"
                        role="dialog"
                        aria-modal="true"
                        aria-label="Choose your device controls"
                        data-testid="device-mode-modal"
                    >
                        <div class="mc-panel--dark mc-device-modal">
                            <div class="mc-px" style="color:var(--gold);font-size:20px;text-align:center;">
                                "CHOOSE YOUR CONTROLS"
                            </div>
                            <p style="margin:0;color:var(--text-muted);text-align:center;font-size:15px;">
                                "Are you playing on Mobile or PC? You can switch anytime from the top bar."
                            </p>
                            <div class="mc-device-grid">
                                <button
                                    type="button"
                                    class="mc-btn mc-device-card"
                                    data-testid="choose-device-pc"
                                    on:click=move |_| {
                                        session.device_mode.set(Some(ControlDeviceMode::Pc));
                                        show_quick_bar.set(true);
                                        play_global_sound(&SoundCue::UiClick);
                                    }
                                >
                                    <span style="font-size:32px;line-height:1;">"🖥️"</span>
                                    <span class="mc-px" style="font-size:16px;color:var(--text-primary);">
                                        "PC / DESKTOP"
                                    </span>
                                    <span style="font-size:13px;color:var(--text-muted);white-space:normal;text-align:center;">
                                        "WASD + Shift Crouch · E Inventory · Left-click Mine · Right-click Place"
                                    </span>
                                    {(!likely_mobile).then(|| view! {
                                        <span class="mc-chip mc-chip--xp" style="margin-top:4px;font-size:11px;">
                                            "DETECTED"
                                        </span>
                                    })}
                                </button>
                                <button
                                    type="button"
                                    class="mc-btn mc-btn--xp mc-device-card"
                                    data-testid="choose-device-mobile"
                                    on:click=move |_| {
                                        session.device_mode.set(Some(ControlDeviceMode::Mobile));
                                        show_quick_bar.set(false);
                                        play_global_sound(&SoundCue::UiClick);
                                    }
                                >
                                    <span style="font-size:32px;line-height:1;">"📱"</span>
                                    <span class="mc-px" style="font-size:16px;color:#fff;">
                                        "MOBILE / TOUCH"
                                    </span>
                                    <span style="font-size:13px;color:rgba(255,255,255,0.92);white-space:normal;text-align:center;">
                                        "On-Screen D-Pad + Jump · Drag to Look · Tap Mine & Use"
                                    </span>
                                    {likely_mobile.then(|| view! {
                                        <span class="mc-chip mc-chip--gold" style="margin-top:4px;font-size:11px;">
                                            "DETECTED"
                                        </span>
                                    })}
                                </button>
                            </div>
                        </div>
                    </div>
                })
            }}

            // Loading overlay
            {move || {
                loading.get().then(|| view! {
                    <div class="mc-scrim" data-testid="world-loading">
                        <div class="mc-panel--dark" style="padding:20px;text-align:center;">
                            <div class="mc-px" style="color:var(--gold);font-size:18px;">
                                "ENTERING STUDY WORLD..."
                            </div>
                        </div>
                    </div>
                })
            }}

            // Load error sign
            {move || {
                load_error.get().map(|err| view! {
                    <div class="mc-scrim" data-testid="world-load-error">
                        <div class="mc-panel--dark" style="padding:18px;max-width:480px;display:flex;flex-direction:column;gap:12px;">
                            <McSign title="World Unavailable">
                                <p>{err}</p>
                            </McSign>
                            <a class="mc-btn mc-btn--xp" href="/">"Return to Upload"</a>
                        </div>
                    </div>
                })
            }}

            // 2D Expedition Map friendly fallback banner
            {move || {
                fallback_notice.get().map(|note| view! {
                    <div
                        data-testid="fallback-2d-banner"
                        style="position:fixed;top:64px;left:50%;transform:translateX(-50%);z-index:25;max-width:min(560px,90vw);"
                    >
                        <McSign>
                            <div style="display:flex;align-items:center;gap:10px;">
                                <span>{note}</span>
                                <McButton
                                    on_click=Callback::new(move |_| fallback_notice.set(None))
                                >
                                    "Dismiss"
                                </McButton>
                            </div>
                        </McSign>
                    </div>
                })
            }}

            // HUD Overlay (PRD §10.3 + §10.5)
            <WorldHud
                minimap_ref=minimap_ref
                on_select_hotbar=Callback::new(move |idx: usize| {
                    session.active_hotbar_slot.set(idx);
                })
            />

            // Accessible Keyboard & 2D Expedition Map Interaction Bar (`NFR-09`, `DoD-18`)
            <aside
                aria-label="Nearby interactive blocks and stations"
                data-testid="nearby-actions-bar"
                class=move || {
                    if session.device_mode.get() == Some(ControlDeviceMode::Mobile) {
                        "mc-nearby-bar mc-nearby-bar--mobile"
                    } else {
                        "mc-nearby-bar"
                    }
                }
            >
                <div class="mc-panel--dark" style="padding:8px;">
                    <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:6px;">
                        <span class="mc-px" style="font-size:13px;color:var(--gold);">
                            "NEARBY BLOCKS"
                        </span>
                        <button
                            type="button"
                            class="mc-btn"
                            style="min-height:26px;padding:2px 8px;font-size:13px;"
                            on:click=move |_| show_quick_bar.update(|v| *v = !*v)
                        >
                            {move || if show_quick_bar.get() { "Hide" } else { "Show" }}
                        </button>
                    </div>
                    {move || {
                        show_quick_bar.get().then(|| {
                            let entries = action_entries.get();
                            view! {
                                <div style="display:flex;flex-direction:column;gap:8px;padding:3px;max-height:220px;overflow-y:auto;">
                                    {entries
                                        .into_iter()
                                        .map(|entry| {
                                            let label = entry.label.clone();
                                            let tid = match (&entry.kind, &entry.ku_id) {
                                                (ActionKind::BreakOre, Some(k)) => format!("action-ore-{k}"),
                                                (ActionKind::BreakCrystal, Some(k)) => format!("action-crystal-{k}"),
                                                (ActionKind::BreakChapterBlock, _) => "action-chapter-block".to_string(),
                                                (ActionKind::QuizChest, _) => format!("action-chest-{}", entry.region_id),
                                                (ActionKind::LoreBookshelf, _) => "action-bookshelf".to_string(),
                                                (ActionKind::StoryCampfire, _) => "action-campfire".to_string(),
                                                (ActionKind::GuardianShrine, _) => "action-guardian".to_string(),
                                                (ActionKind::CoverageBoard, _) => "action-coverage".to_string(),
                                                _ => "action-entry".to_string(),
                                            };
                                            let e_clone = entry.clone();
                                            let is_ar = crate::ui::primitives::contains_arabic(&label);
                                            let btn_cls = if is_ar { "mc-btn mc-rtl" } else { "mc-btn" };
                                            let btn_style = if is_ar {
                                                "flex-shrink:0;width:100%;min-height:32px;padding:5px 8px;font-size:13px;justify-content:flex-end;text-align:right;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;"
                                            } else {
                                                "flex-shrink:0;width:100%;min-height:32px;padding:5px 8px;font-size:12px;justify-content:flex-start;text-align:left;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;"
                                            };
                                            view! {
                                                <button
                                                    type="button"
                                                    class=btn_cls
                                                    dir=if is_ar { "rtl" } else { "ltr" }
                                                    lang=if is_ar { "ar" } else { "en" }
                                                    data-testid=tid
                                                    style=btn_style
                                                    on:click=move |_| execute_action_entry.run(e_clone.clone())
                                                >
                                                    {label}
                                                </button>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </div>
                            }
                        })
                    }}
                </div>
            </aside>

            // Mobile Touch Controls Overlay (active whenever Mobile mode is selected and no modal is open)
            {move || {
                let show_touch = session.device_mode.get() == Some(ControlDeviceMode::Mobile)
                    && !session.any_modal_open();
                show_touch.then(|| view! {
                    <div class="mc-touch-overlay" data-testid="mobile-touch-controls">
                        // Left-side Minecraft Pocket-style D-Pad
                        <div class="mc-touch-dpad" aria-label="Movement controls">
                            <span />
                            <button
                                type="button"
                                class="mc-btn mc-touch-btn"
                                aria-label="Move Forward"
                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                    ev.prevent_default();
                                    sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.forward = true; });
                                }
                                on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.forward = false; })
                                on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.forward = false; })
                                on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.forward = false; })
                            >"▲"</button>
                            <span />
                            <button
                                type="button"
                                class="mc-btn mc-touch-btn"
                                aria-label="Move Left"
                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                    ev.prevent_default();
                                    sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.left = true; });
                                }
                                on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.left = false; })
                                on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.left = false; })
                                on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.left = false; })
                            >"◀"</button>
                            <button
                                type="button"
                                class="mc-btn mc-touch-btn"
                                aria-label="Move Backward"
                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                    ev.prevent_default();
                                    sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.backward = true; });
                                }
                                on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.backward = false; })
                                on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.backward = false; })
                                on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.backward = false; })
                            >"▼"</button>
                            <button
                                type="button"
                                class="mc-btn mc-touch-btn"
                                aria-label="Move Right"
                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                    ev.prevent_default();
                                    sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.right = true; });
                                }
                                on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.right = false; })
                                on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.right = false; })
                                on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.right = false; })
                            >"▶"</button>
                        </div>

                        // Right-side Action Cluster: Mine, Jump, Use/Place
                        <div class="mc-touch-actions" aria-label="Action controls">
                            <button
                                type="button"
                                class="mc-btn mc-btn--xp mc-touch-action-btn"
                                data-testid="touch-mine-btn"
                                aria-label="Hold to mine block"
                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                    ev.prevent_default();
                                    sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.attack_held = true; });
                                }
                                on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.attack_held = false; })
                                on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.attack_held = false; })
                                on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.attack_held = false; })
                            >"⛏️ MINE"</button>
                            <div style="display:flex;gap:8px;">
                                <button
                                    type="button"
                                    class="mc-btn mc-touch-action-sub"
                                    data-testid="touch-jump-btn"
                                    aria-label="Jump"
                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                        ev.prevent_default();
                                        sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.jump = true; });
                                    }
                                    on:pointerup=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.jump = false; })
                                    on:pointercancel=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.jump = false; })
                                    on:pointerleave=move |_| sim_sv.update_value(|o| if let Some(s) = o.as_mut() { s.input.jump = false; })
                                >"⬆ JUMP"</button>
                                <button
                                    type="button"
                                    class="mc-btn mc-touch-action-sub"
                                    data-testid="touch-use-btn"
                                    aria-label="Use or Place Block"
                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                        ev.prevent_default();
                                        handle_interact_or_place(session, auth, sim_sv, renderer_sv);
                                    }
                                >"✋ USE"</button>
                                <button
                                    type="button"
                                    class=move || if session.is_crouching.get() {
                                        "mc-btn mc-btn--amethyst mc-touch-action-sub"
                                    } else {
                                        "mc-btn mc-touch-action-sub"
                                    }
                                    data-testid="touch-crouch-btn"
                                    aria-label="Toggle Crouch"
                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                        ev.prevent_default();
                                        sim_sv.update_value(|o| {
                                            if let Some(s) = o.as_mut() {
                                                s.input.sneak = !s.input.sneak;
                                            }
                                        });
                                    }
                                >"⬇ CROUCH"</button>
                            </div>
                        </div>
                    </div>
                })
            }}

            // All World Modals
            <KnowledgePopupModal
                on_closed=Callback::new(move |_| {
                    let pos_yp = snapshot_pos_yp(sim_sv);
                    spawn_local(async move {
                        auth.load_runtime_config().await;
            let api = auth.api_client();
                        session
                            .flush_sync(&api, pos_yp.map(|x| x.0), pos_yp.map(|x| x.1))
                            .await;
                    });
                })
                on_open_atlas=Callback::new(move |_| {
                    session.close_popup();
                    session.map_open.set(true);
                })
            />
            <AdvancementTreeModal />
            <InventoryModal
                on_drop_item=Callback::new(move |(item_id, count): (String, u32)| {
                    let drop_voxel = lookup_item(&item_id)
                        .map(|d| d.drop_voxel)
                        .unwrap_or(VoxelId::StoneBlock);
                    sim_sv.update_value(|sim_opt| {
                        if let Some(sim) = sim_opt.as_mut() {
                            let fwd = sim.player.forward_dir();
                            let flat_fwd = glam::Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                            let drop_pos = sim.player.position
                                + glam::Vec3::new(flat_fwd.x * 1.4, 1.0, flat_fwd.z * 1.4);
                            let vel = glam::Vec3::new(flat_fwd.x * 2.4, 2.2, flat_fwd.z * 2.4);
                            sim.spawn_dropped_item_at(item_id, drop_voxel, count, drop_pos, vel, 1.4);
                        }
                    });
                })
            />
            <CodexModal />
            <WorldMapModal />
            <CoverageBoardModal />
            <GuardianModal
                on_victory_fireworks=Callback::new(move |_| {
                    sim_sv.update_value(|o| {
                        if let Some(sim) = o.as_mut() {
                            sim.world.guardian_gold_border = true;
                            let pos = sim.player.position;
                            sim.spawn_fireworks(pos);
                        }
                    });
                })
            />
            <PauseSettingsModal
                on_resume=Callback::new(move |_| {
                    sim_sv.update_value(|o| {
                        if let Some(sim) = o.as_mut() {
                            sim.set_paused(false);
                        }
                    });
                })
                on_theme_reloaded=Callback::new(move |new_theme: emc_core::WorldTheme| {
                    let wid = session.world_id.get_untracked();
                    let Some(mut m) = session.manifest.get_untracked() else {
                        return;
                    };
                    m.theme = new_theme.as_str().to_string();
                    session.manifest.set(Some(m.clone()));
                    let prog_snap = session.progress.get_untracked();
                    let region_ids: Vec<String> = m.regions.iter().map(|r| r.id.clone()).collect();
                    spawn_local(async move {
                        auth.load_runtime_config().await;
            let api = auth.api_client();
                        // Clear existing chunks & stream fresh themed terrain (e.g. Floating Islands!)
                        sim_sv.update_value(|sim_opt| {
                            if let Some(sim) = sim_opt.as_mut() {
                                sim.world.chunks.clear();
                            }
                        });
                        for rid in &region_ids {
                            if let Ok(reg) = api.get_region(&wid, rid).await {
                                sim_sv.update_value(|sim_opt| {
                                    if let Some(sim) = sim_opt.as_mut() {
                                        sim.world.load_region(&reg, &m, prog_snap.as_ref());
                                    }
                                });
                            }
                        }
                        sim_sv.update_value(|sim_opt| {
                            if let Some(sim) = sim_opt.as_mut() {
                                sim.world.fill_unloaded_terrain_baseline(&m);
                                // Keep player safely on top of the terrain/island
                                let sx = sim.player.position.x.floor() as i32;
                                let sz = sim.player.position.z.floor() as i32;
                                let sy = sim.world.surface_y_at(sx, sz);
                                if sy > 2 {
                                    sim.player.position.y = (sy as f32) + 1.1;
                                } else {
                                    sim.player.position = glam::Vec3::from_array(sim.spawn_point);
                                }
                                sim.player.velocity = glam::Vec3::ZERO;
                                renderer_sv.update_value(|r_opt| {
                                    if let Some(rend) = r_opt.as_mut() {
                                        for chunk in sim.world.chunks.values() {
                                            rend.sync_chunk(sim, chunk);
                                        }
                                    }
                                });
                            }
                        });
                    });
                })
                on_settings_changed=Callback::new(move |_| {
                    let s = session.settings.get_untracked();
                    renderer_sv.update_value(|o| {
                        if let Some(rend) = o.as_mut() {
                            rend.apply_theme_and_a11y(
                                theme_store.theme.get_untracked(),
                                theme_store.colorblind_patterns.get_untracked(),
                                theme_store.reduced_motion.get_untracked(),
                                s.graphics_preset.default_glow(),
                                4,
                            );
                        }
                    });
                })
            />

            // Friendly Minecraft Sign Error Dialog (Insight Crystal Iron Gate, Rune Door, etc.)
            {move || {
                session.sign_error.get().map(|env| view! {
                    <div
                        class="mc-scrim"
                        role="alertdialog"
                        aria-modal="true"
                        data-testid="sign-error-dialog"
                    >
                        <div class="mc-panel--dark mc-modal-pop" style="max-width:460px;padding:18px;display:flex;flex-direction:column;gap:12px;">
                            <McSign title=env.error.sign_title.clone()>
                                <p>{env.error.sign_body.clone()}</p>
                                {env.error.suggested_action.clone().map(|h| view! {
                                    <p style="margin-top:6px;font-weight:700;">{format!("Hint: {h}")}</p>
                                })}
                            </McSign>
                            <div style="display:flex;justify-content:flex-end;">
                                <McButton
                                    variant=McButtonVariant::Xp
                                    on_click=Callback::new(move |_| session.sign_error.set(None))
                                >
                                    "Understood"
                                </McButton>
                            </div>
                        </div>
                    </div>
                })
            }}
            // Full-Screen World Exit Screen once the entire PDF & every quiz is completed!
            {move || {
                if !session.pdf_completed.get() {
                    return None;
                }
                let nav_upload = use_navigate();
                let nav_worlds = use_navigate();
                let total_kus = session
                    .manifest
                    .get()
                    .map(|m| {
                        let mut ids = std::collections::HashSet::new();
                        for p in &m.placements {
                            if let Placement::KuCluster { ku_id, .. } = p {
                                ids.insert(ku_id.clone());
                            }
                        }
                        ids.len()
                    })
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| session.kus.get().len());
                let prog = session.progress.get();
                let learned = prog.as_ref().map(|p| p.kus_learned_count).unwrap_or(total_kus);
                let xp = prog.as_ref().map(|p| p.total_xp).unwrap_or(0);
                let level = prog.as_ref().map(|p| p.level).unwrap_or(1);

                Some(view! {
                    <div
                        data-testid="pdf-completed-screen"
                        style="position:fixed;inset:0;z-index:200;background:var(--bg);display:flex;align-items:center;justify-content:center;padding:24px;"
                    >
                        <div
                            class="mc-panel--dark mc-modal-pop"
                            style="max-width:560px;width:100%;padding:28px;display:flex;flex-direction:column;gap:18px;text-align:center;"
                        >
                            <div class="mc-trophy-bounce" style="font-size:48px;line-height:1;">"🏆"</div>
                            <h1 class="mc-fade-up mc-stagger-1" style="margin:0;font-family:var(--font-px);font-size:26px;color:var(--xp-green);letter-spacing:0.5px;">
                                "You're all set up!"
                            </h1>
                            <p class="mc-fade-up mc-stagger-2" style="margin:0;font-size:15px;color:var(--text-on-dark);line-height:1.6;">
                                "You finished your entire PDF and passed every quiz in the world."
                            </p>
                            <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:10px;">
                                <div class="mc-panel--silver mc-fade-up mc-stagger-1 mc-card-hover" style="padding:12px;">
                                    <div style="font-family:var(--font-px);font-size:10px;color:var(--text-secondary-on-silver);">"QUIZZES"</div>
                                    <div style="font-family:var(--font-px);font-size:16px;margin-top:6px;color:var(--text-on-silver);">
                                        {format!("{learned}/{total_kus}")}
                                    </div>
                                </div>
                                <div class="mc-panel--silver mc-fade-up mc-stagger-2 mc-card-hover" style="padding:12px;">
                                    <div style="font-family:var(--font-px);font-size:10px;color:var(--text-secondary-on-silver);">"TOTAL XP"</div>
                                    <div style="font-family:var(--font-px);font-size:16px;margin-top:6px;color:var(--text-on-silver);">
                                        {format!("{xp} XP")}
                                    </div>
                                </div>
                                <div class="mc-panel--silver mc-fade-up mc-stagger-3 mc-card-hover" style="padding:12px;">
                                    <div style="font-family:var(--font-px);font-size:10px;color:var(--text-secondary-on-silver);">"LEVEL"</div>
                                    <div style="font-family:var(--font-px);font-size:16px;margin-top:6px;color:var(--text-on-silver);">
                                        {format!("LV {level}")}
                                    </div>
                                </div>
                            </div>
                            <div class="mc-fade-up mc-stagger-4" style="display:flex;flex-wrap:wrap;gap:10px;justify-content:center;margin-top:6px;">
                                <McButton
                                    variant=McButtonVariant::Xp
                                    on_click=Callback::new(move |_| {
                                        nav_upload("/", Default::default());
                                    })
                                >
                                    "Upload Another PDF"
                                </McButton>
                                <McButton
                                    variant=McButtonVariant::Amethyst
                                    on_click=Callback::new(move |_| {
                                        nav_worlds("/library", Default::default());
                                    })
                                >
                                    "My Worlds"
                                </McButton>
                            </div>
                        </div>
                    </div>
                })
            }}
        </main>
    }
}

fn apply_progress_to_sim(sim: &mut WorldSimulation, prog: &PlayerProgressDto) {
    sim.player.position = glam::Vec3::from_array(prog.position);
    sim.player.yaw = prog.yaw_pitch[0];
    sim.player.target_yaw = prog.yaw_pitch[0];
    sim.player.pitch = prog.yaw_pitch[1];
    sim.player.target_pitch = prog.yaw_pitch[1];
    sim.tool_tier = prog.tool_tier;
    sim.held_pickaxe = None;
    sim.world.free_roam = prog.free_roam;
    sim.world.guardian_gold_border = prog.guardian_passed;
    sim.world.unlocked_regions = prog.unlocked_regions.iter().cloned().collect();
    for pb in &prog.placed_blocks {
        let v = VoxelId::from_wire_name(&pb.block);
        sim.world.set_voxel(pb.at[0], pb.at[1], pb.at[2], v);
    }
}

fn snapshot_pos_yp(
    sim_sv: StoredValue<Option<WorldSimulation>, LocalStorage>,
) -> Option<([f32; 3], [f32; 2])> {
    sim_sv.with_value(|opt| {
        opt.as_ref()
            .map(|s| (s.player.position.to_array(), [s.player.yaw, s.player.pitch]))
    })
}

fn handle_block_broken(
    target: TargetBlock,
    session: WorldSessionStore,
    auth: AuthStore,
    sim_sv: StoredValue<Option<WorldSimulation>, LocalStorage>,
    renderer_sv: StoredValue<Option<Box<dyn WorldRenderer>>, LocalStorage>,
) {
    let progress = session
        .progress
        .get_untracked()
        .unwrap_or_else(|| PlayerProgressDto {
            world_id: session.world_id.get_untracked(),
            revision: 1,
            updated_at: chrono::Utc::now(),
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
            taught_block_types: Default::default(),
            ku_states: Default::default(),
            placed_blocks: vec![],
            hotbar: vec![None; 9],
            settings: serde_json::json!({}),
        });
    let rebreaks = session.session_rebreaks.get_untracked();
    let action = evaluate_block_break_reveal(&target, &progress, &rebreaks);

    match action {
        BreakRevealAction::Rejected { code } => {
            session.play_cue(&SoundCue::QuizWrong);
            session.sign_error.set(Some(SignErrorEnvelope::from_code(
                code,
                None,
                "en",
                "local-break-check",
            )));
            return;
        }
        BreakRevealAction::OpenKuPopup {
            ku_id,
            optimistic_xp,
            is_crystal,
        } => {
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    let already_broken =
                        sim.world
                            .get_voxel(target.pos[0], target.pos[1], target.pos[2])
                            == VoxelId::Air;
                    if !already_broken {
                        sim.world.set_voxel(
                            target.pos[0],
                            target.pos[1],
                            target.pos[2],
                            VoxelId::Air,
                        );
                        sim.spawn_dropped_item(target.pos, target.voxel);
                    }
                    renderer_sv.update_value(|r_opt| {
                        if let Some(rend) = r_opt.as_mut() {
                            rend.apply_block_delta(sim, target.pos, VoxelId::Air);
                        }
                    });
                }
            });
            session.play_cue(&SoundCue::OreReveal);
            let icon = if is_crystal {
                TextureLayer::InsightCrystal
            } else {
                TextureLayer::KnowledgeOre
            };
            session.progress.update(|opt| {
                if let Some(p) = opt {
                    p.ku_states.entry(ku_id.clone()).or_insert_with(|| {
                        emc_core::LearnedKuRecordDto {
                            state: emc_core::KuState::Discovered,
                            ku_xp_awarded: 0,
                            rebreak_count: 0,
                            had_missed_quiz: false,
                            last_active_tab: PopupTab::Learn,
                            next_review_due_at: None,
                        }
                    });
                }
            });
            let mut ev = session.make_event(GameplayEventType::BlockBroken);
            ev.at = Some(target.pos);
            ev.block = Some(target.voxel.wire_name().to_string());
            ev.ku_id = Some(ku_id.clone());
            ev.region_id = Some(target.region_id.clone());
            session.queue_event(ev, optimistic_xp);
            session.open_ku_popup(ku_id, icon, Some(PopupTab::Learn), None);
        }
        BreakRevealAction::RebreakRewardOnly {
            ku_id,
            optimistic_xp,
        } => {
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    let already_broken =
                        sim.world
                            .get_voxel(target.pos[0], target.pos[1], target.pos[2])
                            == VoxelId::Air;
                    if !already_broken {
                        sim.world.set_voxel(
                            target.pos[0],
                            target.pos[1],
                            target.pos[2],
                            VoxelId::Air,
                        );
                        sim.spawn_dropped_item(target.pos, target.voxel);
                    }
                    renderer_sv.update_value(|r_opt| {
                        if let Some(rend) = r_opt.as_mut() {
                            rend.apply_block_delta(sim, target.pos, VoxelId::Air);
                        }
                    });
                }
            });
            session.session_rebreaks.update(|m| {
                *m.entry(ku_id.clone()).or_insert(0) += 1;
            });
            session.play_cue(&SoundCue::OreReveal);
            if optimistic_xp > 0 {
                session
                    .xp_flash_text
                    .set(Some(format!("+{optimistic_xp} XP")));
            }
            let mut ev = session.make_event(GameplayEventType::BlockBroken);
            ev.at = Some(target.pos);
            ev.block = Some(target.voxel.wire_name().to_string());
            ev.ku_id = Some(ku_id);
            ev.region_id = Some(target.region_id.clone());
            session.queue_event(ev, optimistic_xp);
            // Already learned / broken before -> NO quiz popup!
        }
        BreakRevealAction::OpenRegionMicroCard {
            region_id,
            block_type,
            optimistic_xp,
        } => {
            // Physically break the block & update the 3D mesh
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    let already_broken =
                        sim.world
                            .get_voxel(target.pos[0], target.pos[1], target.pos[2])
                            == VoxelId::Air;
                    if !already_broken {
                        sim.world.set_voxel(
                            target.pos[0],
                            target.pos[1],
                            target.pos[2],
                            VoxelId::Air,
                        );
                        sim.spawn_dropped_item(target.pos, target.voxel);
                    }
                    renderer_sv.update_value(|r_opt| {
                        if let Some(rend) = r_opt.as_mut() {
                            rend.apply_block_delta(sim, target.pos, VoxelId::Air);
                        }
                    });
                }
            });
            // Mark this block type as already taught in this region immediately so breaking
            // another block of the same type never triggers a quiz again!
            session.progress.update(|opt| {
                if let Some(p) = opt {
                    let list = p.taught_block_types.entry(region_id.clone()).or_default();
                    if !list.iter().any(|b| b == &block_type) {
                        list.push(block_type.clone());
                    }
                }
            });
            session.play_cue(&SoundCue::BlockBreak(target.voxel.material()));
            let mut ev = session.make_event(GameplayEventType::BlockBroken);
            ev.at = Some(target.pos);
            ev.block = Some(block_type);
            ev.region_id = Some(region_id);
            session.queue_event(ev, optimistic_xp);

            // First break of a NEW block type opens the next UNLEARNED concept & quiz from the PDF
            if let Some(pdf_ku_id) = session.next_pdf_ku_for_block_break() {
                let icon = target.voxel.texture_layer(2, false);
                session.open_ku_popup(pdf_ku_id, icon, Some(PopupTab::Learn), None);
            }
        }
        BreakRevealAction::SilentBreak => {
            // Already broke this block type before -> mine freely with ZERO quiz popup!
            sim_sv.update_value(|sim_opt| {
                if let Some(sim) = sim_opt.as_mut() {
                    let already_broken =
                        sim.world
                            .get_voxel(target.pos[0], target.pos[1], target.pos[2])
                            == VoxelId::Air;
                    if !already_broken {
                        sim.world.set_voxel(
                            target.pos[0],
                            target.pos[1],
                            target.pos[2],
                            VoxelId::Air,
                        );
                        sim.spawn_dropped_item(target.pos, target.voxel);
                    }
                    renderer_sv.update_value(|r_opt| {
                        if let Some(rend) = r_opt.as_mut() {
                            rend.apply_block_delta(sim, target.pos, VoxelId::Air);
                        }
                    });
                }
            });
            session.play_cue(&SoundCue::BlockBreak(target.voxel.material()));
            let mut ev = session.make_event(GameplayEventType::BlockBroken);
            ev.at = Some(target.pos);
            ev.block = Some(target.voxel.wire_name().to_string());
            ev.region_id = Some(target.region_id.clone());
            session.queue_event(ev, 0);
        }
    }

    let pos_yp = snapshot_pos_yp(sim_sv);
    spawn_local(async move {
        let api = auth.api_client();
        session
            .flush_sync(&api, pos_yp.map(|x| x.0), pos_yp.map(|x| x.1))
            .await;
    });
}

fn handle_interact_or_place(
    session: WorldSessionStore,
    auth: AuthStore,
    sim_sv: StoredValue<Option<WorldSimulation>, LocalStorage>,
    renderer_sv: StoredValue<Option<Box<dyn WorldRenderer>>, LocalStorage>,
) {
    let tgt = sim_sv.with_value(|opt| opt.as_ref().and_then(|s| s.target.clone()));
    let Some(target) = tgt else {
        return;
    };

    match target.voxel {
        VoxelId::CraftingTable if !session.is_crouching.get_untracked() => {
            session.inventory_open.set(false);
            session.crafting_table_open.set(true);
            play_global_sound(&SoundCue::UiClick);
            return;
        }
        VoxelId::LoreBookshelf => {
            session.codex_open.set(true);
            play_global_sound(&SoundCue::UiClick);
            return;
        }
        VoxelId::QuizChest => {
            session.open_quiz_chest(target.region_id);
            return;
        }
        VoxelId::StoryCampfire => {
            if let Some(ku) = session
                .kus
                .get_untracked()
                .values()
                .find(|k| k.region_id.as_deref() == Some(target.region_id.as_str()))
                .cloned()
            {
                session.open_ku_popup(
                    ku.id,
                    TextureLayer::StoryCampfire,
                    Some(PopupTab::Learn),
                    Some("Story Campfire — Real-world analogy spotlight!".to_string()),
                );
            }
            return;
        }
        VoxelId::GuardianShrine => {
            session.guardian_open.set(true);
            return;
        }
        VoxelId::RuneDoor => {
            let unlocked = session
                .progress
                .get_untracked()
                .map(|p| {
                    p.free_roam
                        || target
                            .binding
                            .as_ref()
                            .and_then(|b| b.gate_for_region.as_ref())
                            .map(|g| p.unlocked_regions.contains(g))
                            .unwrap_or(false)
                })
                .unwrap_or(false);
            if !unlocked {
                session.sign_error.set(Some(SignErrorEnvelope::from_code(
                    ErrorCode::RegionLocked,
                    Some(
                        "Learn at least 60% of the concepts in this chapter to dissolve this Rune Door, or toggle Free Roam in Settings (Esc)."
                            .to_string(),
                    ),
                    "en",
                    "local-rune-door",
                )));
            }
            return;
        }
        _ => {}
    }

    let slot = session.active_hotbar_slot.get_untracked();
    let place_wire = session
        .inventory
        .get_untracked()
        .slot(slot)
        .and_then(|st| lookup_item(&st.item_id))
        .and_then(|def| def.placeable_wire);
    if let Some(wire) = place_wire {
        let place_pos = target.adjacent_place_pos;
        let mut placed_pos_yp = None;
        sim_sv.update_value(|sim_opt| {
            if let Some(sim) = sim_opt.as_mut() {
                if let Ok(vox) = sim.try_place_block(place_pos, wire) {
                    session.inventory.update(|inv| {
                        inv.consume_from_slot(slot, 1);
                    });
                    session.sync_hotbar_from_inventory();
                    renderer_sv.update_value(|r_opt| {
                        if let Some(rend) = r_opt.as_mut() {
                            rend.apply_block_delta(sim, place_pos, vox);
                        }
                    });
                    if vox == VoxelId::BeaconOfRecall {
                        sim.beacon_respawns.push([
                            place_pos[0] as f32 + 0.5,
                            place_pos[1] as f32 + 1.0,
                            place_pos[2] as f32 + 0.5,
                        ]);
                    }
                    session.play_cue(&SoundCue::UiClick);
                    let mut ev = session.make_event(GameplayEventType::BlockPlaced);
                    ev.at = Some(place_pos);
                    ev.block = Some(wire.to_string());
                    session.queue_event(ev, 0);
                    placed_pos_yp = Some((
                        sim.player.position.to_array(),
                        [sim.player.yaw, sim.player.pitch],
                    ));
                }
            }
        });
        if let Some(pos_yp) = placed_pos_yp {
            spawn_local(async move {
                auth.load_runtime_config().await;
                let api = auth.api_client();
                session
                    .flush_sync(&api, Some(pos_yp.0), Some(pos_yp.1))
                    .await;
            });
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn detect_likely_mobile() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let narrow = win
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .map(|w| w <= 900.0)
        .unwrap_or(false);
    let coarse = win
        .match_media("(pointer: coarse)")
        .ok()
        .flatten()
        .map(|mql| mql.matches())
        .unwrap_or(false);
    narrow || coarse
}

#[cfg(not(target_arch = "wasm32"))]
fn detect_likely_mobile() -> bool {
    false
}
