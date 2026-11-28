# E-Minecraft — Backend Traceability Matrix

Version: `1.0.0` · Date: `2026-11-17` · Companion to `docs/BACKEND-PLAN.md`, `docs/openapi.yaml`, `docs/CONTRACTS.md`, and `docs/decisions/ADR-001..006.md`.

Every Functional Requirement (FR-101..1302), Non-Functional Requirement (NFR-01..13), §13 Edge Case (1–16), §17 MVP Definition of Done item (1–20), and PRD/ERP Contradiction (`INC-01..33`) is mapped to its owning Rust crate/module, API/DDL contract, and automated verification test.

---

## 1. Functional Requirements Traceability (FR-101..1302)

| Req ID | Pri | Summary | Rust Owner (`crate::module`) & API / DDL | Verification Test |
|---|---|---|---|---|
| **FR-101** | P0 | PDF upload ≤50 MB, ≤300 pages, sign-styled validation errors | `emc_pdf::ingest`, `emc_server::routes::documents` (`POST /api/documents`), `documents` DDL checks | `crates/pdf/tests/ingest_limits.rs::test_upload_limits_and_sign_errors` |
| **FR-102** | P0 | Upload progress, cancel, SHA-256 hash dedupe (reopen vs rebuild) | `emc_pdf::ingest`, `idx_documents_user_hash`, `POST /api/documents` (`200 DuplicateUpload`), `POST /api/documents/{id}/retry?rebuild=true` | `crates/server/tests/documents_test.rs::test_duplicate_pdf_reopen_or_rebuild` |
| **FR-103** | P0/P1 | All-page extraction (`lopdf`+`pdf-extract`), P1 OCR (`ocrs`+`rten`), honest stop on scan | `emc_pdf::extract`, `emc_pdf::ocr` (ADR-002) | `crates/pdf/tests/spike_corpus.rs::test_scanned_pdf_honest_stop_and_ocr` |
| **FR-104** | P0 | Password decryption in memory (`SecretString` + `zeroize`, never stored), corrupt retry | `emc_pdf::decrypt` (ADR-002), `422 PASSWORD_REQUIRED` / `INVALID_PDF_PASSWORD` | `crates/pdf/tests/decrypt_test.rs::test_encrypted_pdf_decrypt_and_zeroize` |
| **FR-105** | P0 | 100% full-document Coverage Gate & Coverage Report (`covered == sections_total`) | `emc_pipeline::gates::coverage`, `coverage_reports` DDL (`chk_full_coverage`) | `crates/pipeline/tests/coverage_gate_test.rs::test_96p_42sec_coverage_gate_ac` |
| **FR-106** | P1 | Language detection (`whatlang`), EN MVP, AR P1, confirmation pause | `emc_pdf::lang`, SSE `language_confirmation_required`, `POST /api/documents/{id}/retry?force_english_teach=true` | `crates/pdf/tests/lang_test.rs::test_language_detection_and_confirm` |
| **FR-107** | P0 | Delete source PDF while keeping world (`keep_source` toggle) | `emc_server::storage`, `DELETE /api/documents/{id}?delete_world=false` | `crates/server/tests/documents_test.rs::test_delete_source_keep_world` |
| **FR-201** | P0 | Concept Graph extraction (typed nodes/edges, page provenance) | `emc_pipeline::orchestrator` (Stage 5), `concept_nodes` & `concept_edges` DDL | `crates/pipeline/tests/stage5_graph_test.rs::test_concept_graph_extraction_schema` |
| **FR-202** | P0 | Paraphrase policy (≤6-word run, 0 shared 8-grams, regen ×2 → deterministic template) | `emc_core::gates::verify_lexical_gate`, `emc_pipeline::gates::fallback` (ADR-003) | `crates/core/tests/gates_test.rs::test_lexical_gate_good_vs_bad_20_5` |
| **FR-203** | P0 | Grounding policy (entailed claims, labeled analogies, cautious educational tone) | `emc_pipeline::gates::faithfulness`, `gate_results` DDL | `crates/pipeline/tests/gates_test.rs::test_faithfulness_judge_blocks_hallucination` |
| **FR-204** | P0 | Friendly style (Grade ≤8, ≤120 words, 2nd person, analogy + example + hook) | `emc_core::gates::verify_style_gate`, `KnowledgeUnitDto` (§20.2) | `crates/core/tests/gates_test.rs::test_style_gate_flesch_kincaid_and_length` |
| **FR-205** | P0 | Explain Simpler (Grade ≤5, `"eli5"`, <4s p95, cached per KU) | `emc_server::routes::kus` (`POST /api/kus/{id}/simplify`), `knowledge_units.body_levels` | `crates/server/tests/kus_test.rs::test_simplify_grades_and_caching` |
| **FR-206** | P1 | Apprentice / Scholar / Expert difficulty modes | `quiz_items.difficulty_mode`, `emc_pipeline::llm::prompts` (Prompt F) | `crates/pipeline/tests/quiz_forge_test.rs::test_difficulty_mode_parameter` |
| **FR-207** | P0 | Provenance chip (`page_span` numbers only, never raw source quotes) | `emc_core::schemas::KnowledgeUnitDto`, `VerifiedClaim` | `crates/core/tests/schemas_test.rs::test_ku_dto_contains_page_numbers_only` |
| **FR-208** | P0 | Per-KU confidence; `<0.65` excluded from Guardian scoring | `emc_server::services::guardian`, `knowledge_units.confidence` | `crates/server/tests/guardian_test.rs::test_guardian_excludes_low_confidence_kus` |
| **FR-301** | P0 | World ≥100×100 always (128 default, 256 cap, height 64, <200w Mini World AC) | `emc_worldgen::world_dimensions_for_ku_count`, `worlds` DDL check `BETWEEN 100 AND 256` | `crates/worldgen/tests/proptest_worldgen.rs::test_mini_world_150w_is_100x100` |
| **FR-302** | P0 | Document → World structure mapping (§8.2) | `emc_worldgen::layout`, `emc_worldgen::structures`, `emc_worldgen::placement` | `crates/worldgen/tests/proptest_worldgen.rs::proptest_worldgen_structure_mapping` |
| **FR-303** | P0 | Deterministic BLAKE3 seed (`9F27C0DE` / `9f27c0de`) + decoration-only re-roll | `emc_core::seed`, `emc_worldgen` (`ChaCha20Rng`, ADR-005), `PATCH /api/worlds/{id}` | `crates/worldgen/tests/proptest_worldgen.rs::proptest_determinism_and_reroll_isolation` |
| **FR-304** | P0 | 3–5 ores/KU, ≥12-block spacing, ≤40-block path distance, A* foot reachability | `emc_worldgen::placement`, `emc_worldgen::pathfinding` | `crates/worldgen/tests/proptest_worldgen.rs::proptest_all_clusters_reachable_astar` |
| **FR-305** | P0 | Streaming build (playable spawn ≤60s p50, full ≤5m p95) | `emc_pipeline::orchestrator` (Two-Phase Spawn-First, ADR-004), `GET /api/documents/{id}/events` | `crates/server/tests/sse_streaming_test.rs::test_sse_spawn_ready_before_full_build` |
| **FR-306** | P0 | Region Rune Door gates at 60% learned + Free Roam toggle | `emc_server::services::gameplay`, `player_progress.unlocked_regions` & `free_roam` | `crates/server/tests/gameplay_test.rs::test_region_gate_unlock_60pct_and_free_roam` |
| **FR-307** | P1 | Subject-aware theming (5 themes) + user override | `emc_core::theme::WorldTheme`, `PATCH /api/worlds/{id}` | `crates/server/tests/worlds_test.rs::test_theme_assignment_and_override` |
| **FR-308** | P0 | The Library spawn hub (title monument, Coverage Board, tutorial signs, radial paths) | `emc_worldgen::structures::build_library_hub` | `crates/worldgen/tests/structures_test.rs::test_spawn_library_hub_structure` |
| **FR-401–405** | P0 | Voxel movement/cozy mode/hotbar state persistence; first-break popup rule; +2 XP re-break | `emc_server::services::gameplay`, `PUT /api/worlds/{id}/progress`, `learned_kus.rebreak_count` | `crates/server/tests/gameplay_test.rs::test_rebreak_5_ores_single_popup_and_2xp` |
| **FR-406** | P0 | Decoratives & Beacons placeable; Knowledge Ores/Crystals non-placeable | `emc_server::services::gameplay::validate_block_placement` | `crates/server/tests/gameplay_test.rs::test_knowledge_ore_placement_rejected` |
| **FR-501–507** | P0 | Knowledge Popup data contract (Learn/Map/Quiz, truthful `"Got it! +25 XP"`, Simpler, Hook) | `emc_core::schemas::KnowledgeUnitDto`, `emc_core::xp` (ADR-006), `GET /api/kus/{id}` | `crates/server/tests/golden_path.rs::test_popup_payload_and_got_it_25xp` |
| **FR-601–603** | P0 | Mind Map subgraph (5–12 nodes, depth ≤3) & explicit `{available:false, reason}` skip | `emc_core::schemas::MindMapPayload` (§20.4), Stage 8, `GET /api/kus/{id}/mindmap` | `crates/server/tests/golden_path.rs::test_narrative_pdf_skips_mindmaps` |
| **FR-604** | P1 | Full Atlas view + PNG/JSON export | `emc_server::services::export` (`resvg`), `POST /api/worlds/{id}/export` | `crates/server/tests/export_test.rs::test_atlas_and_mindmap_png_export` |
| **FR-701–703** | P0 | 22 Advancements catalog, triggers, and grounded Insight Payloads | `emc_core::advancements`, `GET /api/worlds/{id}/advancements`, `advancements_earned` DDL | `crates/core/tests/advancements_test.rs::test_all_22_advancement_triggers` |
| **FR-704** | P0 | XP economy & marginal level curve (`level(n) = 100 * n`) | `emc_core::xp` (ADR-006) | `crates/core/tests/xp_test.rs::test_xp_awards_and_level_curve` |
| **FR-705** | P0 | Learning-gated Pickaxe tiers (Wooden / Stone 5 / Iron 15 / Diamond `min(30, T)` mastered) | `emc_core::tiers` (ADR-006) | `crates/core/tests/tiers_test.rs::test_pickaxe_tier_upgrades_and_crystal_gate` |
| **FR-706** | P1 | Daily streaks (reward consistency, zero absence penalty) | `emc_server::services::gameplay`, `PlayerProgressDto.streak_days` | `crates/server/tests/gameplay_test.rs::test_streak_increments_without_punishment` |
| **FR-707** | P2 | Cosmetic unlocks (interface-only) | `PlayerProgressDto.settings` | `crates/core/tests/schemas_test.rs::test_cosmetics_settings_schema` |
| **FR-801–802** | P0 | Quiz Forge (1–3 q/KU, per-option explanations, 0 XP loss on wrong) | Stage 9, `emc_server::services::mastery`, `POST /api/quizzes/{id}/attempts` | `crates/server/tests/quiz_test.rs::test_quiz_grading_and_zero_xp_penalty` |
| **FR-803** | P0 | Mastery state machine (`discovered → learned → mastered` ≥1 day apart) | `emc_core::mastery` + `Clock` trait (ADR-006), `learned_kus` DDL | `crates/core/tests/mastery_test.rs::test_mastery_requires_1_day_spacing_via_clock` |
| **FR-804** | P0 | Quiz Chests (1 per 3 KUs, `min(5, region_items)` regional mix) | `emc_worldgen::placement`, `GET /api/quizzes/chest_{rid}` | `crates/server/tests/quiz_test.rs::test_quiz_chest_5_question_regional_mix` |
| **FR-805** | P0 | Knowledge Guardian (10 q weighted to weakest, ≥80% pass, fail teaches 2 weakest) | `emc_server::services::guardian`, `POST /api/worlds/{id}/guardian` | `crates/server/tests/guardian_test.rs::test_guardian_fail_remediation_and_pass` |
| **FR-806** | P1 | Question & option shuffling per attempt (`attempt_nonce` seeded `ChaCha20Rng`) | `emc_server::services::mastery`, `quiz_attempts.attempt_nonce` | `crates/server/tests/quiz_test.rs::test_quiz_shuffling_per_attempt_nonce` |
| **FR-901** | P0 | Codex state support (states, region mastery %, last active tab) | `PlayerProgressDto.ku_states` (`last_active_tab`) | `crates/server/tests/gameplay_test.rs::test_codex_state_and_tab_restoration` |
| **FR-902–903** | P1 | Beacons of Recall SM-2-lite queue & `"N cards due"` counter (+25 XP/card) | `emc_core::mastery::MasterySchedule`, `GET /api/worlds/{id}/reviews/due` | `crates/server/tests/reviews_test.rs::test_sm2_review_due_queue_and_25xp` |
| **FR-904** | P1 | Ask the Librarian (grounded RAG over `pgvector` HNSW, polite refusal, 10/min rate limit) | `emc_server::routes::kus` (`POST /api/kus/{id}/ask`), `idx_doc_sections_vec` | `crates/server/tests/librarian_test.rs::test_librarian_grounded_and_out_of_book_refusal` |
| **FR-1001** | P0 | Guest token (`jsonwebtoken`) + one-click account merge (`argon2` / OAuth) | `emc_server::auth`, `POST /api/auth/guest`, `POST /api/auth/merge` | `crates/server/tests/auth_test.rs::test_guest_to_account_merge_preserves_worlds` |
| **FR-1002** | P0 | Continuous autosave (every 10 s + mutation, CRDT conflict-free merge) | `emc_server::services::gameplay`, `PUT /api/worlds/{id}/progress` | `crates/server/tests/gameplay_test.rs::test_autosave_conflict_free_merge` |
| **FR-1003** | P0 | World Library CRUD (reopen, rebuild, rename, 30-day soft-delete + `/restore` undo) | `GET /api/worlds`, `PATCH /api/worlds/{id}`, `DELETE /api/documents/{id}`, `POST /restore` | `crates/server/tests/worlds_test.rs::test_world_library_crud_and_undo_delete` |
| **FR-1004** | P2 | Read-only shared world assignment link (interface-only) | `worlds` DDL + P2 route stub | Contract schema check |
| **FR-1101–1104** | P0/P1 | Audio caption IDs, CB-safe block pattern tokens, Difficulty/Free-Roam settings | `PlayerProgressDto.settings`, `WorldManifest` | Schema validation test |
| **FR-1201–1203** | P0*/P1 | Certificate PNG (P0), Study Sheet MD/PDF (P1), Mind Map PNG/JSON (P1) (`resvg`) | `emc_server::services::export`, `POST /api/worlds/{id}/export` | `crates/server/tests/export_test.rs::test_exports_include_ai_disclosure_and_png` |
| **FR-1301–1302** | P2 | Teacher dashboard & FERPA rosters (interface-only) | `users.plan = 'teacher'` | Schema validation test |

