# E-Minecraft — Frontend Traceability Matrix (`docs/TRACEABILITY-FRONTEND.md`)

Version: `1.0.0` · Date: `2026-11-23` · Companion to `docs/FRONTEND-PLAN.md`, `docs/design-tokens.json`, `docs/ARTBOARD-MAP.md`, `docs/ASSET-MANIFEST.md`, and `docs/decisions/ADR-F01..F05.md`.

Maps every client-owned Functional Requirement (`FR-*`), Non-Functional Requirement (`NFR-*`), §13 Edge Case, §17 MVP Definition of Done item, and all 17 `ERP.html` Artboards (`AB-01..AB-17`) to its `FRONTEND-PLAN.md` section, Rust crate/module owner, and automated Rust test (`wasm-bindgen-test` / `thirtyfour` / screenshot-diff).

---

## 1. Client-Owned Functional Requirements Traceability

| Req ID | Pri | Client Responsibility | Plan Section & ADR | Rust Module (`crate::module`) | Automated Test |
|---|---|---|---|---|---|
| **FR-101** | P0 | Drag-and-drop + file-picker PDF upload (`≤50 MB`, `≤300p`), Minecraft sign validation errors | §1.2, §9 | `emc_client::ui::pages::landing`, `ui::errors::SignErrorDialog` | `e2e::upload::test_drag_drop_and_limit_error_sign` |
| **FR-102** | P0 | Upload progress bar (`"Uploading parchment…"`), cancel (`AbortController`), duplicate modal (Reopen / Rebuild) | §9 | `emc_client::net::upload`, `ui::pages::landing::DuplicateChoiceModal` | `e2e::upload::test_upload_cancel_and_duplicate_choice` |
| **FR-103** | P0 (OCR P1) | Render honest sign error on scanned PDF (`SCANNED_PDF_OCR_UNAVAILABLE`) — never open partial world | §9 | `emc_client::ui::errors::SignErrorDialog` | `e2e::upload::test_scanned_pdf_sign_error` |
| **FR-104** | P0 | In-memory password prompt modal (`PASSWORD_REQUIRED` / `INVALID_PDF_PASSWORD`, never stored), corrupt retry | §9 | `emc_client::ui::pages::landing::PasswordPromptModal` | `e2e::upload::test_password_prompt_and_retry` |
| **FR-105** | P0 | Live Coverage ticker on Building screen + Coverage Report board in Library Hub (`covered/sections_total` + exclusions) | §9, §7 | `emc_client::ui::pages::building::CoverageTicker`, `ui::library_board::CoverageBoardModal` | `e2e::golden::test_coverage_ticker_and_library_board` |
| **FR-106** | P1 | Language confirmation sign (`language_confirmation_required`) + Arabic RTL UI (`dir="rtl"`, `IBM Plex Sans Arabic`) | §9, §10, §16 | `emc_client::ui::pages::building::LangConfirmSign`, `state::i18n` | `e2e::p1_i18n::test_arabic_rtl_and_lang_confirm` |
| **FR-107** | P0 | `"Keep source for rebuilds"` toggle (default on) + delete-source action in World Library / Settings | §8, §9 | `emc_client::ui::pages::landing`, `ui::settings::PrivacyDeleteModal` | `e2e::library::test_delete_source_keep_world` |
| **FR-204** | P0 | Render ≤120-word Grade-8 body, 1 wooden-sign analogy, 1 example, 1 connection hook, mandatory AI disclosure | §5.1 | `emc_client::ui::popup::LearnTab` | `wasm_test::popup::test_learn_tab_renders_all_blocks_and_disclosure` |
| **FR-205** | P0 | `"Explain Simpler"` button stepping `8 → 5 → eli5` (`POST /simplify`), cached locally + `"↺ Grade 8"` return pill | §5.1, §15 (`CON-F05`) | `emc_client::ui::popup::PopupActionFooter`, `state::world::KuCache` | `e2e::golden::test_explain_simpler_8_to_5_to_eli5` |
| **FR-206** | P1 | Difficulty selector (`Apprentice / Scholar / Expert`) in Pause Settings | §16 | `emc_client::ui::settings::DifficultySelect` | `wasm_test::settings::test_difficulty_mode_persists` |
| **FR-207** | P0 | Provenance chip bottom-left (`"📄 Based on pages X–Y"` — page numbers only, never source quotes) | §5.1 | `emc_client::ui::popup::ProvenanceChip` | `wasm_test::popup::test_provenance_chip_pages_only` |
| **FR-208** | P0 | Cautious confidence badge on low-confidence KUs (`<0.65`) | §5.1 | `emc_client::ui::popup::LearnTab` | `wasm_test::popup::test_low_confidence_indicator` |
| **FR-301** | P0 | Render ≥100×100 up to 256×256×64 chunks, Bedrock Border wall + distance fog, Mini World friendly notice | §2.1, §2.4 | `emc_engine::world::WorldState`, `emc_client::ui::hud::MiniWorldNotice` | `e2e::golden::test_mini_world_100x100_notice` |
| **FR-302** | P0 | Render all §8.2/8.3 structures & blocks (title monument, biomes, landmarks, ores, crystals, plinths, schematic paintings, chests, campfires, shelves, Guardian) | §2.1, §2.3 | `emc_engine::atlas::recipes`, `emc_engine::world::apply_manifest_overlay` | `visual::test_block_taxonomy_and_library_hub` |
| **FR-303** | P0 | Display uppercase 8-hex seed (`9F27C0DE`), `"Regenerate layout"` button calling `PATCH /api/worlds/{id} {reroll_decoration: true}` | §1, §9 | `emc_client::ui::settings::WorldSeedCard` | `e2e::library::test_decoration_reroll_preserves_ores` |
| **FR-304** | P0 | Render reachable 3–5 ore clusters with glowing veins & clear spatial visibility | §2.1, §2.3 | `emc_engine::wgpu_3d`, `emc_engine::expedition_2d` | `e2e::golden::test_reach_and_mine_cluster` |
| **FR-305** | P0 | Enter spawn region on SSE `spawn_ready`, display `"chunk loading"` scaffolds & progress banner until `region_ready`/`build_complete` | §9, `ADR-F05` | `emc_client::net::sse::AuthEventStream`, `ui::hud::StreamingRegionsBanner` | `e2e::streaming::test_spawn_ready_and_region_scaffolds` |
| **FR-306** | P0 | Rune Door blocking locked regions, dissolve animation on 60% learned unlock, **Free Roam** toggle in Settings | §2.4, §6.1, §8 | `emc_engine::wgpu_3d::rune_door`, `emc_client::ui::settings::FreeRoamToggle` | `e2e::golden::test_rune_door_60pct_and_free_roam` |
| **FR-307** | P1 | Apply 5 subject themes (`ClassicOverworld`, `CrystalCavesLabs`, `RuinsAndDesertTemples`, `EnchantedForest`, `FloatingIslands`) + pre-build/settings override | §4, `design-tokens.json` | `emc_client::state::theme::ThemeController`, `emc_engine::atlas` | `visual::test_all_5_themes_palette_and_atlas` |
| **FR-308** | P0 | Render The Library hub (title monument, Coverage Board, region signposts, tutorial signs, exit/save totem, Librarian NPC P1) | §2.1, §7 | `emc_engine::world`, `emc_client::ui::library_board` | `e2e::golden::test_library_hub_interactables` |
| **FR-401** | P0 | Full §20.6 controls (`WASD`, mouse pointer lock, `Space`/`Shift`/`Ctrl`, `LMB`/`RMB`, `1–9`, `E`, `M`, `Tab`, `Q`, `Esc`), fully remappable | §6.4 | `emc_client::gameplay::input`, `ui::settings::KeyRemapPanel` | `wasm_test::input::test_keymap_remapping_and_q_quick_quiz` |
| **FR-402** | P0 | Exact new-block reveal rule: first break of block type/region or untaught ore → popup; re-break learned ore → `+2 XP` + particles only, zero popup spam | §6.1 | `emc_client::gameplay::reveal::evaluate_block_break_reveal` | `wasm_test::reveal::test_5x_rebreak_single_popup_and_2xp` |
| **FR-403** | P0 | Cozy mode: zero health/hunger, falling below `y=-4` teleports safely to last Beacon with inventory intact | §6.3 | `emc_engine::camera::check_cozy_fall_respawn` | `wasm_test::cozy::test_fall_respawns_at_beacon_intact` |
| **FR-404** | P1 | Virtual touch joystick + look zone + Break/Place buttons on coarse pointers; Explorer Lite preset (`<768px`, view dist 3, DPR 1.25) | §12 | `emc_client::ui::hud::TouchControlsOverlay`, `ui::responsive::ViewportTier` | `e2e::p1_mobile::test_touch_controls_and_explorer_lite` |
| **FR-405** | P0 | Hold-to-break 10-stage crack overlay, material particles & crunch audio, item fly-to-hotbar, break speed scales with `ToolTier` | §2.3, §6.2 | `emc_engine::crack`, `emc_engine::particles`, `emc_client::gameplay::breaking` | `wasm_test::breaking::test_10_stage_crack_and_tier_speed` |
| **FR-406** | P0 | Placement rules: decoratives & Beacons of Recall placeable; Knowledge Ores/Crystals/curriculum blocks NOT placeable | §6.3, §15 (`CON-F07`) | `emc_client::gameplay::placement` (`emc_core::theme::is_block_placeable`) | `wasm_test::placement::test_ores_rejected_beacons_allowed` |
| **FR-407** | P1 | Cosmetic 10-min day/night sky/sun cycle; weather off by default | §16 | `emc_engine::wgpu_3d::sky_cycle` | `wasm_test::sky::test_day_night_cycle_10min_period` |
| **FR-501** | P0 | 4 triggers (block break, Quiz Chest, advancement insight, Codex card); 1 popup at a time; world paused; exact key/pointer-lock teardown on close | §5.2 | `emc_client::state::popup::PopupStore`, `gameplay::input::on_popup_open/close` | `wasm_test::popup::test_single_popup_and_input_teardown` |
| **FR-502** | P0 | Pixel-exact §10.4 chrome (640×480 logical ≤90vw/85vh, 48px dirt header, bobbing 32×32 icon, silver bevels, 2px black outlines, 0 radius, purple tooltips) | §4, §5.1 | `emc_client::ui::popup::KnowledgePopup`, `assets/styles/popup.css` | `visual::test_knowledge_popup_pixel_spec` |
| **FR-503** | P0 | Inventory tabs (`Learn` / `Mind Map` / `Quiz`) + per-KU `last_active_tab` memory restored from Codex | §5.1, §5.2 | `emc_client::ui::popup::InventoryTabRow`, `state::progress` | `e2e::golden::test_codex_reopen_restores_tab` |
| **FR-504** | P0 | `Got it! +25 XP` (turns `"✓ Learned"` once paid), `Explain Simpler`, `Take Quiz`, `Ask the Librarian` (P1), `E`/`Esc` close, never auto-closes | §5.1, §5.2 | `emc_client::ui::popup::PopupActionFooter` | `e2e::golden::test_popup_actions_and_never_autoclose` |
| **FR-505** | P0 | Connection hook footer + `[WAYPOINT]` button setting 3D/2D/minimap compass beacon to target KU cluster | §5.1, §7.1 | `emc_client::ui::popup::ConnectionHookBar`, `emc_engine::renderer::set_waypoint` | `e2e::golden::test_connection_hook_sets_compass_waypoint` |
| **FR-506** | P1 | Browser TTS (`web_sys::SpeechSynthesis`) reading Learn tab aloud, cancelling cleanly on close/tab switch | §10 | `emc_client::ui::popup::TtsControls` | `wasm_test::a11y::test_tts_play_and_cancel_on_close` |
| **FR-507** | P0 | `<150 ms` popup open via Region bulk `KuCache` + 20-block proximity prefetch + Enchanting-Glyph skeleton on cold miss | §5.2, §9, `ADR-F05` | `emc_client::net::prefetch`, `ui::popup::EnchantingGlyphSkeleton` | `e2e::perf::test_cached_popup_open_under_150ms` |
| **FR-601** | P0 | Deterministic radial SVG Mind Map (5–12 nodes, depth ≤3, grass center, themed branch blocks, hanging wooden signs, chain edges + plaques, pan/zoom `0.5–2×`, node click → mini card → popup) | §7.3 | `emc_client::ui::mindmap::{RadialLayoutEngine, MindMapSvgCanvas, NodeMiniCard}` | `e2e::golden::test_mindmap_pan_zoom_and_node_click` |
| **FR-602/603** | P0 | Skip rule: on `{available: false, reason}`, Mind Map tab is **completely absent from DOM** — zero empty/placeholder canvases | §5.1, §7.3 | `emc_client::ui::popup::InventoryTabRow` | `e2e::narrative::test_skipped_mindmap_hides_tab_completely` |
| **FR-604** | P1 | Full Knowledge Atlas (`M` in M2): growing knowledge graph, fogged unlearned silhouettes, PNG export via `resvg` | §7.3, `ADR-F03` | `emc_client::ui::map::KnowledgeAtlasView`, `crates/client-export` | `e2e::p1_atlas::test_atlas_fogged_nodes_and_resvg_png` |
| **FR-701** | P0 | Top-right `320×64` toast, `200ms` slide, `5s` dwell, hover-pause, **max 3 visible + FIFO queue**, original 3-note chime | §7.2, §11 | `emc_client::ui::advancements::ToastStack` | `wasm_test::toasts::test_fifo_queue_max_3_and_hover_pause` |
| **FR-702** | P0 | Clicking toast/node opens Knowledge Popup pre-filled with grounded `insight_text`; major advancements auto-open cleanly | §7.2 | `emc_client::ui::advancements::ToastStack`, `state::popup` | `e2e::golden::test_advancement_toast_opens_insight_popup` |
| **FR-703** | P0 | `Tab` Advancement Tree (22 nodes, Task/Goal/Challenge frames, locked grayscale + purple hints, progress counters) | §7.2, §15 (`CON-F08`) | `emc_client::ui::advancements::AdvancementTreeModal` | `visual::test_advancement_tree_frames_and_counters` |
| **FR-704** | P0 | Green XP bar + level (`100 × n`) mirroring `emc_core::xp` and reconciling with server | §7.1, §8.1 | `emc_client::ui::hud::XpBarAndLevel`, `state::progress` | `wasm_test::progress::test_xp_bar_matches_emc_core_curve` |
| **FR-705** | P0 | Learning-gated Pickaxe tier display & upgrade toast (`Wooden → Stone → Iron → Diamond`), Insight Crystal Iron gate sign | §6.1, §7.1 | `emc_client::ui::hud::Hotbar9Slot`, `emc_core::tiers` | `e2e::golden::test_iron_pickaxe_unlocks_insight_crystal` |
| **FR-706** | P1 | Daily streak counter & gentle goals (zero absence shame) | §7.1, §16 | `emc_client::ui::hud::QuestTracker` | `wasm_test::hud::test_streak_badge_display` |
| **FR-707** | P2 | Cosmetic unlock selector (pickaxe skins / particle trails) | §16 | Post-launch (`p2-cosmetics` stub) | Interface check |
| **FR-801/802** | P0 | Quiz tab parchment card, 4 beveled options, instant feedback (green flash + orb ding + XP fly / 2px red shake + soft thud + hint), per-option explanations, 0 XP loss | §5.1, §10 | `emc_client::ui::popup::QuizTab` | `e2e::golden::test_quiz_correct_and_wrong_paths_zero_loss` |
| **FR-803** | P0 | Render `Discovered → Learned → Mastered` badges & spaced-mastery indicator | §7.4, §8.1 | `emc_client::ui::codex::MasteryBadge` | `wasm_test::codex::test_mastery_state_badges` |
| **FR-804** | P0 | Interact with Quiz Chest → open 5-question regional mix quiz (`GET /api/quizzes/chest_{rid}`) | §3, §5 | `emc_client::ui::popup::QuizTab` (Chest mode) | `e2e::golden::test_quiz_chest_regional_mix` |
| **FR-805** | P0 | Knowledge Guardian Shrine UI (golem portrait, 10-q quiz, fail opens 2 weakest remediation popups, pass triggers fireworks + gold world border + Certificate PNG) | §2.4, §7, `ADR-F03` | `emc_client::ui::guardian::GuardianModal`, `crates/client-export` | `e2e::golden::test_guardian_fail_remediation_and_pass_certificate` |
| **FR-901** | P0 | Codex (`E`): search, filter by region/state, mastery bars, chapter mastery %, reopen restores last tab | §7.4 | `emc_client::ui::codex::CodexModal` | `e2e::golden::test_codex_search_filter_and_reopen` |
| **FR-902/903** | P1 | Beacons of Recall review UI, urgency beam color, `"N cards due"` on Quest Tracker | §2.4, §7.1 | `emc_engine::wgpu_3d::beacon_beam`, `emc_client::ui::hud::QuestTracker` | `e2e::p1_review::test_beacon_due_queue_and_beam_color` |
| **FR-904** | P1 | Ask the Librarian villager NPC & chat drawer (`POST /api/kus/{id}/ask`, grounded provenance + polite refusal) | §5.1, §16 | `emc_client::ui::popup::LibrarianDrawer` | `e2e::p1_librarian::test_librarian_answer_and_refusal` |
| **FR-1001** | P0 | Automatic Guest JWT (`POST /api/auth/guest`) + one-click account merge modal (`POST /api/auth/merge` + minor consent gate) | §8.2 | `emc_client::state::auth::AuthStore`, `ui::settings::AccountMergeCard` | `e2e::auth::test_guest_session_and_account_merge` |
| **FR-1002** | P0 | Continuous autosave (every 10 s + mutation flush + `keepalive` on unload) + exact resume of pos/inv/XP/states/tabs | §8.2, `ADR-F05` | `emc_client::net::sync::SyncEngine` | `e2e::golden::test_refresh_restores_exact_state` |
| **FR-1003** | P0 | World Library shelf UI (book-spine cards w/ coverage %, mastery %, last played; reopen, rebuild, rename, delete + undo toast) | §1.2, `ARTBOARD-MAP` | `emc_client::ui::pages::library::WorldLibraryPage` | `e2e::library::test_library_crud_and_undo_delete` |
| **FR-1004** | P2 | Shared read-only world link route stub | §16 | Post-launch (`p2-classroom` stub) | Interface check |
| **FR-1101** | P0 | Pause Settings: sound mute + sliders, graphics presets (`Fast/Fancy/Fabulous`), view distance, FOV, mouse sensitivity, key remaps, Free Roam, difficulty (P1) | §4, §6.4, §11 | `emc_client::ui::settings::PauseSettingsModal` | `e2e::settings::test_settings_persist_across_reload` |
| **FR-1102** | P0 (TTS P1) | Pixel↔Atkinson toggle, UI scale `100–150%`, 8-family CB patterns, reduced-motion, full keyboard path, captions pulses, WCAG 2.1 AA, TTS (P1) | §10 | `emc_client::ui::settings::AccessibilityPanel`, `ui::hud::CaptionsPulseBar` | `e2e::a11y::test_all_p0_accessibility_controls` |
| **FR-1103** | P0 | Never rely on color alone; distinct 16×16 ore silhouettes + CB pattern masks + quiz icons/labels | §4, §10 | `emc_engine::atlas::recipes`, `emc_client::ui::popup::QuizTab` | `visual::test_colorblind_patterns_and_icons` |
| **FR-1201** | P1 | Study Sheet MD/PDF export download button (`POST /api/worlds/{id}/export`) | §16, `ADR-F03` | `emc_client::ui::codex::StudySheetExportBtn` | `e2e::p1_export::test_study_sheet_download` |
| **FR-1202** | P1 | Pure-Rust Mind Map PNG (`resvg` + `tiny-skia`) & §20.4 JSON export | §7.3, `ADR-F03` | `crates/client-export`, `emc_client::ui::mindmap` | `wasm_test::export::test_resvg_mindmap_png_and_json` |
| **FR-1203** | P0 (DoD-15) / P1 | Pure-Rust `"World Mastered"` Certificate PNG (`resvg` + `tiny-skia`, world name, date, mastery score, AI disclosure) | §7, `ADR-F03` | `crates/client-export::certificate`, `ui::guardian::CertificateExportBtn` | `wasm_test::export::test_resvg_certificate_png_valid` |
| **FR-1301/1302** | P2 | Teacher classroom dashboard route stub | §16 | Post-launch (`p2-classroom`) | Interface check |

