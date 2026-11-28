# E-Minecraft — 100% Rust Backend Architecture & Execution Plan

Version: `1.0.0` · Date: `2026-11-17` · Sources: `PRD.md` v1.0.0, `ERP.html` v1.0.0, `Design.md` v1.0.0

Companion Architecture Deliverables:
- `docs/openapi.yaml` — Validated OpenAPI 3.1.0 specification covering all 24 endpoints and §20 JSON schemas.
- `docs/CONTRACTS.md` — Binding wire contracts, SSE event taxonomy, sign-styled error catalog, gameplay events, and AI disclosure rules.
- `docs/TRACEABILITY-BACKEND.md` — Full FR / NFR / §13 Edge-Case / §17 DoD / `INC-01..33` → Rust module → test traceability matrix.
- `docs/decisions/ADR-001..006.md` — Architectural Decision Records for the Rust stack, PDF/OCR pipeline, embeddings/gates, job queue/streaming, deterministic seeding, and XP/mastery progression.

---

## 1. Context & Architecture Overview

E-Minecraft transforms any uploaded PDF (≤50 MB, ≤300 pages) into a playable ≥100×100×64 voxel world where chapters become biome regions, concepts become mineable Knowledge Ores and Insight Crystals, and every block break, quiz attempt, or earned advancement teaches 100% of the document's substantive content in original, friendly, verified language.

While `PRD.md` §11.1 sketched an illustrative Python/FastAPI/Celery stack, this architecture specifies a **100% first-party Rust backend** (Edition 2021+, stable toolchain) sharing a WASM-compatible `crates/core` crate (`emc-core`) with the Rust/WASM (`Leptos` + `wgpu`) frontend, backed by PostgreSQL 16 + `pgvector`, Redis 7 (`apalis`), S3-compatible object storage (`object_store`), and vendor-agnostic LLM providers with a zero-key deterministic `MockLlm` fixture provider.

### 1.1 Proposed Cargo Monorepo Workspace Tree