---

## 2. Non-Functional Requirements Traceability (NFR-01..13)

| NFR ID | Target | Rust Mechanism & ADR | Verification Test / Metric |
|---|---|---|---|
| **NFR-01** | Upload → playable spawn (50p): p50 ≤60 s, p95 ≤150 s | Two-Phase Spawn-First Streaming (ADR-004): Stages 1–6 + Stage 10a geometry + Wave 1 (`r1` KUs) emits `spawn_ready`. | `crates/server/tests/perf_spawn_latency.rs` + `emc_spawn_ready_duration_seconds` |
| **NFR-02** | Full world build: p95 ≤5 min | Chapter-parallel Stages 5–6 + `buffer_unordered(8)` Wave 2 + local `candle` embeddings (<3 ms/KU). | `emc_full_build_duration_seconds` CI benchmark gate |
| **NFR-03** | Client render 60 fps / ≥30 fps Lite | Pre-baked `16×16×64` palette-indexed RLE chunk buffers (`<24 KB`) in `GET /api/worlds/{id}/regions/{rid}`. | `crates/worldgen/tests/chunk_rle.rs` |
| **NFR-04** | Popup open (cached KU): <150 ms | Inline JSONB in `knowledge_units` + Redis `ku:{id}:card` cache + region pre-fetch (`<15 ms` server p95). | `crates/server/tests/kus_test.rs::test_cached_ku_latency_under_15ms` |
| **NFR-05** | Explain Simpler generation: <4 s p95 (cached thereafter) | Pre-generated `"5"` for `r1`; Mid LLM (2.5 s timeout) + in-process `candle` meaning check (<3 ms) + write-through cache. | `crates/server/tests/kus_test.rs::test_simplify_latency_and_cache` |
| **NFR-06** | Landing TTI: <2 s on 4G | `CompressionLayer` (Brotli + Zstd), zero blocking auth calls on landing. | Synthetic 4G payload check |
| **NFR-07** | Availability: 99.5% monthly | Stateless `emc-server` pods, `/healthz` & `/readyz`, graceful `SIGTERM`, `apalis` Redis job recovery. | Worker crash-recovery test during active build |
| **NFR-08** | Browser support + 2D Expedition Map fallback | Identical REST/SSE contracts and 2D region polygons + `[x, y, z]` placements in `WorldManifest` serve 3D and 2D modes. | Contract test for 2D Expedition Map consumer |
| **NFR-09** | WCAG 2.1 AA + keyboard / captions | Audio caption IDs and CB-safe pattern IDs included in manifest/KU schemas. | Schema validation test |
| **NFR-10** | Autosave durability: ≤10 s progress lost on crash | 10 s periodic `PUT /progress` + immediate mutation flush + `sendBeacon` + CRDT revision merge. | Abrupt disconnect integration test (`<= 10 s` delta) |
| **NFR-11** | Cost per 50-page world: ≤$0.35 | Stage cache `(pdf_sha256, version, stage)`, local `candle` embeddings ($0), tiered models ($0.296 avg), `$0.60` circuit breaker. | `crates/pipeline/tests/cost_meter_test.rs` (`cost_microdollars <= 350_000`) |
| **NFR-12** | Localization: EN MVP, AR (RTL) P1, string-externalized | Locale catalogs `crates/core/locales/{en,ar}.json` keyed by `ErrorCode` and advancement slug. | `crates/core/tests/locales_test.rs` |
| **NFR-13** | 100 concurrent builds without p95 breach | Horizontal `apalis` workers + `cpu_heavy_semaphore` (`num_cpus`) and `llm_io_semaphore` (250/pod) (ADR-004). | `crates/server/tests/load_100_builds.rs` |

