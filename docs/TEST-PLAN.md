# E-Minecraft Master QA Test Plan (`docs/TEST-PLAN.md`)

**Owner:** QA Architect  
**Reference Specs:** `PRD.md` (§6–§20), `Design.md` (§2–§16), `docs/CONTRACTS.md`, `docs/openapi.yaml`, `docs/BACKEND-PLAN.md`, `docs/FRONTEND-PLAN.md`, `docs/decisions/ADR-001..006.md`, `ADR-F01..F05.md`  
**Execution Mode:** Deterministic `MockLlm` (`EMC_LLM_PROVIDER=mock`, key-free, CI-safe) for Tiers 1–3; opt-in Real-LLM provider suite (`make test-real-llm`) for Suite 12 content quality.

---

## 1. QA Philosophy & Hard Constraints

1. **Executable Evidence Only:** A requirement is "tested" ONLY when a named, runnable Rust test asserts its Acceptance Criterion (AC). README claims and prior PASS reports are ignored.
2. **100% Pure Rust Test Suites:** All tests are written in Rust (`cargo test`, `proptest`, `fantoccini`, `resvg`/`tiny-skia`/`png`, `lopdf`, `tower`/`axum`). Zero hand-written JavaScript or TypeScript in product crates (verified by `s14_no_handwritten_js_or_ts_in_product_crates`).
3. **Requirement-ID Naming:** Every QA test carries its FR/NFR/Design/DoD ID in its function name (e.g., `fr402_no_popup_spam_rebreak_5x_opens_exactly_1_popup`, `nfr04_popup_open_under_150ms`).
4. **Never Weaken a Test:** Failing tests caused by real product defects remain strict and unweakened. No `#[ignore]` is allowed without a linked `BUG-XXX` ID in [`docs/BUGS.md`](BUGS.md).
   - `make test` runs all non-ignored regression tests (must exit `0` on PRs).
   - `make test-bugs` runs ONLY the bug-proving tests (`-- --ignored`), proving each logged defect still reproduces until fixed.
   - `make test-release` runs `-- --include-ignored`, acting as a hard §17 release gate that FAILS until all `S0`/`S1`/`S2` defects and env-gated browser tests pass.
5. **Negative-Control Rule:** Critical invariant tests are mutation-tested by deliberately breaking the product implementation, confirming the test FAILS, restoring the code, and confirming PASS (recorded in §4 below).
6. **Untested != Passing:** Any check requiring tools unavailable in the local offline sandbox (`geckodriver`/`chromedriver`/`trunk` -> `BUG-ENV-01`, real HTTP LLM -> `BUG-018`) is reported honestly as `FAIL (ENV-GATED)` or `FAIL (BLOCKED)`, never as PASS.

---

## 2. Committed Fixture Corpus (`fixtures/pdfs/`)

All 24 deterministic fixtures are generated purely in Rust (`crates/pdf/src/fixtures.rs`, `crates/pdf/src/bin/gen_fixtures.rs` via `lopdf`) and committed under `fixtures/pdfs/` with deterministic SHA-256 seeds recorded in `fixtures/pdfs/SEEDS.txt`. Regenerate with `cargo run -p emc-pdf --bin gen-fixtures`.