---

## 2. Client-Owned Non-Functional Requirements Traceability

| NFR ID | Target | Plan Mechanism | Verification Test |
|---|---|---|---|
| **NFR-03** | 60 fps iGPU @1080p; ≥30 fps Lite; no quality drop on look/drag | §2.2–2.4 (`wgpu` + off-thread `gloo-worker` greedy meshing, 8-byte vertex, `texture_2d_array`, frustum culling, GPU arena pool, locked DPR 2/1.25) | `bench::m0_128x128_60fps_igpu` + `FrameBudgetMonitor` assertion |
| **NFR-04** | Popup open (cached KU) `<150 ms` | §5.2, §9, `ADR-F05` (Region bulk `KuCache` + 20-block Mind Map prefetch + glyph skeleton) | `e2e::perf::test_cached_popup_open_under_150ms` |
| **NFR-05** | Explain Simpler `<4 s` p95 (cached thereafter) | §5.1, §8.1 (local write-through `KuCache` after first `POST /simplify`) | `e2e::golden::test_explain_simpler_cached_second_click` |
| **NFR-06** | Landing TTI `<2 s` on 4G | §13.1–13.2 (`≤420 KB` Brotli landing transfer, lazy `wgpu` init, lazy `emc-export-worker`, `wasm-opt -Oz`, self-hosted WOFF2 subsets) | CI `bundle_size_gate` + 4G-throttled `thirtyfour` TTI test |
| **NFR-08** | Latest Chrome/Edge/Firefox/Safari · WebGL2 · 2D fallback | §1, §3, `ADR-F01`, `ADR-F02`, `ADR-F04` (WebGPU → WebGL2 → 2D Expedition Map; zero COOP/COEP) | `e2e::fallback::test_no_webgl2_2d_expedition_loop` (Chrome + Firefox CI) |
| **NFR-09** | WCAG 2.1 AA on all 2D UI; full keyboard path | §4, §10 (`design-tokens.json` contrast table, focus trap, WAI-ARIA roles, keyboard controls) | `e2e::a11y::test_wcag_aa_and_full_keyboard_loop` |
| **NFR-10** | Autosave durability `≤10 s` loss on crash | §8.2, `ADR-F05` (10 s timer + 250 ms mutation flush + IndexedDB outbox + `keepalive`) | `e2e::sync::test_crash_reload_and_offline_reconnect` |
| **NFR-12** | EN MVP; AR (RTL) P1; strings externalized day 1 | §10, §16 (`emc_core::error` locale JSON + `client-app/locales/{en,ar}.json`) | `wasm_test::i18n::test_no_hardcoded_error_copy_and_rtl_dir` |