---

## 3. §13 Edge-Case Coverage Matrix (Rows 1–16)

| # | §13 Edge Case | Rust Owner & Detection Rule | Contract (`docs/CONTRACTS.md` §5) & Test |
|---|---|---|---|
| 1 | Scanned / image-only PDF | `emc_pdf::extract`: `pages_under_15_words / pages > 0.70 && image_xobject_count >= 0.5 * pages` → P1 `ocrs` or honest stop | HTTP 422 `SCANNED_PDF_OCR_UNAVAILABLE` / `SCANNED_PDF_OCR_FAILED` · `test_scanned_pdf_honest_stop_and_ocr` |
| 2 | <200 words total | `emc_pdf::segment`: `30 <= word_count < 200` → `mini_world = true`, `100×100×64` world | `mini_world_notice = "Small parchment, small quarry!"` · `test_mini_world_150w_is_100x100` |
| 3 | >300 pages / >50 MB | `RequestBodyLimitLayer(52_428_800)` + `lopdf` page count check (`> 300`); never truncates | HTTP 413 `DOCUMENT_TOO_LARGE` / 422 `PAGE_LIMIT_EXCEEDED` · `test_upload_limits_and_sign_errors` |
| 4 | Corrupt / non-PDF | `%PDF-` magic header + `lopdf::Document::load_mem` error catch | HTTP 422 `CORRUPT_OR_INVALID_PDF` · `test_upload_limits_and_sign_errors` |
| 5 | Password-protected | `doc.is_encrypted()` + `SecretString` decrypt in memory + `zeroize` | HTTP 422 `PASSWORD_REQUIRED` / `INVALID_PDF_PASSWORD` · `test_encrypted_pdf_decrypt_and_zeroize` |
| 6 | Non-text content (sheet music, blueprints) | `printable_word_count < 30 && image_xobject_count < 0.5 * pages` | HTTP 422 `NON_TEXT_DOCUMENT` · `test_non_text_blueprint_rejected` |
| 7 | Table / figure-heavy | Stage 3 Markdown pipe table normalization + figure captions; Stage 10 schematic blocks | `Placement` schematic blocks · `test_table_and_figure_caption_extraction` |
| 8 | Math-heavy | Stage 3 formula extraction into Lexical Gate `whitelist` (`__WL_k__`, `INC-17`) + `formula_plinth` | `CurriculumBlockType::FormulaPlinth` · `test_formula_whitelist_in_lexical_gate` |
| 9 | Unsupported language (MVP) | `whatlang::detect` confidence `>= 0.75` non-EN (non-AR in P1) pauses at `awaiting_lang_confirm` | SSE `language_confirmation_required` · `test_language_detection_and_confirm` |
| 10 | Pure narrative, no concept structure | Stage 8 deterministic graph check (`neighbors < 3 \|\| branching < 2 \|\| confidence < 0.60`) | `MindMapPayload` `{"available": false, "reason": "purely_linear_content"}` · `test_narrative_pdf_skips_mindmaps` |
| 11 | Duplicate upload | `(user_id, sha256_hex)` lookup in `documents` | HTTP 200 `DuplicateUpload` (`reopen` / `rebuild`) · `test_duplicate_pdf_reopen_or_rebuild` |
| 12 | LLM timeout / failure mid-build | `LlmGateway` retry ×2 + `pipeline_stage_cache` persistence + SSE `build_error` | `POST /api/documents/{id}/retry` resumes from cached stage · `test_mid_build_failure_and_resume` |
| 13 | Gate failure (verbatim / hallucination) | Stage 7 regen ×2 with failure reason → `build_verified_claims_template` + `qa_flagged = true` | `gate_results.used_template_fallback = true` · `test_gate_regen_and_template_fallback` |
| 14 | Offline mid-session | Client UUID event queue + server `processed_event_ids` deduplication & CRDT union on `PUT /progress` | HTTP 200 `ProgressSyncResponse` · `test_autosave_conflict_free_merge` |
| 15 | Low-end device / No WebGL2 | `WorldManifest` 2D polygons & `[x, z]` placements power 2D Expedition Map | `/api/worlds/{id}/manifest` · `test_2d_expedition_manifest_contract` |
| 16 | Popup during movement | Atomic world-pause on popup open; zero-velocity state sync | `docs/CONTRACTS.md` §6 · `test_popup_open_pauses_movement` |