```text
.
├── Cargo.toml                          # Workspace root (resolver = "2", edition = "2021")
├── rust-toolchain.toml                 # channel = "stable", targets = ["wasm32-unknown-unknown"]
├── migrations/                         # sqlx checked PostgreSQL + pgvector migrations
│   ├── 202611170001_enable_extensions.sql
│   ├── 202611170002_users_and_auth.sql
│   ├── 202611170003_documents_and_coverage.sql
│   ├── 202611170004_concept_graph_and_kus.sql
│   ├── 202611170005_worlds_and_manifests.sql
│   ├── 202611170006_gameplay_progress_and_mastery.sql
│   └── 202611170007_analytics_and_moderation.sql
├── fixtures/
│   ├── pdfs/
│   │   ├── photosynthesis_50p.pdf      # Canonical 50-page golden-path fixture
│   │   ├── mini_150w.pdf               # <200-word Mini World fixture (FR-301 AC)
│   │   ├── narrative_prose.pdf         # Pure narrative → mind maps skipped (FR-602 AC)
│   │   ├── textbook_96p_42sec.pdf      # 96-page, 42-heading coverage fixture (FR-105 AC)
│   │   └── encrypted_test.pdf          # Password-protected fixture (FR-104)
│   └── llm/
│       └── photosynthesis_ku.json      # Canonical §20.2–20.7 MockLlm deterministic payloads
├── docs/
│   ├── BACKEND-PLAN.md                 # Complete architectural & execution specification
│   ├── openapi.yaml                    # OpenAPI 3.1.0 machine-readable specification
│   ├── CONTRACTS.md                    # Wire contracts, SSE taxonomy, error signs, AI disclosure
│   ├── TRACEABILITY-BACKEND.md         # Full FR/NFR/DoD → module → test traceability matrix
│   └── decisions/
│       ├── ADR-001-rust-backend-stack.md
│       ├── ADR-002-pure-rust-pdf-and-ocr.md
│       ├── ADR-003-embeddings-and-gates.md
│       ├── ADR-004-job-queue-and-streaming-orchestration.md
│       ├── ADR-005-deterministic-worldgen-and-seeding.md
│       └── ADR-006-xp-mastery-and-progression-semantics.md
└── crates/
    ├── core/                           # `emc-core`: WASM-safe domain types, §20 schemas, math, SM-2
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── ids.rs                  # Typed IDs (DocumentId, WorldId, KuId, ConceptNodeId, QuizId, RegionId)
    │       ├── schemas.rs              # Binding §20.2–20.7 JSON contracts + ERP session sync state
    │       ├── theme.rs                # 5 ERP/PRD themes + palette tokens
    │       ├── seed.rs                 # BLAKE3 seed derivation + 8-hex uppercase/lowercase formatting
    │       ├── xp.rs                   # §9.1 XP awards, level curve, ADR-006 "Got it!" semantics
    │       ├── tiers.rs                # §9.2 Pickaxe tiers (Wooden/Stone/Iron/Diamond)
    │       ├── mastery.rs              # FR-803 state machine + SM-2-lite schedule + Clock trait
    │       ├── advancements.rs         # §9.3 22 launch advancements + trigger evaluators
    │       ├── world_math.rs           # §8.1 scaling table, chunk coordinates (16×16×64), slope/A*
    │       ├── gates.rs                # Pure-Rust lexical & Flesch-Kincaid style gate validators
    │       └── error.rs                # Sign-styled ErrorCode taxonomy (§13)
    ├── pdf/                            # `emc-pdf`: Stage 1–3 PDF ingest, decryption, segmentation, OCR
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── ingest.rs               # Size/page validation, SHA-256 + BLAKE3 hashing
    │       ├── decrypt.rs              # In-memory password decryption via `lopdf` (zero persistence)
    │       ├── extract.rs              # `pdf-extract` + `lopdf` structural text & figure/table spans
    │       ├── ocr.rs                  # Feature-flagged P1 pure-Rust OCR via `ocrs` + `rten`
    │       ├── segment.rs              # Stage 3 heading tree, table normalization, ≥40-word filter
    │       └── lang.rs                 # `whatlang` language detection (EN MVP, AR P1, §13 notice)
    ├── worldgen/                       # `emc-worldgen`: Stage 10 deterministic World Architect
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── layout.rs               # Voronoi/grid region polygons, biome mapping, Rune Doors
    │       ├── heightmap.rs            # Deterministic ChaCha20 noise terrain (y ∈ [0, 63], bedrock border)
    │       ├── placement.rs            # 3–5 ores/KU, ≥12-block spacing, ≤40-block path distance
    │       ├── pathfinding.rs          # A* over heightmap validator (max Δy = 1 per step)
    │       ├── structures.rs           # Library hub, landmarks, Beacon plazas, Quiz Chests, Guardian
    │       └── chunks.rs               # 16×16×64 voxel chunk generator & decoration re-roller
    ├── pipeline/                       # `emc-pipeline`: LLM gateway, 4 gates, 11-stage DAG, SSE ticker
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── llm/
    │       │   ├── mod.rs              # `LlmGateway` trait, cost meter, retry/timeout wrapper
    │       │   ├── provider.rs         # OpenAI / Anthropic / Gemini structured JSON providers
    │       │   ├── mock.rs             # Deterministic `MockLlm` returning §20.2 photosynthesis fixtures
    │       │   └── prompts.rs          # Prompts A–F (§7.6) + Faithfulness Judge + Simpler/Librarian
    │       ├── embeddings.rs           # Local `candle` All-MiniLM-L6-v2 (384-d) + remote fallback
    │       ├── gates/
    │       │   ├── coverage.rs         # §7.2 Coverage Gate (`covered / substantive == 1.0`)
    │       │   ├── lexical.rs          # §7.4 Gate 1 (≤6-word run, 0 shared 8-grams, whitelist)
    │       │   ├── meaning.rs          # §7.4 Gate 2 (cosine similarity ≥ 0.72)
    │       │   ├── faithfulness.rs     # §7.4 Gate 3 (entailment judge + analogy label check)
    │       │   ├── style.rs            # §7.4 Gate 4 (Flesch-Kincaid ≤8.0 / ≤5.0, ≤120 words, 2nd person)
    │       │   └── fallback.rs         # Regenerate ×2 → verified-claims deterministic template → QA flag
    │       └── orchestrator.rs         # 11-stage runner, `(pdf_hash, version, stage)` cache, spawn-first SSE
    └── server/                         # `emc-server`: Axum HTTP/SSE API, auth, gameplay, workers
        ├── Cargo.toml
        └── src/
            ├── main.rs
            ├── config.rs
            ├── state.rs
            ├── error.rs                # `AppError` → HTTP status + Minecraft sign-styled JSON body
            ├── auth.rs                 # Guest JWT + Argon2id + OAuth account merge (FR-1001)
            ├── storage.rs              # `object_store` S3/local encrypted blob store + signed URLs
            ├── workers.rs              # Redis-backed `apalis` job queue + bounded semaphore pool
            ├── routes/
            │   ├── documents.rs        # POST /api/documents, GET /events (SSE), DELETE /{id}
            │   ├── worlds.rs           # GET manifest, regions/{rid}, progress, advancements, guardian, export, library
            │   ├── kus.rs              # GET /api/kus/{id}, POST /simplify, GET /mindmap, POST /ask
            │   ├── quizzes.rs          # GET /api/quizzes/{id}, POST /attempts
            │   ├── auth.rs             # POST /api/auth/guest, /merge, DELETE /api/users/me/data
            │   └── analytics.rs        # POST /api/events (batched §15 telemetry)
            └── services/
                ├── gameplay.rs         # Server-authoritative XP, levels, tool upgrades, block-break events
                ├── mastery.rs          # Quiz grading, option shuffling, SM-2-lite transitions
                ├── guardian.rs         # 10-q weighted selection, ≥80% pass, 2-weakest remediation
                └── export.rs           # Markdown/PDF study sheet, SVG/PNG mindmap & certificate (`resvg`)
```

### 1.2 `crates/core` (`emc-core`) — WASM-Safe Shared Domain & §20 Schemas

`crates/core/Cargo.toml` permits only `serde`, `serde_json`, `uuid` (`v4`, `v7`, `js`), `chrono` (`serde`, `wasmbind`), `blake3`, `rand_core`, `rand_chacha`, `thiserror`, and `strum`. Zero `tokio`, `sqlx`, `reqwest`, or OS-network dependencies (`cargo check --target wasm32-unknown-unknown -p emc-core` in CI).

Key binding schema definitions in `crates/core/src/schemas.rs` (incorporating exact PRD §20 compatibility rules):
- **`WorldTheme`:** Enum variants `ClassicOverworld`, `CrystalCavesLabs`, `RuinsAndDesertTemples`, `EnchantedForest` (with `#[serde(alias = "enchanted_forest_science")]` per PRD §20.3), and `FloatingIslands`.
- **`KnowledgeUnitDto` (§20.2):** Required fields match PRD §20.2 (`id`, `document_id`, `node_id`, `title`, `page_span`, `confidence`, `levels`, `analogy`, `example`, `connection_hook`, `claims`, `gate_results`, `quiz_ids`, `mindmap_available`); additive fields (`region_id`, `is_advanced`, `connection_target_ku_id`, `ai_disclosure`) use `#[serde(default)]` on deserialization and are always populated on server responses.
- **`WorldManifest` (§20.3):** Required fields match PRD §20.3 (`world_id`, `document_id`, `seed`, `pipeline_version`, `size`, `theme`, `spawn`, `coverage`, `regions`, `placements`, `validation`); additive fields (`seed_display`, `decoration_nonce`, `mini_world`, `mini_world_notice`) default cleanly when validating raw §20.3 fixtures.
- **`MindMapPayload` (§20.4):** Serializes and deserializes `"available": true | false` as a real JSON boolean (`bool`), never a string literal, using a custom `Serialize`/`Deserialize` implementation over `MindMapPayload::Available { center, nodes, edges, depth }` and `MindMapPayload::Skipped { reason }`.
- **`QuizItemDto` (§20.7):** Omits `correct_index` and `explanations` on `GET /api/quizzes/{id}` and reveals them on `POST /api/quizzes/{id}/attempts`.

