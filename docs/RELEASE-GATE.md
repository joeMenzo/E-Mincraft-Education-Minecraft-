# E-Minecraft — Release Gate Decision (`docs/RELEASE-GATE.md`)

**Date:** 2026-11-28 (Wave 1 Security & Release-Hardening Update)  
**Gatekeeper:** Independent Principal Reviewer / Release Engineer  
**Supporting Audit:** [`docs/REVIEW.md`](REVIEW.md)  

---

## VERDICT: **REJECT (HOLD PRODUCTION — PR & STAGING READY)**

Significant S0 security, crypto, PDF decryption, anti-cheat, content-safety gate, panic, 2D-parity, and deployment-pipeline blockers have been **closed and verified by automated tests** (11 previously ignored `BUG-*` tests now pass cleanly, `cargo fmt --check`, native + WASM `clippy -D warnings`, and `cargo test --workspace` all pass).

However, **production launch remains gated** on:
- **REV-001 (partial):** Real HTTP LLM (`RealLlmGateway` for Gemini/OpenAI + `GeminiEmbeddingProvider`) is now implemented, **but** production Postgres + Redis + S3/R2 persistence and async worker queue execution remain to be provisioned and wired (currently in-memory state).
- **REV-008:** Live 3D Rune Door voxel dissolve on unlock/Free Roam.
- **Remaining S1 defects (`BUG-004`, `BUG-009`, `BUG-010`, `BUG-012..016`, `BUG-020`)** and **headless browser E2E (`BUG-ENV-01`)** + **external trademark clearance (`PRD.md` §14)**.

---

## Mandatory Closure List Before Shipping

### S0 Blockers (7 Closed / 2 Open or Partial)

- [ ] **REV-001 (`BUG-018`) — Production LLM, Persistence & Async Streaming (PARTIAL):** Real HTTP `RealLlmGateway` (Gemini/OpenAI) + `GeminiEmbeddingProvider` implemented in `crates/pipeline/src/ai_llm.rs`. Still open: wire live PostgreSQL+pgvector + Redis job queue + S3/R2 blob storage and asynchronous worker streaming (requires provisioned backend infra).
- [x] **REV-002 (`BUG-005` + expanded) — AuthZ / IDOR & Tenant Isolation (CLOSED):** Centralized `require_world_owner`, `require_document_owner`, and `require_ku_owner` enforced across all 15+ routes (`routes.rs`, `services.rs`); `chest_<rid>` strictly tenant-scoped. Verified by `qa_security_privacy::sec_authz_idor_all_world_progress_ku_quiz_sse_endpoints_reject_other_user` (PASS).
- [x] **REV-003 — Server-Authoritative Progression & Anti-Cheat (CLOSED):** `item_id` deduplicated via `HashSet` in `submit_quiz_attempt` and `handle_guardian`; `ku_id` and `region_id` validated against world document/manifest in `sync_progress`; `SessionHeartbeat` capped by server elapsed time.
- [x] **REV-004 (`BUG-001`, `BUG-002`, `BUG-003`) — Real Content-Safety Gates (CLOSED for FK/2nd-person/lexical/fallback):** Real Flesch-Kincaid grade (`compute_flesch_kincaid_grade`), word-boundary `has_second_person`, hardened Unicode/underscore lexical tokenizer, and `break_verbatim_runs` in template fallback. Verified by all 15 `qa_gates` tests + `corpus_10_pdfs_gates` (PASS).
- [x] **REV-005 (`BUG-006`, `BUG-011`) — Cryptography & Secrets (CLOSED):** Startup fail-fast guard (`AppConfig::validate_for_startup`) in production; CSPRNG 96-bit AES-256-GCM nonces (`OsRng`); keyed BLAKE3 MAC + expiry verification in `download_signed_export`. Verified by `sec_s11_5_aes256gcm_encryption_at_rest_and_unique_random_nonces` and `sec_s11_5_signed_export_url_must_enforce_signature_and_expiry` (PASS).
- [x] **REV-006 (`BUG-008`) — Real PDF Decryption (CLOSED):** Real `lopdf::Document::decrypt` with `InvalidPdfPassword` rejection and secret zeroization. Verified by `qa_pdf_corpus::fr104_real_lopdf_encrypted_pdf_must_reject_wrong_password` (PASS).
- [x] **REV-007 — Runtime Panic Elimination (CLOSED):** Safe UTF-8 char slicing and `.first().ok_or(ErrorCode::Internal)?` replacing `graph.nodes[0]` panics.
- [ ] **REV-008 — Live 3D Rune Door Dissolve (OPEN):** Remove/dissolve `VoxelId::RuneDoor` voxels via `apply_block_delta` when `unlocked_regions` grows or `free_roam` toggles ON.
- [x] **REV-009 — 2D Expedition Map Parity (CLOSED):** 2D movement routed through `sim.step(dt_secs)` (collision + Rune Doors + `RegionEntered`); instant double-break on 2D `mousedown` removed in favor of hold-to-break.