---

## 4. §17 MVP Definition of Done Traceability (Items 1–20)

| # | §17 DoD Criterion | Verification Test in `crates/server/tests/golden_path.rs` |
|---|---|---|
| 1 | Upload 50-page PDF (`photosynthesis_50p.pdf`) → progress stages shown | `golden_path::step_01_upload_and_sse_stages` |
| 2 | Coverage Report shows `sections_covered == substantive_sections` (`42/42`) | `golden_path::step_02_coverage_report_100pct` |
| 3 | Spawn in The Library inside a `128×128×64` world (`≥100×100` verified) | `golden_path::step_03_manifest_128x128_and_library_spawn` |
| 4 | Walk into Region 1 (`r1`) and break a glowing Knowledge Ore | `golden_path::step_04_break_first_knowledge_ore` |
| 5 | Popup opens in `<150 ms` (`<15 ms` server) with paraphrased text (`0` shared 8-grams, longest run `≤6`) | `golden_path::step_05_popup_gates_and_latency` |
| 6 | Analogy, example, connection hook, and page span (`[12, 14]`) present | `golden_path::step_06_popup_fields_and_provenance` |
| 7 | Click `Explain Simpler` → Grade-5 text appears (`reading_grade <= 5.4`) | `golden_path::step_07_explain_simpler` |
| 8 | Switch to `Mind Map` tab → 5–12 node voxel-styled map renders (or clean skip on narrative PDF) | `golden_path::step_08_mindmap_and_narrative_skip` |
| 9 | Switch to `Quick Quiz` → answer 1 question → explanation shown → XP awarded | `golden_path::step_09_quick_quiz_and_explanation` |
| 10 | Advancement toast fires (`Getting an Education` / `Knowledge Is Power`) → click opens Insight Payload | `golden_path::step_10_advancement_toast_and_insight` |
| 11 | Re-break same ore → `+2 XP` only (`open_popup: false`, no popup spam) | `golden_path::step_11_rebreak_learned_ore_2xp` |
| 12 | Open `Codex (E)` → learned card listed with search & mastery bar | `golden_path::step_12_codex_state_verification` |
| 13 | Learn 60% of Region 1 → Rune Door to Region 2 dissolves (`unlocked_regions` contains `"r2"`) | `golden_path::step_13_rune_door_unlock_at_60pct` |
| 14 | Reach 15 KUs learned → Iron Pickaxe auto-upgrades → Insight Crystal breakable | `golden_path::step_14_iron_pickaxe_and_insight_crystal` |
| 15 | Attempt Knowledge Guardian (`min(30, T)` mastered via `Clock` +86,401s) → pass at `≥80%` → World Mastered + Certificate | `golden_path::step_15_guardian_remediation_and_pass_certificate` |
| 16 | Reload browser → position, inventory, and mastery restored (`GET /api/worlds/{id}/progress`) | `golden_path::step_16_reload_restores_progress` |
| 17 | World Library shows saved world; can reopen or delete (`GET /api/worlds`, `DELETE`, `POST /restore`) | `golden_path::step_17_world_library_reopen_and_delete` |
| 18 | Zero Mojang assets, fonts, or trademarks in bundle | CI asset/license audit check |
| 19 | All 4 automated content gates pass on 100% of KUs across 10 diverse test PDFs | `crates/pipeline/tests/corpus_10_pdfs_gates.rs` |
| 20 | P0 accessibility checks pass (keyboard-only flow, reduced motion, colorblind patterns, captions) | Schema & contract verification in `golden_path::step_20_accessibility_contracts` |

