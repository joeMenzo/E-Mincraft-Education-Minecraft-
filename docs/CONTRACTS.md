# E-Minecraft Backend — Wire Contracts

Version 1.0.0. Companion to `docs/openapi.yaml`. Field names follow PRD §20 (INC-25).

## 1. Conventions

- JSON, UTF-8, snake_case keys, RFC 3339 UTC timestamps.
- IDs are prefixed strings: `doc_`, `w_`, `ku_`, `cn_`, `qz_`, `r<N>`, `ch_<N>`, `h_<ch>_<n>`. User IDs are UUIDs.
- Auth is `Authorization: Bearer <JWT>` (guest or account) on every route except `POST /api/auth/guest` and `/healthz`.
- `page_span` is `[start, end]`, 1-indexed and inclusive. Only page numbers are sent, never source quotes (FR-207).
- **Additive rule:** The PRD §20 example instances must validate unchanged. Fields we add beyond §20 are optional on input and always present on our output.
- Every teaching payload includes `ai_disclosure = "AI-generated study aid — verify with your source."`.

## 2. Schema corrections vs. the draft plan

| Item | Draft | Binding contract |
|---|---|---|
| Theme alias | `enchanted_forest_science` aliased to FloatingIslands | Aliased to `enchanted_forest`. The manifest `theme` stays a free string so §20.3 values pass through. |
| MindMap tag | serde string tag `"true"` | `available` is a JSON boolean. Rust uses a custom `Deserialize` (or an untagged enum keyed on the bool). |
| KU required fields | all fields | Required: `id, document_id, node_id, title, page_span, confidence, levels, analogy, example, connection_hook, claims, gate_results, quiz_ids, mindmap_available`. |
| Manifest required fields | all fields | Required: `world_id, document_id, seed, pipeline_version, size, theme, spawn, coverage, regions, placements, validation`. |

## 3. Core payloads

See `components.schemas` in `docs/openapi.yaml` for the exact JSON Schemas:
`KnowledgeUnit` (§20.2), `WorldManifest` (§20.3), `MindMapPayload` (§20.4), `QuizItem` (§20.7), `PlayerProgress`, `Advancement`, `GuardianRequest/Response`, `SignErrorEnvelope`, `AnalyticsBatch`.

Quiz visibility: `GET /api/quizzes/{id}` omits `correct_index` and `explanations`. `POST .../attempts` returns them.

## 4. SSE stream — `GET /api/documents/{id}/events`

`Content-Type: text/event-stream`. Each frame has `id: <event_id>`, `event: <name>`, `data: <json>`. Clients reconnect with `Last-Event-ID`, and the server replays from Redis stream `doc_events:{document_id}` (retained 24 h). A heartbeat comment `: ping` is sent every 15 s.

| event | when | data fields |
|---|---|---|
| `stage_progress` | each stage tick | `event_id, stage (1..11), stage_name, role_label, progress_pct, coverage_ticker, tip` |
| `language_confirmation_required` | FR-106 pause | `event_id, detected_language, sign_message, confirm_url` |
| `spawn_ready` | r1 fully verified (ADR-004) | `event_id, world_id, seed_display, manifest_url, initial_region_id, coverage_banner` |
| `region_ready` | each later region verified | `event_id, world_id, region_id, region_name` |
| `build_complete` | Stage 11 passed | `event_id, world_id, manifest_url, duration_ms` |
| `build_error` | any terminal failure | `event_id, code, sign_title, sign_body, retryable, spawn_playable` |

Ordering guarantees: `spawn_ready` precedes every `region_ready`, and `build_complete` is last. No event ever references text that hasn't passed all gates.

Stage names: `ingest, extract_ocr, clean_segment, global_read, concept_graph, knowledge_units, paraphrase_verify, mindmap_builder, quiz_forge, world_architect, manifest_qa`.

## 5. Sign-styled error envelope (§13)

Every 4xx/5xx response body:

```json
{
  "error": {
    "code": "PAGE_LIMIT_EXCEEDED",
    "http_status": 422,
    "sign_title": "Parchment Too Long!",
    "sign_body": "This PDF has 342 pages (limit is 300). Try splitting it by unit so no page is skipped!",
    "retryable": false,
    "suggested_action": "split_pdf",
    "trace_id": "01933b4e-7c90-7000-8000-000000000001"
  }
}
```

