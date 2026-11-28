# ADR-F05: Authenticated SSE via `fetch` Streams, Offline IndexedDB Queue, and Neighbor-KU Prefetch

- **Status:** Accepted
- **Date:** 2026-11-23
- **Related:** PRD §11.3, §12 (NFR-04, NFR-10), §13 (Offline mid-session), FR-507, FR-1001, FR-1002; `docs/CONTRACTS.md` §4 & §6; `crates/server/src/routes.rs`

## Context

Inspecting `docs/CONTRACTS.md`, `docs/openapi.yaml`, and `crates/server/src/routes.rs` reveals three critical networking constraints the Rust/WASM client must solve cleanly without hand-written JS:

1. **SSE Authentication Gap:** `GET /api/documents/{id}/events` requires `Authorization: Bearer <JWT>` (`AuthContext` extractor in `routes.rs:418`) and supports `Last-Event-ID` replay (`routes.rs:430`). However, the browser's native `web_sys::EventSource` API **cannot send custom `Authorization` or `Last-Event-ID` request headers**! Passing long-lived JWTs in URL query strings (`?token=...`) leaks credentials into server/proxy logs.
2. **Popup Latency Budget (`<150 ms`, FR-507 / NFR-04):** Breaking a Knowledge Ore must display the Knowledge Popup (Learn + Mind Map tab visibility + Quiz readiness) in `<150 ms`. A cold round-trip over 4G (`100–250 ms` RTT) on break would routinely breach 150 ms.
3. **Offline Mid-Session & Crash Durability (§13 row 14, FR-1002, NFR-10):** If the browser goes offline or crashes, local progress must continue seamlessly with an `"Offline — progress saved locally"` banner, ≤10 s loss on crash, and zero duplicate XP on reconnect.

## Decision

### 1. Authenticated SSE Reader over `web_sys::fetch` (`ReadableStreamDefaultReader`)
- Implement `emc_client::net::sse::AuthEventStream` in pure Rust using `web_sys::Window::fetch_with_request` with `Authorization: Bearer <jwt>`, `Accept: text/event-stream`, and `Last-Event-ID: <last_id>` on reconnects, reading chunks via `ReadableStreamDefaultReader` + `TextDecoder` and parsing standard SSE `id:`, `event:`, `data:`, and `: ping` frames into `emc_core::SseEventDto`.
- Reconnects with bounded exponential backoff (`1s, 2s, 4s, 8s, max 15s`) passing `Last-Event-ID`, respecting `AbortController` on component unmount (preventing leaked connections in the 30-min soak test).
- **Backend Alternative Noted:** If native `EventSource` is ever required (e.g., for HTTP/2 server-push proxies), backend may add a short-lived single-use SSE ticket endpoint (`POST /api/documents/{id}/events-ticket`) or `HttpOnly; SameSite=Lax` session cookie. Our `fetch` stream works with the **existing** `emc-server` immediately with zero backend changes!

### 2. Three-Tier Neighbor-KU Prefetch Strategy (Guaranteeing `<150 ms` FR-507)
- **Tier 1 (Region Bulk Hydration — Free!):** `GET /api/worlds/{id}/regions/{rid}` (`RegionDetailDto`) ALREADY returns `kus: Vec<KnowledgeUnitDto>` for every KU in that region! Loading a region immediately populates the in-memory `KuCache` (`HashMap<String, CachedKu>`) with every KU's Learn text, analogy, example, hook, provenance, and `mindmap_available` flag → **`<5 ms` popup open** for all KUs in loaded regions!
- **Tier 2 (Proximity Prefetch for Mind Maps & Quizzes):** Whenever the player moves within **20 blocks** of an unlearned Knowledge Ore / Insight Crystal cluster (or aims crosshair at one), a low-priority background prefetch queue (`concurrency = 2`, deduplicated) fetches:
  - `GET /api/kus/{ku_id}/mindmap` (ONLY if `ku.mindmap_available == true` — never wastes requests on skipped maps!), and
  - Pre-warms `GET /api/kus/{ku_id}` if a cross-region connection hook targets an unloaded region.
  - Note: Quizzes (`GET /api/quizzes/{id}`) are fetched lazily on clicking the Quiz tab or `Q` quick-quiz so single-use `attempt_nonce`s aren't burned unused.
- **Tier 3 (Enchanting-Glyph Skeleton Fallback):** On a cold cache miss (e.g., player immediately clicks a cross-region waypoint before prefetch lands), the popup opens immediately (`<16 ms`) with the block icon, header chrome, and an animated **enchanting-table glyph shimmer** (`reduced-motion` aware: static glyph bars) until the `fetch` resolves.

### 3. IndexedDB Persistence + Offline Queue + CRDT Reconciliation
- **IndexedDB Schema (`emc_db_v1` via `idb` / `web_sys::IdbDatabase`):**
  - Store `auth`: guest JWT + `user_id` + `device_fingerprint` (fallback to `localStorage` if IndexedDB blocked in private browsing).
  - Store `world_snapshots`: keyed by `world_id` — latest `PlayerProgressDto`, cached `WorldManifest` (+ `ETag`), cached `KnowledgeUnitDto` & `MindMapPayload` maps, and per-KU `last_active_tab`.
  - Store `mutation_outbox`: ordered queue of `GameplayEvent` (each with client-generated `Uuid::new_v4()` `event_id` for server-side idempotent deduplication!) plus pending `QuizAttemptRequest` items.
- **Autosave Cadence (FR-1002, NFR-10):**
  - Immediate flush (debounced `250 ms` to coalesce rapid position/hotbar updates) on every gameplay mutation (`block_broken`, `got_it_clicked`, `block_placed`, `beacon_placed`, `popup_tab_changed`, `free_roam_toggled`, `region_entered`).
  - Periodic 10-second timer (`gloo_timers::callback::Interval::new(10_000, ...)`) emitting `session_heartbeat` (with `local_hour` for Advancement #19 Night Owl) and flushing position/yaw_pitch.
  - `visibilitychange` (`hidden`) + `pagehide` writes latest state synchronously to IndexedDB/localStorage and fires `navigator.sendBeacon` (or `fetch` with `keepalive: true` so `Authorization: Bearer` header is preserved!).
- **Conflict & Offline Recovery:**
  - Network error or `navigator.onLine == false` → sets `SyncStatus::Offline`, displays top-bar Minecraft sign banner `"Offline — progress saved locally"`, retains events in `mutation_outbox`, and continues local optimistic play using `emc-core` math.
  - On `online` event or backoff retry → flushes `mutation_outbox` (in chunks of ≤500 events per `openapi.yaml`) to `PUT /api/worlds/{id}/progress`. Server merges monotonically (CONTRACTS §6) and returns authoritative `ProgressSyncResponse` → client replaces optimistic XP/level/tier/unlocks with server state and clears acknowledged `event_id`s.
  - On `409 REVISION_CONFLICT` (`base_revision > server_revision`) → fetches `GET /api/worlds/{id}/progress`, rebases pending unacknowledged `mutation_outbox` events onto the server's `revision`, and retries once.

## Consequences

- Solves authenticated SSE cleanly in pure Rust with zero query-string token leakage.
- Guarantees `<150 ms` popup latency (typically `<10 ms` from `RegionDetailDto` cache) while minimizing redundant API traffic.
- Guarantees NFR-10 (≤10 s loss on crash) and §13 offline durability with exact server-authoritative reconciliation.