| Fixture File | Pages / Structure | Purpose & Requirements Covered |
|---|---|---|
| `fixtures/pdfs/photosynthesis_50p.pdf` | 50 pages / 16 sections | Core baseline fixture, deterministic seed, `emc-demo` golden run |
| `fixtures/pdfs/golden_50p_42sec.pdf` | 50 pages / 42 substantive sections | Golden path, Coverage Gate 100% (`FR-105`), `NFR-01`/`NFR-02`, 42-KU scaling band |
| `fixtures/pdfs/textbook_96p_42sec.pdf` | 96 pages / 42 substantive sections | §17 DoD-01/02 dense coverage item, ticker accuracy (`42/42 sections covered`) |
| `fixtures/pdfs/mini_150w.pdf` | 1 page / ~150 words | Mini World `>= 100x100` (`FR-301` AC), friendly notice (`§13 Row 1`) |
| `fixtures/pdfs/narrative_prose.pdf` | Linear narrative prose | Mind-map skip `{available: false, reason}` (`FR-602`/`FR-603` AC) |
| `fixtures/pdfs/rich_science.pdf` | Structured science chapters | Mind maps generated (`5–12` nodes, depth `<= 3`, `FR-601`) |
| `fixtures/pdfs/math_table_figure.pdf` | Equations (`6CO2 + 6H2O -> C6H12O6 + 6O2`), tables, figure captions | Lexical whitelist (`§7.4`), plinths/tables (`FR-206`), redrawn figures (`FR-207`) |
| `fixtures/pdfs/scanned_image_only.pdf` | Image-only PDF (zero text stream) | OCR fallback path + honest failure (`FR-103`, `§13 Row 3`) |
| `fixtures/pdfs/encrypted_test.pdf` | Real PDF 1.4 `/Encrypt` dictionary | Password prompt, wrong-password rejection, never persisted (`FR-104`, `§13 Row 4`, `BUG-008`) |
| `fixtures/pdfs/corrupt.pdf` | Truncated/malformed PDF header | Friendly Sign error envelope (`FR-104`, `§13 Row 5`) |
| `fixtures/pdfs/not_a_pdf.txt` | Plain text with `.txt` | Non-PDF rejection (`FR-101`, `§13 Row 5`) |
| `fixtures/pdfs/over_300_pages.pdf` | 305 pages | Hard `> 300` page limit message, never silent truncation (`FR-101`, `§13 Row 2`) |
| `fixtures/pdfs/non_english_es.pdf` | Spanish biology textbook | Language detection + English confirmation flow (`FR-106`, `§13 Row 9`, `BUG-010`) |
| `fixtures/pdfs/non_text_blueprint.pdf` | Vector drawing / CAD only | Honest no-extractable-text failure (`FR-103`, `§13 Row 3`) |
| `fixtures/pdfs/m1_corpus/01..10_*.pdf` | 10 diverse domains (Biology, Physics, History, CS, Economics, Chemistry, Civics, Literature, Geography, Statistics) | M1 Gate sampling (`0` verbatim, `>= 90%` faithfulness, `< 2%` hallucination flags, Suite 12) |
| Duplicate byte uploads (in-memory) | Identical SHA-256 bytes uploaded twice | Hash dedupe + byte-identical world manifest (`FR-102`, `FR-303`) |
| `> 50 MB` payload (in-memory) | 51 MB byte buffer | Hard `413` limit message, never silent truncation (`FR-101`, `§11.5`) |

Verified by `emc-pdf::qa_pdf_corpus::fr101_fr105_committed_fixture_corpus_all_present_and_parse_as_expected`.

---

## 3. The 14 Required QA Test Suites