---

## 2. Pure-Rust PDF Ingestion & Stage-0 Spike (`crates/pdf`, FR-101–107)

See `docs/decisions/ADR-002-pure-rust-pdf-and-ocr.md` for full rationale.

### 2.1 Stage-0 PDF Spike & Measurable Acceptance Criteria
Executed in `crates/pdf/tests/spike_corpus.rs` against a 5-category benchmark corpus before Stage 4 LLM integration:
1. **Multi-column academic PDF (50 pages):** `pdf-extract` + `lopdf` extracts ≥98% of body words in reading order with `replacement_char_ratio < 0.005` in `<2.5 s` on 1 vCPU.
2. **Textbook with headings, tables, and formulas (96 pages, 42 sections — FR-105 AC):** Stage 3 segmenter identifies all 42 headings via font-size/weight histogram clustering (`font_size >= 1.15 * median_body_size` or numbered heading regex), normalizes tabular cell streams into Markdown pipe tables, preserves math/chemical tokens (`∑, ∫, →, CO₂, H₂O, ATP, NADPH`) for the lexical whitelist, and produces `covered_sections / substantive_sections == 42 / 42 (1.0)`.
3. **Password-protected PDF (FR-104):** `emc_pdf::decrypt::decrypt_in_memory(bytes, SecretString)` decrypts RC4-128 and AES-128/256 PDFs in memory; wrong/missing password returns `PdfError::PasswordRequired` or `PdfError::InvalidPassword` in `<50 ms`; memory buffer is zeroized on drop (`zeroize`).
4. **Scanned / Image-Only PDF & Non-Text Blueprint (§13):** Distinguishes `ScannedOrImageOnly` (triggers P1 `ocrs`/`rten` OCR or P0 honest sign error `SCANNED_PDF_OCR_UNAVAILABLE`) from `LowTextYieldNonText` (sheet music / CAD blueprint → `NON_TEXT_DOCUMENT`).
5. **150-Word Short PDF (FR-301 AC):** Flagged as `MiniWorld { word_count: 150 }`, never rejected, routed to ≥100×100 worldgen with `"Small parchment, small quarry!"`.

### 2.2 Ingestion Pipeline (Stages 1–3) Flow
- **Stage 1 (`emc_pdf::ingest`):** Enforce `<= 50 MiB` (HTTP 413 `DOCUMENT_TOO_LARGE`); verify `%PDF-` header and `lopdf` cross-reference table (HTTP 422 `CORRUPT_OR_INVALID_PDF`); decrypt in-memory if encrypted; enforce `<= 300` pages (HTTP 422 `PAGE_LIMIT_EXCEEDED`); compute `sha256_hex` (duplicate check per `(user_id, sha256_hex)`) and `blake3_seed_u32` (ADR-005). Encrypt raw bytes with AES-256-GCM before uploading to `pdfs/{document_id}.pdf.enc` if `keep_source == true`.
- **Stage 2 (`emc_pdf::extract` + `emc_pdf::ocr` + `emc_pdf::lang`):** Extract positioned glyph runs and image XObject counts; evaluate ADR-002 text-yield rules; optionally rasterize via `hayro` at 150 DPI and run `ocrs` (`rten`) in P1; detect language with `whatlang` (FR-106) and emit SSE `language_confirmation_required` if non-English (and non-Arabic in P1) with confidence `>= 0.75` and `!force_english_teach`.
- **Stage 3 (`emc_pdf::segment`):** Strip repeating headers/footers; segment into `DocumentSection` items (`Substantive` when `word_count >= 40` and not ToC/bibliography, else `Excluded { reason }`). If the entire document has `30 <= word_count < 200`, promote the body span into 1 substantive section (`mini_world = true`).

---

## 3. LLM Gateway, Cost Metering, & Deterministic `MockLlm` (`crates/pipeline::llm`)

- **`LlmGateway` Trait:** Vendor-agnostic async trait supporting `Large` (Stages 4–7), `Mid` (Stages 8–9, Simpler, Librarian), and `Judge` (Gate 3) model tiers with JSON Schema enforcement (`schemars::JsonSchema`), stage-specific timeouts (`10s..25s`), exponential jitter retries (`max_attempts = 3`), and zero-data-retention headers (§11.5).
- **NFR-11 Cost Budget Math (≤ $0.35 per 50-Page World):**
  - Stage 4 Global Read (Large): 22k in / 1.2k out = `$0.067`
  - Stage 5 Concept Graph (Large, chapter-parallel): 20k in / 4.5k out = `$0.095`
  - Stage 6–7 KUs + Paraphrase (Large, batched 5 KUs/call + ~10% regen): 24k in / 9.5k out = `$0.115`
  - Stage 7 Gate 3 Faithfulness Judge (Fast/Judge): 18k in / 3.0k out = `$0.005`
  - Stage 8 Mind Maps (Mid): 12k in / 4.0k out = `$0.004`
  - Stage 9 Quiz Forge (Mid): 15k in / 7.5k out = `$0.007`
  - Stage 10b World Architect Flavor + 22 Advancement Insights (Mid): 6k in / 2.5k out = `$0.003`
  - **Total per 50-page build:** `117,000` input tokens, `32,200` output tokens = **`$0.296` (≤ $0.35 target)**. `CostMeter` enforces a `$0.60` circuit breaker that steps remaining regions down to Mid tier.
- **Deterministic `MockLlm` (`crates/pipeline/src/llm/mock.rs`):** Default in `cargo test` and key-free local dev (`EMC_LLM_PROVIDER=mock`). Emits the exact §20.2–20.7 photosynthesis fixtures (`ku_photosynthesis_light_reactions`, `qz_301`, 7-node mind map) and supports the `[TRIGGER_VERBATIM_BAD]` adversarial test marker.