---

## 3. §13 Edge Cases & §17 MVP DoD Traceability (Client Items)

| Item | Scenario / DoD Criterion | Plan Section | Verification Test |
|---|---|---|---|
| **§13-1..9** | Scanned, `<200w` Mini World, `>300p/>50MB`, corrupt, password, non-text, tables/math, unsupported lang | §9 (`SignErrorDialog`, `PasswordPromptModal`, `LangConfirmSign`, `MiniWorldNotice`) | `e2e::edge_cases::test_upload_edge_case_signs` |
| **§13-10 / DoD-06** | Pure narrative / `<3` relations → Mind Map tab hidden, zero empty map canvases | §5.1, §7.3 | `e2e::narrative::test_skipped_mindmap_hides_tab_completely` |
| **§13-11 / DoD-03** | Duplicate upload → Reopen/Rebuild modal; identical seed layout | §9, `ADR-005` | `e2e::upload::test_duplicate_and_seed_determinism` |
| **§13-12** | LLM timeout mid-build → Retry sign; spawn stays playable if streamed | §9 (`build_error { spawn_playable }`) | `e2e::streaming::test_mid_build_error_keeps_spawn_playable` |
| **§13-14** | Offline mid-session → `"Offline — progress saved locally"` banner + IndexedDB queue + reconnect sync | §8.2, `ADR-F05` | `e2e::sync::test_offline_banner_and_idempotent_reconnect` |
| **§13-15 / DoD-18** | Low-end device Lite prompt + No WebGL2 → 2D Expedition Map completes same learning loop | §2.4, §3, `ADR-F04` | `e2e::fallback::test_no_webgl2_2d_expedition_loop` |
| **§13-16** | Popup during movement → pointer lock released + all movement keys cleared cleanly on open & close | §5.2 | `wasm_test::popup::test_pointer_lock_and_movement_key_teardown` |
| **DoD-04 / 05** | New ore → popup `<150 ms`; re-break 5× same KU → 0 extra popups | §5.2, §6.1 | `e2e::golden::test_new_ore_popup_and_5x_rebreak` |
| **DoD-07..15** | Mind map pan/zoom/click, Simpler ≤grade 5, Toast→Insight, Quiz feedback, 60% Rune Door & Free Roam, Iron Crystal, Codex search/restore, Refresh resume, Guardian fail/pass + fireworks + certificate | §5–8, `ADR-F03` | `e2e::golden::test_full_mvp_golden_path` |
| **DoD-16 / 17** | Instant mute + captions pulses; reduced-motion + Atkinson font + CB patterns verified | §10, §11 | `e2e::a11y::test_mute_captions_and_a11y_toggles` |
| **DoD-19** | 30-minute soak: zero leaked listeners/loops, stable memory, autosaves intact | §13.3, §14.2 | `e2e::soak::test_30_min_soak_stability` |
| **DoD-20** | Art audit: zero Mojang assets, sounds, or fonts detected | `ASSET-MANIFEST.md`, `ADR-F03` | `ci::asset_audit::test_zero_third_party_or_mojang_assets` |