| # | Suite | Test File(s) | Crate | Command | Status / Notes |
|---|---|---|---|---|---|
| 1 | **Unit (Core)** | `crates/core/tests/qa_core_unit.rs` + lib tests | `emc-core` | `cargo test -p emc-core --test qa_core_unit` | **16/16 PASS** — XP economy §9.1 (wrong never deducts, rebreak `+2` cap 5), `100*n` level curve, tool tiers (`Iron=15 learned`, `Diamond=30 mastered`), SM-2-lite 24h injected clock, seed derivation, §20 serde round-trips, all 10 advancements, 60% Rune Door gate |
| 2 | **Quality Gates** | `crates/pipeline/tests/qa_gates.rs` | `emc-pipeline` | `cargo test -p emc-pipeline --test qa_gates` | **11 PASS, 4 BUG-FAIL** (`BUG-001`, `BUG-002`, `BUG-003`) — §20.5 BAD verbatim fails, GOOD passes, whitelisted formulas pass, 7-word vs 6-word boundary, cosine `<0.72` fails, unsupported claim fails, `>120` words fails, regenerate x2 -> template -> QA flag persisted, Coverage Gate 100%, Mind Map rich vs narrative skip |
| 3 | **Property (Worldgen)** | `crates/worldgen/tests/qa_proptest_worldgen.rs` | `emc-worldgen` | `cargo test -p emc-worldgen --test qa_proptest_worldgen` | **4 PASS, 1 BUG-FAIL** (`BUG-004`) — `proptest` across KU counts `1..260`: size `>=100x100`, scaling table §8.1, all KUs placed, A* reachability, `>=12` spacing, `1 chest/3 KUs`, byte-identical manifest on identical bytes, decoration re-roll preserves placements |
| 4 | **API & Schema Contracts** | `crates/server/tests/qa_contracts.rs` | `emc-server` | `cargo test -p emc-server --test qa_contracts` | **3 PASS, 2 BUG-FAIL** (`BUG-009`, `BUG-017`) — OpenAPI path parity, SSE event taxonomy & `Last-Event-ID` replay, `401/403/404/409/422` Sign envelopes, `{available:false, reason}`, quiz `correct_index` stripping, AI disclosure, native/wasm serde parity |
| 5 | **Integration (Golden + Edge Cases)** | `crates/server/tests/qa_integration_golden.rs`, `crates/server/tests/integration_golden.rs`, `crates/pdf/tests/qa_pdf_corpus.rs` | `emc-server`, `emc-pdf` | `cargo test -p emc-server --test qa_integration_golden` | **5 PASS, 3 BUG-FAIL** (`BUG-007`, `BUG-008`, `BUG-010`) — 50p/42sec, 96p/42sec, 150w Mini World, spawn `<=60s`, ore break -> popup -> quiz -> advancement -> 60% gate -> Iron -> save/reload -> Guardian fail-teaches-2 / pass-certificate, free-roam, Codex tab memory, all upload edge cases |
| 6 | **Browser E2E & Client State** | `crates/client-app/tests/qa_client_state.rs`, `crates/client-app/tests/qa_e2e_browser.rs`, `crates/client-app/tests/e2e_fantoccini.rs` | `emc-client` | `cargo test -p emc-client --test qa_client_state` (fast); `EMC_WEBDRIVER_URL=... cargo test -p emc-client --test qa_e2e_browser -- --ignored` (CI) | **4 PASS, 2 BUG-FAIL** (`BUG-015`, `BUG-020`), **3 ENV-GATED** (`BUG-ENV-01`) — FR-402 rebreak x5 = 1 popup, §13 keys never stick, toast queue max 3 / 5s, responsive breakpoints; WebDriver suite covers `<150ms` popup, hidden Mind Map tab, Codex reopen, mute, offline banner+reconcile, crash/refresh `<=10s`, no-WebGL2 2D Expedition Map |
| 7 | **Design Fidelity** | `crates/client-app/tests/qa_design_fidelity.rs` + WebDriver computed-style checks in `qa_e2e_browser.rs` | `emc-client` | `cargo test -p emc-client --test qa_design_fidelity` | **6 PASS, 3 BUG-FAIL** (`BUG-012`, `BUG-013`, `BUG-014`) — `border-radius: 0`, `2px` outlines, popup `640x480` / `48px` header / `32x32` icon, toast `320x64`, mute top-right, styled scrollbars, WCAG contrast pairs, 8 CB patterns on deterministic 16x16 atlas, reduced-motion instant, Atkinson + UI scale 100–150%, SVG->PNG pixel-diff baseline (`resvg` + `png`) |
| 8 | **Accessibility** | `crates/client-app/tests/qa_accessibility.rs` + keyboard loop in `qa_e2e_browser.rs` | `emc-client` | `cargo test -p emc-client --test qa_accessibility` | **4/4 PASS** (static/unit) + WebDriver keyboard loop (`BUG-ENV-01`) — full §20.6 keymap, Esc never blocked, focus trap attributes, sound captions pulse per audio cue, WCAG 2.1 AA contrast ratios |
| 9 | **Performance & Load** | `crates/client-engine/tests/qa_perf_bench.rs`, `crates/server/tests/qa_perf_load.rs` | `emc-engine`, `emc-server` | `cargo test -p emc-engine --test qa_perf_bench -- --nocapture` & `cargo test -p emc-server --test qa_perf_load -- --nocapture` | **4/4 PASS** (CPU/server) + `BUG-015` (WASM size) + `BUG-ENV-01` (4G TTI/iGPU live FPS). Measured: lexical+style gate `p95=0.190ms`; greedy mesh `p50=5.82ms / p95=8.38ms`; sim+cull frame `p50=0.010ms / p95=0.015ms (<16.6ms)`; `GET /api/kus/:id p95=0.358ms (<150ms)`; `POST /simplify p95=0.557ms (<4000ms)`; 100 concurrent builds `spawn p50=204ms / p95=222ms`, `full p95=243ms` (`NFR-13`) |
| 10 | **Soak & Leak Audit** | `crates/client-engine/tests/soak_test.rs`, `crates/client-app/tests/qa_soak_leaks.rs` | `emc-engine`, `emc-client` | `cargo test -p emc-engine --test soak_test` & `cargo test -p emc-client --test qa_soak_leaks` | **1 PASS** (108,000-frame / 30-min simulation soak), **1 BUG-FAIL** (`BUG-016`: 4 `.forget()` leaks in `idb.rs` & `session.rs`) |
| 11 | **Security & Privacy** | `crates/server/tests/qa_security_privacy.rs` | `emc-server` | `cargo test -p emc-server --test qa_security_privacy` | **6 PASS, 3 BUG-FAIL** (`BUG-005`, `BUG-006`, `BUG-011`) — `>50 MB` upload rejected (`413`), PDF password never persisted, guest token scoping/merge + COPPA under-13 gate, rate limits (`429` + `Retry-After`), delete-my-data 30-day purge, log redaction strips document text |
| 12 | **Content Quality (M1 / Real LLM)** | `crates/pipeline/tests/qa_content_quality.rs` | `emc-pipeline` | `cargo test -p emc-pipeline --test qa_content_quality` (`make test-real-llm` for real provider) | **1 PASS** (10-PDF M1 mock corpus: 0 verbatim, 100% gates), **1 BLOCKED** (`BUG-018`: no real HTTP LLM provider implemented) |
| 13 | **Cross-Browser / Device** | `crates/client-app/tests/qa_e2e_browser.rs`, `qa_client_state.rs::nfr08_*` | `emc-client` | CI matrix (Chrome/Edge/Firefox/Safari + Desktop/Tablet + WebGL2/No-WebGL2) | Responsive CSS/state verified (**PASS**); live cross-browser execution **ENV-GATED** (`BUG-ENV-01`) |
| 14 | **Art, IP & Disclosure Audit** | `crates/client-app/tests/qa_art_audit.rs` | `emc-client` | `cargo test -p emc-client --test qa_art_audit` | **3 PASS, 1 NIT-FAIL** (`BUG-019`) — Zero Mojang assets/textures/fonts/sounds repo-wide, OFL font SHA-256 checksums + CC0 license log complete, zero hand-written JS/TS in product crates |