---

## 4. Verification Gates in Rust (`crates/core::gates` & `crates/pipeline::gates`, §7.2, §7.4)

See `docs/decisions/ADR-003-embeddings-and-gates.md`.

1. **Coverage Gate (`crates/pipeline/src/gates/coverage.rs`, §7.2):** Verifies `substantive_section_ids.difference(&covered_section_ids).is_empty()` (`covered == sections_total`). Missing sections trigger up to 2 targeted Stage 6 retries before deterministic section-KU synthesis.
2. **Gate 1 — Lexical Gate (`crates/core/src/gates.rs`, WASM-safe):** Collapses whitelisted domain terms, proper nouns, and formulas into atomic `__WL_k__` tokens (`INC-17`), then verifies `longest_common_contiguous_word_run <= 6` and `shared_8grams == 0` against all source chunks.
3. **Gate 4 — Style Gate (`crates/core/src/gates.rs`, WASM-safe):** Verifies `word_count <= 120`, second-person engagement, and Flesch-Kincaid grade level (`<= 8.4` for Grade 8, `<= 5.4` for Grade 5 / ELI5).
4. **Gate 2 — Meaning Gate (`crates/pipeline/src/gates/meaning.rs`):** Computes L2-normalized 384-d embeddings in-process via `candle` (`sentence-transformers/all-MiniLM-L6-v2`, <3 ms/KU, $0 cost, or remote fallback via `EMC_EMBEDDING_PROVIDER=remote`) and verifies `cosine_similarity >= 0.72`.
5. **Gate 3 — Faithfulness Gate (`crates/pipeline/src/gates/faithfulness.rs`):** Runs only after CPU gates 1, 4, and 2 pass. Verifies via Fast/Judge LLM that every claim in `ku.claims` is entailed by the cited `page_span` and that `ku.analogy` is explicitly labeled as a comparison.
6. **Regeneration & Deterministic Template Fallback (`crates/pipeline/src/gates/fallback.rs`):** On gate failure, regenerates up to 2 times with the exact `GateFailureReason` injected. If attempt 2 fails, `build_verified_claims_template` synthesizes active-voice SVO sentences from verified claims, re-verifies Gate 1 and Gate 4, and sets `used_template_fallback = true, qa_flagged = true`.

---

## 5. 11-Stage Pipeline Orchestration, Caching, & Two-Phase Spawn-First Streaming (`crates/pipeline::orchestrator`)

See `docs/decisions/ADR-004-job-queue-and-streaming-orchestration.md`.

- **Stage Artifact Cache (§7.7):** Keyed by `(pdf_sha256, pipeline_version, stage_name, partition_key)` in Redis (24h TTL) and Postgres `pipeline_stage_cache`.
- **Two-Phase Spawn-First Streaming (`INC-01` & `INC-02` Resolution):**
  1. Stages 1 → 2 → 3 → 4 → 5 → 6 run across the document (~25–30 s).
  2. **Stage 10a (Deterministic Geometry)** runs immediately after Stage 6 (~150 ms CPU), computing region polygons, heightmap, spawn Library hub, and ore cluster coordinates from the Concept Graph and KU counts.
  3. **Priority Wave 1 (Region `r1` — 4 to 8 KUs):** Runs Stages 7, 8, 9, and 10b for `r1` first (~10–12 s). Once `r1` achieves 100% Gate PASS (`streamed_ready = true`), SSE emits `spawn_ready` (≤45 s p50). Zero unverified text is ever published.
  4. **Priority Wave 2 (Regions `r2..rN`):** Processed concurrently (`buffer_unordered(8)`), emitting `region_ready` as each region passes all gates, followed by Stage 11 final validation and `build_complete`.

---

## 6. Deterministic World Architect (`crates/worldgen`, §7.3, §8)

See `docs/decisions/ADR-005-deterministic-worldgen-and-seeding.md`.

- **Scaling Table (§8.1, FR-301, `INC-28`):** `0..=25 KUs => 100×100×64`; `26..=80 KUs => 128×128×64`; `81..=200 KUs => 192×192×64`; `201..=260 KUs => 256×256×64` (Stage 6 caps/merges KUs at `<= 260`). Outer perimeter and `y = 0` are unbreakable `BorderBedrock`.
- **Regions & Spawn Hub (§8.2, FR-308):** Central `library_hub` at `(side/2, 34, side/2)` with a 20×20 plaza (`y = 33`), Document Title Monument, Coverage Report Board, and radial cobblestone paths to chapter regions (`r1..rK`) gated by `RuneDoor` blocks (`requires_learned_pct: 0` for `r1`, `60` for `r2..rK`).
- **Curriculum Placement & A* Validator (§8.4, FR-304):**
  - Each KU places a cluster of `3..=5` blocks (`KnowledgeOre` or `InsightCrystal` for top-25% advanced KUs in `r2..rK`).
  - Poisson-disk rejection sampling enforces **`>= 12.0` blocks** Euclidean 2D distance between distinct KU cluster centroids and **`<= 40.0` blocks** from the region path.
  - Places 1 landmark per section heading, `max(1, region_kus.len() / 3)` Quiz Chests per region, 1 Beacon Plaza per region, and 1 Knowledge Guardian Shrine in the final region.
  - `crates/worldgen/src/pathfinding.rs` runs 4-neighbor A* search (`|Δy| <= 1`) from `spawn` to every cluster, landmark, Quiz Chest, Beacon plaza, and Guardian Shrine, automatically grading stepped staircases along any blocked segment until `validation.all_reachable == true`.

---

## 7. Server-Authoritative Gameplay Services (`crates/server::services` & `crates/core`, §6.4–6.10, §9)

See `docs/decisions/ADR-006-xp-mastery-and-progression-semantics.md` and `docs/CONTRACTS.md` §6–§8.