### S1 Major Defects (3 Closed / 13 Open)

- [ ] **REV-010 (`BUG-016` + expanded) — Client Persistence & Soak Leaks:** Eliminate all 4 `.forget()` leaks (`net/idb.rs`, `state/session.rs`); implement `idb_get` for reload hydration.
- [ ] **REV-011 — Worker Integration & 3D Renderer Fidelity:** Wire `emc-mesher-worker` and `emc-export-worker` into `client-app`.
- [ ] **REV-012 (`BUG-015`) — WASM Bundle Budget (NFR-06):** Enable `wasm-opt -Oz` and shrink release WASM below `<= 340 KB` Brotli (`< 420 KB` hard cap).
- [ ] **REV-013 — Privacy, Retention & Soft-Delete Enforcement:** Purge `DocumentRecord.ingested` when `keep_source=false` and run scheduled 30-day hard-purge worker.
- [x] **REV-014 (`BUG-021` + expanded) — Rate Limits & Explicit CORS (CLOSED for CORS + rate limits):** Explicit `EMC_CORS_ORIGINS` allowlist (supports Vercel preview wildcards), production `5/hr` upload rate limit, and `POST /api/auth/guest` rate limit.
- [ ] **REV-015 — Server Async Safety, Concurrency & Memory Bounds:** Offload heavy PDF/Argon2/worldgen to `spawn_blocking` and persist in Postgres/Redis.
- [ ] **REV-016 (`BUG-004`) — Worldgen Placement & Chunk Palette:** Enforce `<= 40` block path distance in `placement.rs`.
- [x] **REV-017 (`BUG-007`) — Decoration Re-Roll Integrity (CLOSED):** `PATCH /api/worlds/{id}` (`reroll_decoration`) preserves `theme` and curriculum `placements`. Verified by `fr303_server_patch_reroll_decoration_must_preserve_ku_placements_and_theme` (PASS).
- [ ] **REV-018 (`BUG-010`) — Non-English Confirmation & `/retry`:** Persist non-English uploads in `awaiting_lang_confirm` + SSE `language_confirmation_required`.
- [ ] **REV-019 (`BUG-022`) — Guardian Weak-KU Weighting:** Weight Guardian questions & fail remediation toward lowest mastery KUs.
- [x] **REV-020 — Curriculum Block Placeability (`FR-406`) (CLOSED):** Unified `is_block_placeable` with `BlockKind::is_placeable_by_player()`.
- [ ] **REV-021 — PDF Extraction & Orchestrator Polish:** Refine `/Image` XObject detection and `WorldTheme::infer_from_text`.
- [ ] **REV-022 (`BUG-012`, `BUG-013`, `BUG-014`) — Design Tokens, `>=16px` Pixel Font, `/design` Gallery:** Close remaining `DESIGN.md` §2/§12 token & font size items.
- [ ] **REV-023 — Test Integrity Hardening:** Full 100-distinct-PDF HTTP load test and real `resvg` pixel-diff baseline.
- [ ] **REV-024 — SSE Reconnect & Mind Map Skip Logging:** Add `Last-Event-ID` exponential-backoff reconnect in `building.rs`.
- [ ] **REV-025 (`BUG-009`, `BUG-020`) — Server PNG/PDF Export Encoder & Cached Explain Simpler:** Emit valid IDAT/IEND PNGs + real PDF study sheets and notify server on cached Explain Simpler.

*Closed S3/Quick Wins:* `BUG-017` (non-empty `trace_id` in `SignErrorEnvelope`, PASS), `BUG-019` (`emc_core::AI_DISCLOSURE_TEXT` in `client-export`, PASS), `en.json` `"Ward Sealed!"` typo fix.

### Environment & Verification Gate (`BUG-ENV-01`)

- [ ] **Live Browser E2E & M1 Real-LLM Sign-Off:** Execute `make test-release` in CI with headless Firefox/Chrome (`geckodriver`/`chromedriver`), `trunk` release build, and `make test-real-llm` against the 10-PDF M1 corpus (`0` verbatim violations, `>=90%` faithfulness, `<2%` hallucination flags, `<= $0.35`/50p world, `<150ms` DOM popup, `<2s` 4G TTI, 2D Expedition Map full loop with `--disable-webgl2`).

---

## Re-Review Entry Criteria

Before requesting a new release gate review, engineering must provide a clean green run of:
1. `make clippy` (native + `wasm32-unknown-unknown`, `-D warnings`)
2. `make test-release` (0 `#[ignore]`d S0/S1/env tests, exit `0`)
3. `make test-real-llm` (10-PDF M1 corpus passing all 4 real gates + NFR-11 cost budget)
4. Measured release WASM Brotli size `<= 340 KB` (hard cap `< 420 KB`) and 30-min browser soak with 0 leaked closures/listeners.