---

## 4. All 17 `ERP.html` Artboards Traceability (`AB-01..AB-17`)

| Artboard | Title | Plan Section | `ARTBOARD-MAP.md` Ref | Verification Test |
|---|---|---|---|---|
| **AB-01** | Cover & Brand Lockup | §4, §12 | §2 (AB-01) | `visual::test_landing_lockup_and_panorama` |
| **AB-02** | Color System | §4 (`design-tokens.json`) | §2 (AB-02) | `wasm_test::tokens::test_css_and_rust_match_design_tokens_json` |
| **AB-03** | Type & Chrome Grammar | §4, §10 (`ASSET-MANIFEST.md`) | §2 (AB-03) | `visual::test_bevels_buttons_tooltips_and_pixel_floor` |
| **AB-04** | Block Taxonomy | §2.3, §6.1–6.3 | §2 (AB-04) | `wasm_test::atlas::test_all_9_blocks_cracks_and_cb_patterns` |
| **AB-05** | Knowledge Popup Spec | §5 | §2 (AB-05) | `visual::test_knowledge_popup_pixel_spec` + `e2e::golden` |
| **AB-06** | HUD, Screens & Audio | §7.1, §11 | §2 (AB-06) | `visual::test_world_hud_layout` + `e2e::a11y::test_mute_captions` |
| **AB-07** | Toast, Tree & Responsive | §7.2, §12 | §2 (AB-07) | `wasm_test::toasts` + `visual::test_responsive_breakpoints` |
| **AB-08** | Advancement Catalog (22) | §7.2, §15 (`CON-F08`) | §2 (AB-08) | `e2e::golden::test_advancement_catalog_22_and_insights` |
| **AB-09** | Mind Map System | §7.3, `ADR-F03` | §2 (AB-09) | `e2e::golden::test_mindmap_pan_zoom` + `e2e::narrative` |
| **AB-10** | World Architecture | §2, §3 | §2 (AB-10) | `e2e::golden::test_manifest_render_3d_and_2d` |
| **AB-11** | AI Pipeline & Gates | §9, §5.1 | §2 (AB-11) | `e2e::streaming::test_sse_11_stages_and_coverage` |
| **AB-12** | Progression & Mastery | §6, §7.1, §8.1 | §2 (AB-12) | `wasm_test::progress` + `e2e::golden::test_guardian` |
| **AB-13** | Data Model & API | §1, §9 (`ADR-F01/F05`) | §2 (AB-13) | `wasm_test::net::test_core_dto_roundtrip_all_endpoints` |
| **AB-14** | NFR & Analytics | §13, §14 | §2 (AB-14) | `wasm_test::telemetry::test_18_events_batch_no_pii` |
| **AB-15** | Requirements & DoD | §14, `TRACEABILITY-FRONTEND.md` | §2 (AB-15) | Full CI test matrix |
| **AB-16** | Release, Risk & Integrity | §15, §16, §17 | §2 (AB-16) | Feature-flag build matrix (`default` P0 vs `--features p1`) |
| **AB-17** | Safety, Edge Cases & Glossary | §9, §10, §15 | §2 (AB-17) | `e2e::edge_cases::test_all_24_sign_error_codes` |