User-facing strings come from the locale catalog (`crates/core/locales/{en,ar}.json`, NFR-12), keyed by `code`.

| code | HTTP | retryable | suggested_action |
|---|---|---|---|
| `DOCUMENT_TOO_LARGE` | 413 | no | `compress_or_split` |
| `PAGE_LIMIT_EXCEEDED` | 422 | no | `split_pdf` |
| `CORRUPT_OR_INVALID_PDF` | 422 | no | `choose_another_file` |
| `PASSWORD_REQUIRED` | 422 | yes | `enter_password` |
| `INVALID_PDF_PASSWORD` | 422 | yes | `enter_password` |
| `SCANNED_PDF_OCR_UNAVAILABLE` | 422 | no | `upload_text_pdf` |
| `SCANNED_PDF_OCR_FAILED` | 422 | no | `upload_text_pdf` |
| `NON_TEXT_DOCUMENT` | 422 | no | `cancel` |
| `ENCODING_CORRUPT` | 422 | no | `choose_another_file` |
| `CONTENT_POLICY_REFUSAL` | 422 | no | `choose_another_file` |
| `UNAUTHENTICATED` | 401 | no | `sign_in` |
| `FORBIDDEN` | 403 | no | — |
| `GUARDIAN_REQUIRES_DIAMOND_PICKAXE` | 403 | no | `keep_mastering` |
| `INSIGHT_CRYSTAL_REQUIRES_IRON` | 403 | no | `keep_learning` |
| `REGION_LOCKED` | 403 | no | `learn_previous_region` |
| `NOT_FOUND` | 404 | no | — |
| `REVISION_CONFLICT` | 409 | yes | `refetch_progress` |
| `INVALID_ATTEMPT_NONCE` | 409 | yes | `refetch_quiz` |
| `SOURCE_DELETED_REBUILD_UNAVAILABLE` | 409 | no | `reopen` |
| `VALIDATION_FAILED` | 400 | no | — |
| `RATE_LIMITED` | 429 | yes | `wait` (`Retry-After` header) |
| `LLM_STAGE_TIMEOUT` | 500 (SSE) | yes | `retry_build` |
| `MANIFEST_VALIDATION_FAILED` | 500 (SSE) | yes | `retry_build` |
| `INTERNAL` | 500 | yes | `retry` |

Duplicate upload (FR-102) is **not** an error. It returns 200 with `duplicate: true`.

## 6. Gameplay events and progress sync (`PUT /api/worlds/{id}/progress`)

The client reports **events**. The server computes every reward (XP, level, tier, door unlocks, mastery, advancements).

```json
{
  "base_revision": 41,
  "client_timestamp": "2026-11-17T18:00:10Z",
  "position": [64.5, 34.0, 70.2],
  "yaw_pitch": [1.57, -0.1],
  "hotbar": ["wooden_pickaxe", null, null, null, null, null, "codex_book", "compass", null],
  "placed_blocks": [{"block": "oak_planks", "at": [60, 34, 66]}],
  "settings": {"reduced_motion": false},
  "events": [
    {"event_id": "6f1c…", "type": "block_broken", "at": [28, 33, 14], "block": "knowledge_ore", "ku_id": "ku_photosynthesis_light_reactions"},
    {"event_id": "7a2d…", "type": "got_it_clicked", "ku_id": "ku_photosynthesis_light_reactions"}
  ]
}
```

Event types: `block_broken, block_placed, got_it_clicked, mindmap_viewed, popup_tab_changed, beacon_placed, region_entered, free_roam_toggled, session_heartbeat`. Quiz answers go through the quiz endpoints, never through events.

Response: `{ "progress": PlayerProgress, "outcomes": [EventOutcome], "new_advancements": [AdvancementToast] }`, where `EventOutcome = { event_id, xp_awarded, open_popup, popup: {kind: "ku"|"micro_card", ref}, rejected_reason? }`.

Merge rules (offline and multi-tab safe, NFR-10, §13 row 14):
- Events are deduplicated by `event_id` (`processed_event_ids`), so XP can never be double-awarded.
- `base_revision < revision` is merged, never rejected: KU state = max(discovered < learned < mastered); `unlocked_regions`, `visited_regions`, and `taught_block_types` = set union; position/settings use the newer `client_timestamp`.
- 409 `REVISION_CONFLICT` only when `base_revision > revision` (client ahead of server, so it must refetch).
- Validation: `knowledge_ore` / `insight_crystal` / curriculum blocks can't be placed (FR-406). Breaking a crystal below Iron is rejected with `INSIGHT_CRYSTAL_REQUIRES_IRON`. Re-break XP caps at 5 per KU per session.
- Opening a popup is a world-pause transition. The client sends velocity 0 (§13 row 16).