- **Cached Teaching Cards & Explain Simpler (FR-205, NFR-04 <150ms, NFR-05 <4s):** `GET /api/kus/{id}` serves from Redis/Postgres inline JSONB in `<15 ms` p95. `POST /api/kus/{id}/simplify` returns cached `"5"`/`"eli5"` levels in `<15 ms` or generates on-demand via Mid LLM + local `candle` Meaning Gate + CPU Lexical/Style gates in `<2.8 s` p95.
- **First-Break Ordinary Block Cards (`INC-13` & `INC-22`):** Breaking a non-ore block type for the first time in a region opens the region's verified Chapter/Landmark Micro-Card (+10 XP, tracked per-region in `taught_block_types`). Breaking a Knowledge Ore tracks `learned_kus` globally per `ku_id` (+10 XP first break, +2 XP re-break up to 5× with `open_popup: false`).
- **Truthful `"Got it! +25 XP"` & Mastery State Machine (`INC-14`, FR-803):** Each KU has a one-time 25 XP pool (`ku_xp_awarded`). Clicking `"Got it! +25 XP"` transitions `Discovered → Learned` and awards +25 XP immediately. Achieving `Mastered` requires 2 correct quiz answers separated by `>= 86,400 s` via the injectable `Clock` trait (`INC-05`) and updates the SM-2-lite schedule (`easiness_factor`, `interval_days`, `next_review_due_at`).
- **All 22 Advancements & Knowledge Guardian (§8.5, §9.3):** Evaluated on every state mutation (full table in `docs/CONTRACTS.md` §7). Guardian selects 10 weakness-weighted questions (excluding `confidence < 0.65` per FR-208); passing (`>= 8/10`) awards +250 XP, Advancement #21 (and #22 if all KUs mastered), gold border, and P0 Certificate export; failing loses 0 XP and opens the 2 weakest KUs for remediation.
- **CRDT Progress Sync & 30-Day Soft Delete (NFR-10, FR-1003, §11.5):** `PUT /api/worlds/{id}/progress` deduplicates `event_id`s and merges state monotonically so offline reconnects and multi-tab sessions never lose progress or double-award XP. `DELETE /api/documents/{id}` supports deleting only the source PDF (`?delete_world=false`) or 30-day soft-delete with `/restore` (`?delete_world=true`).

---

## 8. API Surface Summary

All 24 endpoints (25 HTTP operations) are formally specified in `docs/openapi.yaml` and `docs/CONTRACTS.md`:
1. `POST /api/documents` (upload PDF)
2. `GET /api/documents/{id}/events` (SSE stream)
3. `DELETE /api/documents/{id}` (source delete or 30d world soft-delete)
4. `POST /api/documents/{id}/restore` (undo soft-delete)
5. `POST /api/documents/{id}/retry` (resume failed build / rebuild)
6. `GET /api/worlds` (World Library shelf)
7. `PATCH /api/worlds/{id}` (rename, theme override, decoration re-roll)
8. `GET /api/worlds/{id}/manifest` (`WorldManifest` §20.3)
9. `GET /api/worlds/{id}/regions/{rid}` (RLE chunks + region KUs)
10. `GET /api/worlds/{id}/progress` & `PUT /api/worlds/{id}/progress` (save sync)
11. `GET /api/worlds/{id}/advancements` (22 advancements + insights)
12. `POST /api/worlds/{id}/guardian` (start / submit 10-q challenge)
13. `POST /api/worlds/{id}/export` (certificate, study sheet MD/PDF, mindmap PNG/JSON)
14. `GET /api/worlds/{id}/reviews/due` (SM-2-lite Beacon queue)
15. `GET /api/kus/{id}` (`KnowledgeUnitDto` §20.2)
16. `POST /api/kus/{id}/simplify` (`8 → 5 → eli5`)
17. `GET /api/kus/{id}/mindmap` (`MindMapPayload` §20.4)
18. `POST /api/kus/{id}/ask` (P1 Librarian grounded Q&A)
19. `GET /api/quizzes/{id}` & `POST /api/quizzes/{id}/attempts` (§20.7)
20. `POST /api/auth/guest` & `POST /api/auth/merge` (FR-1001)
21. `DELETE /api/users/me/data` (30-day Delete-My-Data)
22. `POST /api/events` (batched §15 analytics)

---

## 9. Complete PostgreSQL 16 + `pgvector` DDL (`migrations/202611170001..0007.sql`)

Resolves `INC-25` (schema alignment with §20) and `INC-26` (composite `(user_id, world_id)` scoping keys on player progression tables).