---

## 4. Negative-Control Mutation Verification Log

Per the Hard Constraints, 8 critical invariant tests were deliberately broken by mutating product code, confirmed to **FAIL** with exact assertion output, then restored and confirmed to **PASS** again. Two mutations (`NC-5a` and `NC-7a`/`NC-8a`) actually exposed redundant constants/guards in the product code and validated our tests on the real active code paths (`NC-5b`, `NC-7b`, `NC-8b`).

| ID | Invariant & Requirement | Mutated File & Line | Deliberate Mutation | Test Run | Observed Failure Output | Restored & Re-verified |
|---|---|---|---|---|---|---|
| `NC-01` | Lexical Gate `<= 6` word run (`FR-202`, `§7.4`) | `crates/core/src/gates.rs:5` | `MAX_COMMON_WORD_RUN: 6 -> 60` | `fr202_lexical_gate_7_word_run_fails_6_word_run_passes` | `assertion left == right failed: left: Pass, right: Fail` | **PASS** |
| `NC-02` | No Popup Spam on Ore Re-break (`FR-402`) | `crates/core/src/xp.rs:70` | `(XP_REBREAK_ORE, false) -> (XP_REBREAK_ORE, true)` | `fr402_rebreak_xp_plus2_capped_at_5_no_popup` | `FR-402: Re-break #1 must NEVER open popup` | **PASS** |
| `NC-03` | Diamond Tool requires `30 mastered` not `30 learned` (`FR-705`) | `crates/core/src/tiers.rs:18` | `if mastered_count >= diamond_req` -> `if learned_or_mastered_count >= diamond_req` | `fr705_tool_tiers_wooden_stone5_iron15_learned_diamond30_mastered` | `assertion left == right failed: left: Diamond, right: Iron` | **PASS** |
| `NC-04` | SM-2-lite `>= 1 day` spacing (`FR-803`, `ADR-006`) | `crates/core/src/mastery.rs:5` | `MIN_MASTERY_SPACING_SECS: 86_400 -> 0` | `fr803_sm2_lite_mastery_requires_2_correct_ge_1_day_apart_injected_clock` | `assertion failed: sched.is_due(&clock)` | **PASS** |
| `NC-05` | Mini World `>= 100x100` (`FR-301`, `§8.1`) | `crates/core/src/world_math.rs:22` | `0..=25 => 100` -> `0..=25 => 64` *(Note: mutating `MIN_WORLD_SIDE` alone didn't fail because `world_dimensions_for_ku_count` hardcodes `100` instead of referencing `MIN_WORLD_SIDE`)* | `fr301_mini_world_150w_is_100x100_with_friendly_notice` | `assertion left == right failed: left: (64, 64, 64), right: (100, 100, 64)` | **PASS** |
| `NC-06` | Coverage Gate 100% (`FR-105`, `§7.2`) | `crates/pipeline/src/gates.rs:37-39` | Return unconditional `true` | `fr105_coverage_gate_rejects_missing_substantive_section` | `assertion failed: !verify_coverage_gate(&substantive, &partial)` | **PASS** |
| `NC-07` | Pure Narrative Mind Map Skip (`FR-602`/`FR-603`) | `crates/pipeline/src/llm.rs:412-426` | Bypass skip guards (`if false && ...`) | `fr601_fr602_mindmap_rich_science_vs_pure_narrative_skip` | `FR-602 AC: Pure narrative must skip map` | **PASS** |
| `NC-08` | Keys Never Stick After Popup Close (`PRD §13 Row 16`) | `crates/client-app/src/gameplay/input.rs:161` | Comment out `sim.input.clear_all()` in `on_popup_close` | `s13_keys_never_stick_after_popup_open_and_close` | `assertion failed: !sim.input.backward` | **PASS** |

---

## 5. Cross-Browser & Device Test Matrix (Suite 13)

| Target | Viewport / Mode | Renderer Path | Required Verification | Local Status | CI Target |
|---|---|---|---|---|---|
| Chrome (Desktop) | `1920x1080` & `1280x720` | WebGL2 | Full golden path, `<150ms` popup, `>=60fps` iGPU, 17-artboard PNG baseline diff, 4G TTI `<2s` | `ENV-GATED` (`BUG-ENV-01`) | `nightly-full-suite`, `release-gate` |
| Edge (Desktop) | `1280x720` | WebGL2 | Smoke loop + computed styles + WCAG keyboard path | `ENV-GATED` (`BUG-ENV-01`) | `release-gate` |
| Firefox (Desktop) | `1280x720` | WebGL2 | Full `qa_e2e_browser` + `e2e_fantoccini` via `geckodriver` | `ENV-GATED` (`BUG-ENV-01`) | `nightly-full-suite`, `release-gate` |
| Safari / WebKit (macOS) | `1280x800` | WebGL2 | AudioContext unlock on gesture, pointer-lock escape, WASM load | `ENV-GATED` (`BUG-ENV-01`) | `release-gate` (macOS runner) |
| Chrome/Firefox (No-WebGL2) | `1280x720` (`--disable-webgl2`) | **2D Expedition Map** (`FR-405`) | Complete upload -> node click -> popup -> quiz -> advancement -> Guardian without WebGL2 | `ENV-GATED` (`BUG-ENV-01`) | `nightly-full-suite`, `release-gate` |
| Tablet Landscape/Portrait | `1024x768` / `768x1024` | Explorer Lite (`>=30fps`) | Responsive layout, touch/on-screen HUD, no horizontal overflow (`NFR-08`) | Unit CSS **PASS**; live **ENV-GATED** | `nightly-full-suite` |

---

## 6. Execution Commands & CI Tiering

### Makefile Targets
- `make test` (Fast PR gate, `<10 min`): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `EMC_LLM_PROVIDER=mock cargo run -p emc-server --bin emc-demo`.
- `make test-full` (Nightly): Runs `make test` + performance/load benchmarks (`qa_perf_bench`, `qa_perf_load`, `soak_test`) + live headless WebDriver E2E (`qa_e2e_browser`, `e2e_fantoccini`) when `EMC_WEBDRIVER_URL` is configured.
- `make test-release` (§17 Release Gate): Runs `cargo test --workspace -- --include-ignored` (excluding only real-LLM unless `EMC_LLM_API_KEY` is set) + live WebDriver E2E + artboard diffs + `emc-demo`. **Must exit `0` with zero open S0/S1 bugs before deploy.**
- `make test-bugs`: Runs `cargo test --workspace -- --ignored` to verify all currently open `BUG-XXX` tests reproduce cleanly.
- `make test-real-llm`: Opt-in Suite 12 against live LLM providers (`EMC_LLM_PROVIDER=openai|anthropic|gemini` + API key).

### GitHub Actions (`.github/workflows/ci.yml`)
1. **`pr-fast-suite`** (every PR & push to `main`): runs `make test` + WASM build check (`cargo check --target wasm32-unknown-unknown`).
2. **`nightly-full-suite`** (cron `0 2 * * *` + `workflow_dispatch`): runs `make test-full` with Firefox + `geckodriver` + live `emc-server` in `MockLlm` mode + uploads test logs and artboard diff artifacts.
3. **`release-gate`** (`v*` tags + manual deploy dispatch): runs `make test-release` across Linux (Firefox/Chrome) and fails the deploy if ANY §17 DoD item or `BUG-XXX` test fails.

---

## 7. Flaky Test Policy

- **Zero retries-as-fix:** `cargo test` runs with zero automatic retry wrappers. Any intermittent failure is treated as a real concurrency, timing, or state-isolation bug.
- **Root-Cause Quarantine:** If a test flakes in CI, it MUST be filed in `docs/BUGS.md` with full stack trace, seed, and timing logs, and linked via `#[ignore = "BUG-XXX: flaky root cause ..."]` until the root cause is fixed.
- **Observed Flakiness in This Audit:** **0 flaky tests observed** across all native runs (`MockLlm`, `FixedClock`, and deterministic `proptest` seeds make Suites 1–11 and 14 100% deterministic).

---

## 8. Release Readiness Verdict

**VERDICT: `NO-GO / BLOCKED`**

- **Open `S0` Blockers (6):** `BUG-001` (hardcoded FK grade 5.0), `BUG-003` (template fallback verbatim leak), `BUG-005` (10-endpoint IDOR / broken AuthZ), `BUG-006` (unsigned export download bypass), `BUG-008` (encrypted PDF accepts any wrong password), `BUG-018` (no real LLM provider / no Postgres+S3 persistence / synchronous builds).
- **Open `S1` Major Defects (10):** `BUG-002`, `BUG-004`, `BUG-007`, `BUG-010`, `BUG-011`, `BUG-013`, `BUG-015`, `BUG-016`, `BUG-021`, `BUG-022`, `BUG-023`.
- **Environment Gate:** `BUG-ENV-01` (live headless browser E2E & 17-artboard computed-style screenshot diffs must execute in CI runner with `geckodriver`/`chromedriver` + `trunk`).

Every single defect has a concrete failing automated test ready to turn green as engineering lands fixes.