---

## 5. PRD / ERP Contradictions Resolution Register (`INC-01..33`)

| ID | Contradiction / Open Question | Resolution Owner |
|---|---|---|
| **INC-01** | Stage budgets in §7.1 sum to 190 s vs ≤3 min p95 and ≤60 s p50 spawn (FR-305). | ADR-004 & `BACKEND-PLAN.md` §5: Chapter-parallel LLM calls + Two-Phase Spawn-First Streaming (`spawn_ready` ≤45 s p50). |
| **INC-02** | Streaming spawn (FR-305) vs §7.4 "Publish only on full PASS". | ADR-004: `spawn_ready` fires only after Region `r1` KUs pass all 4 gates; `r2..rN` stay behind locked Rune Doors until verified. |
| **INC-03** | FR-803 "Mastery drives region gates, tool tiers" vs §9.2 & §17 DoD (`learned` for gates/Stone/Iron, `mastered` for Diamond). | ADR-006: Follow §9.2 & §17 DoD literally (`learned_or_mastered` for Rune Doors 60%, Stone 5, Iron 15; `mastered` for Diamond). |
| **INC-04** | Diamond Pickaxe requires `30 KUs mastered` (§9.2), impossible on `<30`-KU worlds (§8.1). | ADR-006: Diamond threshold is `min(30, total_world_kus)` mastered. |
| **INC-05** | FR-803 requires `≥1 day` spacing for `mastered`, blocking single-session Golden Path DoD testing (§17). | ADR-006: Injectable `Clock` trait in `emc_core::mastery` + dev header `X-Emc-Debug-Clock-Offset-Secs`. |
| **INC-06** | "World Mastered" is both Guardian pass outcome (§8.5) and Advancement #22 (100% KU mastery, §9.3). | ADR-006: Guardian pass awards #21 (`"The Guardian's Respect"`, +250 XP) and Certificate; #22 fires when `guardian_passed && mastered == total_kus`. |
| **INC-07** | Certificate export is marked P1 in FR-1203 but required by P0 FR-805 and MVP §17 DoD. | ADR-006 & `BACKEND-PLAN.md` §8: Certificate export promoted to **P0**. |
| **INC-08..12** | P0 UI keys/settings reference P1 features (Atlas `M`, Beacon review, Night Owl, Difficulty, OCR/AR/Librarian). | `CONTRACTS.md` §6–7: P0 schemas include all fields from day 1; Night Owl (#19) triggers on in-game night OR local hour 21–04. |
| **INC-13 & 22** | FR-402 breaking a block *type* for the first time in a region vs KU-only §20.2 schema; per-region vs global tracking. | `BACKEND-PLAN.md` §7: Non-ore block types return the region's verified Chapter/Landmark Micro-Card (tracked per-region in `taught_block_types`); Knowledge Ores track `learned_kus` globally per `ku_id`. |
| **INC-14** | Button label `"Got it! +25 XP"` (§10.4 / `ERP.html`) vs §9.1 listing `+25 XP` under `KU mastered` and missing `+2 XP` re-break. | ADR-006: Clicking `"Got it! +25 XP"` on an unlearned KU transitions `Discovered → Learned` and awards the KU's one-time 25 XP pool (`ku_xp_awarded = 25`) immediately; Beacon review awards +25 XP/card; learned ore re-break awards +2 XP (max 5/KU). |
| **INC-15** | Level curve `level(n) requires 100 × n XP` (§9.1) marginal vs cumulative ambiguity. | ADR-006: Matches `ERP.html` line 1835 marginal bar (`n → n+1` costs `100 * n` XP). |
| **INC-16** | Fixed 5-question Quiz Chest and 10-question Guardian on Mini Worlds with `<5` KUs. | ADR-006: Quiz Chest serves `min(5, region_quiz_count)`; Guardian serves 10 questions using parallel variants when `total_kus < 5`. |
| **INC-17** | Longest common run ≤6 words implies zero shared 8-grams unless whitelisted terms intervene. | ADR-003: Whitelisted domain terms/formulas collapse into single atomic tokens (`__WL_k__`) before both checks. |
| **INC-24 & 31** | Library delete undo toast vs 30-day soft delete (§11.5); source PDF deletion (FR-107) vs rebuild (FR-303). | `BACKEND-PLAN.md` §7: Unified 30-day soft-delete + `/restore`; deleting only the source PDF disables full rebuild (`409 SOURCE_DELETED_REBUILD_UNAVAILABLE`) while keeping reopen and decoration re-roll working. |
| **INC-25 & 26** | Schema field name drift (`body_levels` vs `levels`, `hook` vs `connection_hook`) and missing `(user_id, world_id)` keys in §11.4. | `CONTRACTS.md` §2 & `BACKEND-PLAN.md` §9: Wire JSON uses §20 names (`levels`, `connection_hook`); DDL uses composite primary keys `(user_id, world_id, ...)`. |
| **INC-28** | No upper KU cap vs `256×256` world cap and `≥12`-block spacing. | `BACKEND-PLAN.md` §6: Stage 6 caps/merges KUs at `<= 260` per world (`>= 1` KU per substantive section preserved). |
| **INC-33** | Theme naming alignment (`enchanted_forest_science` in §20.3 vs 5 ERP themes). | `CONTRACTS.md` §2: `enchanted_forest_science` is an accepted serde alias of `enchanted_forest`. |