```sql
-- 202611170001_enable_extensions.sql
CREATE EXTENSION IF NOT EXISTS "pgcrypto";
CREATE EXTENSION IF NOT EXISTS "vector";

-- 202611170002_users_and_auth.sql
CREATE TABLE users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    auth_kind           TEXT NOT NULL CHECK (auth_kind IN ('guest', 'email', 'oauth_google', 'oauth_apple', 'oauth_microsoft')),
    device_fingerprint  TEXT,
    email               TEXT UNIQUE,
    password_argon2     TEXT,
    oauth_subject       TEXT UNIQUE,
    plan                TEXT NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'scholar', 'teacher')),
    age_bracket         TEXT CHECK (age_bracket IN ('under_13', '13_to_17', 'adult')),
    guardian_consent_at TIMESTAMPTZ,
    settings            JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);

-- 202611170003_documents_and_coverage.sql
CREATE TABLE documents (
    id                  TEXT PRIMARY KEY,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    sha256_hex          CHAR(64) NOT NULL,
    blake3_seed_u32     BIGINT NOT NULL,
    byte_size           BIGINT NOT NULL CHECK (byte_size <= 52428800),
    page_count          INTEGER NOT NULL CHECK (page_count BETWEEN 1 AND 300),
    word_count          INTEGER NOT NULL DEFAULT 0,
    mini_world          BOOLEAN NOT NULL DEFAULT FALSE,
    language            TEXT NOT NULL DEFAULT 'en',
    status              TEXT NOT NULL CHECK (status IN ('uploaded', 'extracting', 'awaiting_lang_confirm', 'building_spawn', 'streaming_regions', 'ready', 'failed', 'deleted')),
    storage_key         TEXT,
    encryption_nonce    BYTEA,
    keep_source         BOOLEAN NOT NULL DEFAULT TRUE,
    rights_attested_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    moderation_verdict  TEXT NOT NULL DEFAULT 'pass' CHECK (moderation_verdict IN ('pass', 'cautious_educational', 'blocked')),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);
CREATE INDEX idx_documents_user_hash ON documents(user_id, sha256_hex) WHERE deleted_at IS NULL;

CREATE TABLE document_sections (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    chapter_ref         TEXT NOT NULL,
    heading_ref         TEXT NOT NULL,
    heading_title       TEXT,
    page_start          INTEGER NOT NULL,
    page_end            INTEGER NOT NULL,
    word_count          INTEGER NOT NULL,
    is_substantive      BOOLEAN NOT NULL,
    exclusion_reason    TEXT CHECK (exclusion_reason IN ('cover_or_title_page', 'blank_page', 'bibliography_or_references', 'table_of_contents')),
    cleaned_text        TEXT NOT NULL,
    embedding           vector(384)
);
CREATE INDEX idx_doc_sections_doc ON document_sections(document_id);
CREATE INDEX idx_doc_sections_vec ON document_sections USING hnsw (embedding vector_ip_ops);

CREATE TABLE coverage_reports (
    document_id         TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    pages_total         INTEGER NOT NULL,
    sections_total      INTEGER NOT NULL,
    covered             INTEGER NOT NULL,
    exclusions          JSONB NOT NULL DEFAULT '[]'::jsonb,
    banner_text         TEXT NOT NULL,
    verified_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_full_coverage CHECK (covered = sections_total)
);

-- 202611170004_concept_graph_and_kus.sql
CREATE TABLE concept_nodes (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    section_id          TEXT NOT NULL REFERENCES document_sections(id) ON DELETE CASCADE,
    label               TEXT NOT NULL,
    node_type           TEXT NOT NULL CHECK (node_type IN ('concept', 'term', 'process', 'formula', 'figure', 'example')),
    page_span           INT4RANGE NOT NULL,
    confidence          REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0)
);

CREATE TABLE concept_edges (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    from_node_id        TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    to_node_id          TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    edge_type           TEXT NOT NULL CHECK (edge_type IN ('is_a', 'part_of', 'causes', 'depends_on', 'contrasts', 'sequence')),
    label               TEXT NOT NULL,
    confidence          REAL NOT NULL DEFAULT 1.0
);

CREATE TABLE knowledge_units (
    id                      TEXT PRIMARY KEY,
    document_id             TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    node_id                 TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    region_id               TEXT NOT NULL,
    title                   TEXT NOT NULL,
    page_start              INTEGER NOT NULL,
    page_end                INTEGER NOT NULL,
    is_advanced             BOOLEAN NOT NULL DEFAULT FALSE,
    body_levels             JSONB NOT NULL,
    analogy                 TEXT NOT NULL,
    example                 TEXT NOT NULL,
    connection_hook         TEXT NOT NULL,
    connection_target_ku_id TEXT,
    claims                  JSONB NOT NULL,
    confidence              REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0),
    gate_results            JSONB NOT NULL,
    mindmap_available       BOOLEAN NOT NULL DEFAULT FALSE,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_kus_doc_region ON knowledge_units(document_id, region_id);

CREATE TABLE gate_results (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ku_id                   TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    reading_level           TEXT NOT NULL CHECK (reading_level IN ('8', '5', 'eli5')),
    attempt_number          SMALLINT NOT NULL,
    lexical_verdict         TEXT NOT NULL CHECK (lexical_verdict IN ('pass', 'fail')),
    longest_common_run      SMALLINT NOT NULL,
    shared_8grams           SMALLINT NOT NULL,
    meaning_sim             REAL NOT NULL,
    faithfulness_verdict    TEXT NOT NULL CHECK (faithfulness_verdict IN ('pass', 'fail')),
    unsupported_claims      JSONB NOT NULL DEFAULT '[]'::jsonb,
    reading_grade           REAL NOT NULL,
    word_count              SMALLINT NOT NULL,
    used_template_fallback  BOOLEAN NOT NULL DEFAULT FALSE,
    qa_flagged              BOOLEAN NOT NULL DEFAULT FALSE,
    evaluated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE mindmaps (
    ku_id               TEXT PRIMARY KEY REFERENCES knowledge_units(id) ON DELETE CASCADE,
    available           BOOLEAN NOT NULL,
    skip_reason         TEXT CHECK (skip_reason IN ('fewer_than_3_related_concepts', 'purely_linear_content', 'single_isolated_fact', 'low_extraction_confidence')),
    graph_json          JSONB
);

-- 202611170005_worlds_and_manifests.sql
CREATE TABLE worlds (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    seed_hex            CHAR(8) NOT NULL,
    decoration_nonce    INTEGER NOT NULL DEFAULT 0,
    size_x              INTEGER NOT NULL CHECK (size_x BETWEEN 100 AND 256),
    size_z              INTEGER NOT NULL CHECK (size_z BETWEEN 100 AND 256),
    size_y              INTEGER NOT NULL DEFAULT 64 CHECK (size_y = 64),
    theme               TEXT NOT NULL,
    manifest_key        TEXT NOT NULL,
    manifest_json       JSONB NOT NULL,
    pipeline_version    TEXT NOT NULL DEFAULT '1.0.0',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_played_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);

CREATE TABLE pipeline_stage_cache (
    pdf_sha256          CHAR(64) NOT NULL,
    pipeline_version    TEXT NOT NULL,
    stage_name          TEXT NOT NULL,
    partition_key       TEXT NOT NULL,
    payload_json        JSONB NOT NULL,
    cost_microdollars   BIGINT NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (pdf_sha256, pipeline_version, stage_name, partition_key)
);

-- 202611170006_gameplay_progress_and_mastery.sql
CREATE TABLE player_progress (
    user_id                     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id                    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    revision                    BIGINT NOT NULL DEFAULT 1,
    position                    REAL[3] NOT NULL DEFAULT '{64.0, 34.0, 64.0}',
    yaw_pitch                   REAL[2] NOT NULL DEFAULT '{0.0, 0.0}',
    hotbar                      JSONB NOT NULL DEFAULT '["wooden_pickaxe",null,null,null,null,null,"codex_book","compass",null]'::jsonb,
    placed_blocks               JSONB NOT NULL DEFAULT '[]'::jsonb,
    tool_tier                   TEXT NOT NULL DEFAULT 'wooden' CHECK (tool_tier IN ('wooden', 'stone', 'iron', 'diamond')),
    total_xp                    INTEGER NOT NULL DEFAULT 0 CHECK (total_xp >= 0),
    level                       INTEGER NOT NULL DEFAULT 1 CHECK (level >= 1),
    xp_in_level                 INTEGER NOT NULL DEFAULT 0 CHECK (xp_in_level >= 0),
    simpler_used_count          INTEGER NOT NULL DEFAULT 0,
    mindmaps_viewed_count       INTEGER NOT NULL DEFAULT 0,
    consecutive_quiz_correct    INTEGER NOT NULL DEFAULT 0,
    total_blocks_broken         INTEGER NOT NULL DEFAULT 0,
    insight_crystals_broken     INTEGER NOT NULL DEFAULT 0,
    beacons_placed              INTEGER NOT NULL DEFAULT 0,
    guardian_passed             BOOLEAN NOT NULL DEFAULT FALSE,
    free_roam                   BOOLEAN NOT NULL DEFAULT FALSE,
    unlocked_regions            JSONB NOT NULL DEFAULT '["r1"]'::jsonb,
    visited_regions             JSONB NOT NULL DEFAULT '["r1"]'::jsonb,
    taught_block_types          JSONB NOT NULL DEFAULT '{}'::jsonb,
    processed_event_ids         JSONB NOT NULL DEFAULT '[]'::jsonb,
    settings                    JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, world_id)
);

CREATE TABLE learned_kus (
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    ku_id               TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    state               TEXT NOT NULL CHECK (state IN ('discovered', 'learned', 'mastered')),
    ku_xp_awarded       SMALLINT NOT NULL DEFAULT 0 CHECK (ku_xp_awarded BETWEEN 0 AND 25),
    rebreak_count       SMALLINT NOT NULL DEFAULT 0,
    had_missed_quiz     BOOLEAN NOT NULL DEFAULT FALSE,
    last_active_tab     TEXT NOT NULL DEFAULT 'learn' CHECK (last_active_tab IN ('learn', 'mindmap', 'quiz')),
    discovered_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    learned_at          TIMESTAMPTZ,
    mastered_at         TIMESTAMPTZ,
    mastery_schedule    JSONB NOT NULL DEFAULT '{"correct_streak":0,"easiness_factor":2.5,"interval_days":0.0,"last_correct_at":null,"next_review_due_at":null}'::jsonb,
    PRIMARY KEY (user_id, world_id, ku_id)
);

CREATE TABLE advancements_earned (
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    advancement_id      SMALLINT NOT NULL CHECK (advancement_id BETWEEN 1 AND 22),
    earned_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    insight_ku_ref      TEXT REFERENCES knowledge_units(id) ON DELETE SET NULL,
    insight_text        TEXT NOT NULL,
    PRIMARY KEY (user_id, world_id, advancement_id)
);

CREATE TABLE quiz_items (
    id                  TEXT PRIMARY KEY,
    ku_id               TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    difficulty_mode     TEXT NOT NULL DEFAULT 'scholar' CHECK (difficulty_mode IN ('apprentice', 'scholar', 'expert')),
    payload             JSONB NOT NULL
);

CREATE TABLE quiz_attempts (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    quiz_id             TEXT NOT NULL,
    ku_id               TEXT REFERENCES knowledge_units(id) ON DELETE CASCADE,
    attempt_nonce       UUID NOT NULL UNIQUE,
    answers             JSONB NOT NULL,
    score_pct           SMALLINT NOT NULL CHECK (score_pct BETWEEN 0 AND 100),
    xp_awarded          SMALLINT NOT NULL DEFAULT 0,
    feedback            JSONB NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 202611170007_analytics_and_moderation.sql
CREATE TABLE analytics_events (
    id                  BIGSERIAL PRIMARY KEY,
    event_name          TEXT NOT NULL,
    user_id             UUID REFERENCES users(id) ON DELETE SET NULL,
    world_id            TEXT,
    document_id         TEXT,
    properties          JSONB NOT NULL DEFAULT '{}'::jsonb,
    occurred_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_analytics_name_time ON analytics_events(event_name, occurred_at);
```