## 7. Advancement catalog (22, §9.3)

`T` = total world KUs. `L` = learned or mastered count.

| # | slug | name | frame | XP | trigger |
|---|---|---|---|---|---|
| 1 | adv_01_education | Getting an Education | task | 20 | blocks_broken ≥ 1 |
| 2 | adv_02_power | Knowledge Is Power | task | 20 | kus_discovered ≥ 1 |
| 3 | adv_03_curious | Curious Mind | task | 20 | mindmaps_viewed ≥ 1 |
| 4 | adv_04_bookworm | Bookworm | task | 30 | L ≥ min(5,T) |
| 5 | adv_05_simplifier | Simplifier | task | 20 | simpler_used ≥ 3 |
| 6 | adv_06_quiz_whiz | Quiz Whiz | goal | 40 | consecutive_quiz_correct ≥ 5 |
| 7 | adv_07_second_chance | Second Chance | task | 20 | quiz passed on a KU with had_missed_quiz |
| 8 | adv_08_map_maker | Map Maker | goal | 30 | mindmaps_viewed ≥ 5 |
| 9 | adv_09_region_rover | Region Rover | task | 30 | unlocked_regions ≥ 2 |
| 10 | adv_10_crystal_clear | Crystal Clear | goal | 30 | insight_crystals_broken ≥ 1 |
| 11 | adv_11_chapter_champ | Chapter Champion | challenge | 60 | any region 100% learned |
| 12 | adv_12_deep_slate | Deep Slate Scholar | goal | 50 | L ≥ min(15,T) |
| 13 | adv_13_historian | Hotbar Historian | task | 30 | kus_discovered ≥ min(10,T) |
| 14 | adv_14_beacon_builder | Beacon Builder | task | 20 | beacons_placed ≥ 1 |
| 15 | adv_15_full_stack | Full Stack of Facts | challenge | 100 | L ≥ min(64,T) |
| 16 | adv_16_explorer | Explorer | goal | 40 | visited all regions |
| 17 | adv_17_comeback_kid | Comeback Kid | task | 20 | session on a later calendar day |
| 18 | adv_18_efficient | Efficient Miner | goal | 30 | 3 KUs learned within 10 min |
| 19 | adv_19_night_owl | Night Owl | task | 20 | in-game night OR local hour 21–04 |
| 20 | adv_20_marathon | Marathon Miner | task | 20 | active session ≥ 1800 s |
| 21 | adv_21_guardian | The Guardian's Respect | challenge | 250 | Guardian passed (≥ 8/10) |
| 22 | adv_22_world_mastered | World Mastered | challenge | 100 | Guardian passed AND mastered == T |

Each earned advancement stores a grounded `insight_text` (Stage 10b, verified by the four gates) plus `ai_disclosure`.

## 8. Quizzes and Guardian

- `GET /api/quizzes/{id}` → `{ attempt_nonce, items: [QuizItem without answers] }`. `id` is a `qz_*` item or `chest_<rid>` (`min(5, region items)` questions). Options are shuffled with ChaCha20 seeded by `blake3(user_id || quiz_id || nonce)` (FR-806).
- `POST /api/quizzes/{id}/attempts` `{ attempt_nonce, answers: [{item_id, selected_index}] }` → per-item `correct, correct_index, explanations`, plus `score_pct, xp_awarded, ku_states, new_advancements`. Each nonce can be used once.
- `POST /api/worlds/{id}/guardian` `{action:"start"}` → 10 weighted items (confidence ≥ 0.65 only). `{action:"submit", attempt_nonce, answers}` → pass (≥8): +250, #21, #22 if eligible, `certificate_available`; fail: `remediation_ku_ids` (2 weakest), 0 XP lost, retries unlimited.

## 9. AI disclosure and privacy

- Constant: `AI-generated study aid — verify with your source.` It appears on KU, advancement insight, Librarian answer, and every export.
- Source text, prompts, and passwords never appear in logs, traces, or analytics. Guest analytics hold no PII.
- Exports are delivered via presigned URLs that expire in 300 s.