---

## 10. Security, Privacy, Rate Limits, & Compliance (§11.5, §14)

- **Encryption:** TLS 1.3 (`rustls`) + HSTS in transit; application-layer AES-256-GCM encryption for stored PDFs (`aes-gcm`, random 96-bit nonce, KEK-wrapped DEK); 300-second presigned S3 GET URLs for exports.
- **Zero Retention & Redaction:** Provider zero-retention headers on all LLM calls; `tracing` redaction filter strips `cleaned_text`, `source_chunks`, `user_prompt`, and `password`.
- **Stage 3 Moderation Filter:** Fast deterministic check + moderation classifier distinguishing `blocked` (HTTP 422 `CONTENT_POLICY_REFUSAL`, immediate byte deletion) from `cautious_educational` (objective educational tone note passed to Prompts A–F).
- **Rate Limits (`tower_governor` + Redis):** Uploads `5/hr` Free (`20/hr` Scholar); Explain Simpler `30/min`; Ask the Librarian `10/min` (strictly refusing off-topic prompts with `"That's outside this book, traveler"`, FR-904).
- **COPPA / GDPR-K / FERPA:** Zero PII in guest mode; `age_bracket == "under_13"` requires `guardian_consent_token` on `/api/auth/merge`. Mandatory `AI_DISCLOSURE_TEXT` on all teaching payloads and exports.

---

## 11. Testing Strategy, Milestones (M0–M3), & Top-5 Risk Register

### 11.1 Verification Suites
1. **Gate Unit & Adversarial Suite (`crates/core/tests/gates_test.rs`, `crates/pipeline/tests/gates_test.rs`):** Asserts §20.5 BAD verbatim copy fails `verify_lexical_gate` (`longest_run: 19`), §20.5 GOOD copy passes all 4 gates (`longest_common_run <= 3`, `reading_grade == 7.6 <= 8.0`, `cosine >= 0.80`, faithfulness entailed), and `[TRIGGER_VERBATIM_BAD]` triggers 2 regenerations followed by `build_verified_claims_template`.
2. **`proptest` World Architect Suite (`crates/worldgen/tests/proptest_worldgen.rs`):** 500 cases over `seed_u32`, `ku_count in 1..=260`, `chapter_count in 1..=24`, and `decoration_nonce` asserting size bands (`>= 100×100`), 100% KU placement (`3..=5` blocks/cluster), `>= 12.0` block spacing, `<= 40.0` path distance, A* foot reachability (`all_reachable == true`), and byte-identical JSON manifests across runs.
3. **End-to-End Golden Path (`crates/server/tests/golden_path.rs`):** Tests `photosynthesis_50p.pdf`, `mini_150w.pdf`, `narrative_prose.pdf`, and `textbook_96p_42sec.pdf` through upload, SSE `spawn_ready`, block break, 5× re-break, `"Got it! +25 XP"`, Simpler, quiz attempt, virtual `Clock` +86,401s mastery, Rune Door unlock, Wooden → Stone → Iron → Diamond pickaxe upgrades, Guardian fail remediation (2 weakest KUs), and Guardian pass (+250 XP, Advancements #21 & #22, Certificate export).
4. **NFR-13 Load Suite (`crates/server/tests/load_100_builds.rs`):** 100 simultaneous 50-page builds with `DelayedMockLlm` asserting 0 panics, `spawn_ready` p50 `<= 60 s` / p95 `<= 150 s`, full build p95 `<= 300 s`, and worker RSS `< 3.5 GB`.

### 11.2 Milestones (M0–M3 Aligned to §16)

| Milestone | Window | Deliverables & Exit Criteria |
|---|---|---|
| **M0 — Spike** | Weeks 1–2 | Workspace scaffold; Stage-0 PDF Spike on 5-PDF corpus (≥98% text yield); `MockLlm`; photosynthesis golden path (`POST /documents` → `WorldManifest` → `GET /kus/{id}`); `cargo check --target wasm32-unknown-unknown -p emc-core` passes. |
| **M1 — MVP** | Weeks 3–8 | Full 11-stage pipeline with real LLM providers; all 5 Rust gates + `candle` local embeddings + template fallback; Two-Phase Spawn-First SSE streaming; all 16 P0 API routes + Library/Auth; all 22 advancements + Guardian + Certificate export; all 20 §17 DoD checks pass with 0 gate escapes. |
| **M2 — Beta** | Weeks 9–12 | Feature-flagged P1 modules: pure-Rust OCR (`ocrs`/`rten`), Ask the Librarian (`pgvector` HNSW), Beacons of Recall SM-2-lite review queue, Study Sheet & Atlas PNG exports (`resvg`), Arabic (`ar`) RTL support; NFR-13 100-build load test passes. |
| **M3 — Launch** | Weeks 13–16 | Security & privacy audit; 30-day soft-delete purge worker; OpenTelemetry dashboards & cost circuit breakers; P2 interface stubs (`FR-1004`, `FR-1301`). |

### 11.3 Top-5 Technical Risks & Concrete Mitigations

| Rank | Risk | Likelihood / Impact | Concrete Rust Mitigation |
|---|---|---|---|
| **1** | Pure-Rust `pdf-extract` struggles on multi-column layouts or custom CID fonts without `ToUnicode` maps | Medium / High | Stage-0 Spike measures `replacement_char_ratio` on day 3; `lopdf` X/Y bounding-box clustering sorts two-column blocks; pages with `replacement_char_ratio > 0.15` route to `hayro` rasterization + `ocrs` OCR fallback (ADR-002). |
| **2** | Structured-output JSON truncation or schema drift on large chapters (Stages 5–7) | Medium / High | Micro-batch Stages 5–7 (`<= 5` KUs/call, `max_tokens = 4096`), enforce strict provider `json_schema` derived from `schemars::JsonSchema`, retry ×2, and fall back to deterministic verified-claims template. |
| **3** | Per-world LLM cost exceeds NFR-11 ($0.35 / 50p PDF) due to gate regenerations | Medium / Medium | Run free CPU gates (Lexical, Style, local `candle` Meaning) before calling the network Faithfulness judge; use Mid/Fast tiers for Stages 8–10b & Gate 3; enforce `$0.60` `CostMeter` circuit breaker and `(pdf_sha256, version, stage)` cache. |
| **4** | Pure-Rust OCR (`ocrs` + `rten`) CPU contention during NFR-13 (100 concurrent builds) | Medium / Medium | Isolate all CPU-bound PDF/OCR/embedding/A* work inside `tokio::task::spawn_blocking` gated by `cpu_heavy_semaphore` (`permits = num_cpus`) so async SSE and gameplay HTTP routes stay `<15 ms` (ADR-004). |
| **5** | False-positive Lexical Gate rejections on formula-heavy or terminology-dense STEM PDFs | Medium / Medium | Collapse whitelisted domain terms, proper nouns, and formulas into single atomic tokens (`__WL_k__`) before evaluating the ≤6-word run and 8-gram checks (`INC-17`, ADR-003). |
