# E-Minecraft — 100% Rust/WASM Frontend Architecture & Execution Plan

Version: `1.0.0` · Date: `2026-11-23` · Sources: `PRD.md` v1.0.0, `ERP.html` v1.0.0 (17 artboards, 83 reqs), `docs/CONTRACTS.md`, `docs/openapi.yaml`, `docs/BACKEND-PLAN.md`, `docs/decisions/ADR-001..006.md`, `crates/core` (`emc-core`).

Companion Frontend Deliverables:
- `docs/design-tokens.json` — Complete token system extracted from `ERP.html` + `PRD §10.1`.
- `docs/ARTBOARD-MAP.md` — 1:1 mapping of all 17 `ERP.html` artboards (`AB-01..17`) and all 11 `PRD §10.2` screens to Leptos routes, components, and stores.
- `docs/ASSET-MANIFEST.md` — Procedural 16×16 texture recipes, OFL 1.1 font manifest, and pure-Rust WebAudio / CC0 sourcing log.
- `docs/TRACEABILITY-FRONTEND.md` — Every client-owned FR, NFR, §13 edge case, §17 DoD item, and all 17 artboards → plan section → Rust module → automated test.
- `docs/decisions/ADR-F01..F05.md` — Frontend Architectural Decision Records.

---

## 1. Architecture Overview & Stack ADRs

E-Minecraft's client is a **100% first-party Rust application compiled to `wasm32-unknown-unknown`**, with **zero hand-written JavaScript or TypeScript** (permitted non-Rust static assets: `wasm-bindgen` generated glue, minimal `index.html`, and hand-written CSS). The client lives in the existing Cargo workspace and directly depends on `crates/core` (`emc-core`) for every API payload, error code, XP calculation, tool-tier threshold, and mastery state — **zero duplicated DTOs and zero re-implemented progression math**. The backend (`emc-server`) is strictly authoritative; the client renders optimistically and reconciles against every server response.

### 1.1 Stack Validation Summary (Full Rationale in `ADR-F01..F05`)

| Layer | Technology | ADR | Why Selected |
|---|---|---|---|
| **UI Overlay** | `leptos 0.7` (CSR, fine-grained signals) | `ADR-F01` | Zero-VDOM surgical DOM updates during 60 fps gameplay; native ARIA/WCAG 2.1 AA, keyboard focus traps, RTL readiness (`P1`). |
| **3D Voxel Engine** | Custom engine on `wgpu 23+` (`webgpu` + `webgl` backends) | `ADR-F01` | Native WebGPU with automatic WebGL2 fallback; avoids multi-MB Bevy WASM bloat (protects NFR-06 `<2 s` TTI). |
| **2D Fallback (P0)** | Canvas2D "Expedition Map" behind `trait WorldRenderer` | `ADR-F04` | Completes the identical learning loop on no-WebGL2 devices (DoD-18) and doubles as the HUD Minimap + P0 World Map (`M`). |
| **Off-Thread Meshing** | Dedicated WASM Web Worker pool (`gloo-worker` + Transferables) | `ADR-F02` | Stays on **stable Rust** (`rust-toolchain.toml`), requires **zero COOP/COEP headers** (preserves OAuth popups & S3 presigned URLs), universal browser support. |
| **Build Tool** | `trunk` + `wasm-opt -Oz` + Brotli/Zstd | `ADR-F01` | Rust-native multi-entry bundling (main app + mesher worker + lazy export worker), content-hashed assets, zero Node/JS build scripts. |
| **Math / GPU Packing** | `glam 0.29` + `bytemuck 1.19` | `ADR-F01` | Zero-copy `#[repr(C)]` `Pod` vertex/uniform structs and fast matrix/AABB frustum math. |
| **Platform Glue** | `gloo` (`timers`, `events`, `storage`, `net`, `worker`) + `web-sys` + `idb` | `ADR-F01`, `ADR-F05` | RAII event listener handles (zero leaks in 30-min soak); Pointer Lock, WebAudio, `fetch` `ReadableStream` SSE, `SpeechSynthesis` (P1), IndexedDB. |
| **Exports (Pure Rust)** | `resvg 0.44` + `tiny-skia 0.11` in lazy `emc-export-worker` | `ADR-F03` | Pure-Rust deterministic SVG→PNG for Mind Maps (FR-1202), Atlas (FR-604), and Certificates (FR-1203/DoD-15); lazy-loaded off landing TTI. |
| **Cosmetic RNG** | `rand_chacha 0.3` (`ChaCha20Rng`) | `ADR-F03` | Deterministic textures, particles, and drifting motes. World layout comes solely from server `WorldManifest` / `RegionDetailDto` — never re-generated. |
| **Domain Contracts** | `emc-core` (`crates/core`) | `ADR-001` | Single source of truth for `WorldManifest`, `RegionDetailDto`, `KnowledgeUnitDto`, `MindMapPayload`, `QuizItemDto`, `PlayerProgressDto`, `ErrorCode`, `emc_core::xp`, `emc_core::tiers`. |

### 1.2 Client Workspace Crate Layout

```text
crates/
├── core/                         # Existing `emc-core` (shared, wasm32-verified)
├── client-engine/                # `emc-engine` (rlib): renderer-agnostic sim + wgpu 3D + 2D Expedition Map + procedural atlas + audio
│   └── src/
│       ├── lib.rs
│       ├── renderer.rs           # `trait WorldRenderer`, capability detection (WebGPU → WebGL2 → 2D)
│       ├── world.rs              # `WorldState`, chunk storage, RLE decode (`lx→lz→y`), manifest overlay
│       ├── mesher.rs             # Pure-Rust greedy mesher + baked vertex AO (shared with worker crate)
│       ├── wgpu_3d/              # WebGPU/WebGL2 pipelines, texture_2d_array, frustum culling, GPU arena pools, instancing
│       ├── expedition_2d/        # P0 Canvas2D top-down Expedition Map renderer + minimap renderer
│       ├── atlas/                # Procedural 16×16 texture recipes, crack stages, 8 CB pattern masks, SVG symbol emitter
│       ├── pixel_font.rs         # 5×7 pure-geometry SVG bitmap lettering (exact ERP.html parity)
│       ├── camera.rs             # Damped pointer-lock FPS controller, AABB collision, cozy fall detection
│       ├── particles.rs          # Pooled block-break particles, item fly-to-hotbar, XP orbs, fireworks, motes
│       └── audio.rs              # Pure-Rust WebAudio graph, biome ambience (-18 LUFS), instant mute, 3-note chime
├── client-worker/                # `emc-mesher-worker` (cdylib/bin): dedicated WASM worker for off-thread RLE + greedy meshing
├── client-export/                # `emc-export-worker` (cdylib/bin): lazy WASM worker for `resvg` + `tiny-skia` SVG→PNG
└── client-app/                   # `emc-client` (cdylib/bin): Leptos CSR UI, router, stores, networking, input, a11y
    ├── index.html                # Minimal static shell + Trunk `data-trunk` links (zero inline JS)
    ├── Trunk.toml                # Multi-entry build, `wasm-opt`, `/api` dev proxy
    ├── assets/
    │   ├── styles/               # `tokens.css`, `chrome.css`, `popup.css`, `hud.css`, `responsive.css`
    │   └── fonts/                # Self-hosted SIL OFL 1.1: Silkscreen, Jersey 10, Atkinson Hyperlegible (+ Arabic P1)
    └── src/
        ├── main.rs               # Leptos mount, panic hook, global theme & a11y root
        ├── router.rs             # `/`, `/build/:doc_id`, `/world/:world_id`, `/library`, `/dev/design-tokens`
        ├── state/                # Reactive signal stores (Auth, World, Progress, Popup, Advancements, Settings, Sync)
        ├── gameplay/             # Reveal-rule FSM (FR-402), Hold-to-break FSM (FR-405), Placement validator (FR-406), Input teardown (§13)
        ├── net/                  # Typed REST client, authenticated `fetch` SSE reader, 3-tier KU prefetch, IndexedDB outbox
        ├── telemetry.rs          # §15 18-event analytics batcher (zero PII)
        └── ui/                   # Primitives, Landing, Building, HUD, KnowledgePopup, MindMapSvg, Codex, Advancements, Guardian, Settings, Library
```

---

## 2. Voxel Engine Architecture (`crates/client-engine` & `crates/client-worker`, §11.2, §8)

### 2.1 Chunk Wire Ingestion & Manifest Overlay
From `crates/worldgen/src/chunks.rs`, each `ChunkPayload` in `GET /api/worlds/{id}/regions/{rid}` delivers:
- Dimensions: `16 × 16 × 64` (`emc_core::world_math::CHUNK_SIDE = 16`, `WORLD_HEIGHT = 64`), `16,384` voxels/chunk.
- Wire encoding: `rle_base64` decodes to 3-byte tuples `[palette_idx: u8, run_len: u16 LE]` iterated in `lx (0..16) → lz (0..16) → y (0..64)` order (`flat_idx = ((lx * 16 + lz) * 64) + y`).
- **Manifest Overlay Pass (Handles Current `chunks.rs` Palette Gap — see §15):** After decoding RLE into compact `Box<[BlockId; 16384]>`, `WorldState::apply_manifest_overlay` stamps exact curriculum block IDs from `WorldManifest.placements` (`InsightCrystal`, `StoryCampfire`, `FormulaPlinth`, `QuizChest`, `GuardianShrine`, `ChapterStone`, `LoreBookshelf`), `regions[].gate` (`RuneDoor` — omitted if region unlocked or `free_roam`), `regions[].beacon_plaza` (`BeaconOfRecall`), and `PlayerProgressDto.placed_blocks`, plus builds an `O(1)` spatial lookup `HashMap<[i32; 3], BlockBinding>` mapping voxel coordinates to `ku_id`, `region_id`, or `structure_type`.

### 2.2 Off-Main-Thread Greedy Meshing (`ADR-F02`)
- **Worker Pool:** `N = clamp(navigator.hardwareConcurrency - 1, 1, 4)` dedicated WASM workers built from `crates/client-worker` via `gloo-worker` reactor.
- **Halo Slab Transfer:** For each dirty chunk `(cx, cz)`, main thread packs an `18 × 18 × 64` padded byte slab (chunk + 1-voxel neighbor border in ±X/±Z so face culling and corner AO across chunk seams are exact with zero shared memory) and transfers it to a worker.
- **Greedy Meshing Algorithm (`emc_engine::mesher`):**
  - Sweeps each of the 6 cardinal face directions (`±X, ±Y, ±Z`).
  - **Face Culling:** Emits a face only when adjacent neighbor is `Air` or alpha-cutout (`OakLeaves`, `GlowFlower`, `CrystalGlass`, `TorchBlock`).
  - **Baked Vertex AO + Static Sun:** For each of the 4 face vertices, samples the 3 adjacent diagonal/side neighbor voxels (`side1`, `side2`, `corner`) to compute classic 2-bit AO (`0..=3`, where `side1 && side2 => 0`, else `3 - (side1 + side2 + corner)`). Combines directional static sun shade (`+Y: 1.0`, `±X: 0.86`, `±Z: 0.78`, `-Y: 0.58`) with AO factor in vertex data — **zero per-frame shadow-map passes** (§11.2).
  - **Greedy Merge Key:** Two adjacent faces merge into a single quad iff `(block_texture_layer, cb_pattern_id, ao_4corners, emissive_flag, flip_diag)` match. Quad diagonal flips along the brighter AO pair to prevent anisotropic interpolation artifacts.
  - **Compact Packed Vertex (`8 bytes`, `#[repr(C)]` `Pod`):**
    ```rust
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    pub struct VoxelVertex {
        /// bits 0..5: x (0..16), 5..10: z (0..16), 10..17: y (0..64),
        /// 17..20: normal_idx (0..5), 20..22: ao (0..3), 22..28: tile_u (0..16), 28..32: flags (emissive, cb_enable)
        pub packed_pos_norm_ao: u32,
        /// bits 0..8: tex_layer (0..63), 8..12: cb_pattern_layer (0..8), 12..18: tile_v (0..64),
        /// 18..26: biome_tint_idx, 26..32: reserved
        pub packed_mat_uv: u32,
    }
    ```
    At 8 bytes/vertex, a complex chunk (~1,800 quads = 7,200 verts, 10,800 u16/u32 indices) occupies only ~79 KB GPU memory — all 113 visible chunks at view distance 6 fit in **<10 MB VRAM**!

### 2.3 Single Procedural 16×16 Texture Atlas (`ADR-F03`)
- Synthesized once on world load (and regenerated in `<8 ms` on `WorldTheme` or `texture_scale` change) in `emc_engine::atlas`.
- Uploaded to GPU as **`wgpu::TextureDimension::D2` with `depth_or_array_layers`**:
  1. `albedo_array` (`16×16 × 40 layers`, `Rgba8UnormSrgb`, `FilterMode::Nearest`, `AddressMode::Repeat`) — eliminates UV atlas bleeding on greedy-merged quads on BOTH WebGPU and WebGL2 (`sampler2DArray`).
  2. `emissive_array` (`16×16 × 40 layers`, `R8Unorm`) — multiplied by uniform `u_glow` (`2.4` default per ERP; `0.0` in Fast/Lite or `reduced_motion`) and gentle `sin(t)` pulse for Knowledge Ores, Insight Crystals, Rune Doors, Campfires, and Beacons.
  3. `cb_pattern_array` (`16×16 × 8 layers`, `R8Unorm`) — toggled via uniform `u_cb_enabled` (zero remesh required when flipping Colorblind Pattern mode!).
  4. `crack_array` (`16×16 × 10 layers`, `Rgba8Unorm`) — rendered on the single targeted block during hold-to-break (`FR-405`).

### 2.4 Rendering Pipeline, Culling, Instancing & Single `rAF` Loop
- **Frustum Culling:** Every chunk stores its tight `[min_y, max_y]` AABB `(16×h×16)`. Before recording draw calls, the camera's 6 Gribb-Hartmann frustum planes cull out-of-view chunks (`O(chunks)` < 0.05 ms).
- **Render Passes (One `rAF` Loop, Zero Secondary Loops):**
  1. **Opaque Chunk Pass:** Front-to-back chunk sort (maximizes early-Z rejection), pooled vertex/index sub-allocations inside a reusable `GpuChunkArena` (avoids per-chunk buffer churn).
  2. **Cutout & Emissive Pass:** Leaves, flowers, Rune Doors (with uniform dissolve progress `0.0→1.0` on unlock), Beacon sky beams (urgency-colored vertical translucent column).
  3. **Target Block Highlight & Crack Overlay Pass:** 1-draw-call wireframe cube + 10-stage crack decal on currently aimed block.
  4. **Instanced Entities Pass:** Single instanced draw call for floating broken-block pickups (flying to hotbar), XP orbs, Quiz Chests, Guardian Golem (friendly stone golem with glowing eyes at final shrine), and Librarian Villager (`P1`).
  5. **Cosmetic Post / Overlay:** Distance fog matching theme sky/fog color (blends cleanly into Bedrock Border wall; gold border tint on Guardian pass); optional subtle film grain (`5%`, disabled in Lite/reduced-motion) and drifting motes (`70` default, pooled instanced quads, `0` in reduced-motion).
- **Damped Pointer-Lock Camera & Quality Stability:**
  - Mouse `movementX`/`movementY` feeds a critically damped angular accumulator (`sensitivity` user-configurable, `pitch` clamped to `±88°`).
  - **No quality drop while looking/dragging (§11.2):** Resolution (`DPR = min(devicePixelRatio, 2.0)` desktop; `1.25` Lite), view distance (`6` chunks desktop; `3` Lite), and shader fidelity remain completely locked during camera rotation and block mining.
  - **Frame Budget & Auto-Lite Prompt:** Rolling 120-frame p95 monitor; if desktop frame time exceeds `33.3 ms` (`<30 fps`) for 5 consecutive seconds, displays a non-intrusive Minecraft sign toast suggesting the Lite preset (never silently degrades mid-look).

---

## 3. First-Class 2D "Expedition Map" Fallback (P0, §11.2, DoD-18, `ADR-F04`)

When `wgpu` cannot obtain a WebGPU or WebGL2 context (or user selects 2D mode in Settings), `WorldCanvasHost` mounts `ExpeditionMap2dRenderer` behind the **exact same `WorldRenderer` trait** and `WorldSimulation`:

- **Visual Fidelity:** Renders a crisp, pixelated (`imageSmoothingEnabled = false`) top-down orthographic map using the exact same procedural `16×16` tiles from `emc_engine::atlas` scaled at `texture_scale` (`4×` default = `64×64` px/block at 1× zoom, zoomable `0.5×–2×`).
- **Elevation & Spatial Readability:** Surface height `y` encodes subtle step shadows along south/east cliff edges (`Δy > 0`) so hills, Library steps, and biome valleys read clearly from above.
- **Full Curriculum Parity:**
  - Region polygons tinted by biome + labeled banners; locked Rune Doors render as glowing Amethyst barriers blocking passage until 60% learned (or Free Roam).
  - Knowledge Ores & Insight Crystals pulse softly (static when `reduced_motion`), carry distinct silhouettes + optional 8-family CB pattern overlays, and display hover callouts.
  - Player avatar moves via `WASD` / Arrow keys (respecting terrain reachability & Rune Doors) or click-to-walk; aiming/clicking an adjacent block and holding LMB (or holding `Space`/`Enter`) runs the **exact same 10-stage crack timer**, spawns 2D pixel break particles, triggers WebAudio crunch, and feeds `GameplayIntent::BreakBlock` into the shared `RevealStateMachine`.
  - Quiz Chests, Story Campfires, Formula Plinths, Beacons of Recall, Lore Bookshelves, and the Knowledge Guardian Shrine are all clickable/interactable when within reach (`≤4.5` blocks), opening the identical Leptos Knowledge Popup, Quiz, Mind Map, Codex, Advancement Tree, and Guardian Certificate modals.

---

## 4. Design System & Visual Token Binding (§10.1, `docs/design-tokens.json`, `docs/ARTBOARD-MAP.md`)

- **Single Token Source:** `docs/design-tokens.json` is the canonical schema for both CSS custom properties (`assets/styles/tokens.css`) and Rust engine palettes (`emc_engine::atlas::ThemePalette`). A build/test check asserts exact hex parity between `docs/design-tokens.json`, `tokens.css`, and `emc_engine`.
- **Exact Core Palette (§10.1):**
  - Grass `#6FCF4A` · Dirt `#9B6A3C` · Stone `#8A8A8A` · UI Silver `#C6C6C6` · XP Green `#7FEF3F` · Gold `#FCDC5F` · Diamond Cyan `#4AEDD9` · Redstone Red `#FF4B4B` · Deepslate `#2B2B33` · Obsidian Scrim `rgba(16,12,24,0.72)`.
  - Extended ERP mineral chart hues (`#9B6BFF` Amethyst, `#E07A3C` Copper, `#3C6EE0` Lapis, `#E8E4D8` Quartz) + 5 `WorldTheme` surface ramps (`ClassicOverworld`, `CrystalCavesLabs`, `RuinsAndDesertTemples`, `EnchantedForest`, `FloatingIslands`).
- **Chrome Grammar (`assets/styles/chrome.css`):**
  - `* { border-radius: 0 !important; }` — zero rounded corners everywhere.
  - 2px solid `#000000` outer border (`box-shadow: 0 0 0 2px #000`).
  - 3-slice inset bevels: top-left `#FFFFFF` (`2px`), bottom-right `#3F3F3F` (`2px`); button press inverts bevel (`inset -2px -2px 0 #FFF, inset 2px 2px 0 #3F3F3F`) + `translateY(1px)`.
  - Tooltips & Mind Map mini-cards: dark fill + purple `#2D0A63` border (`#6B3FBF` inner highlight).
  - Dirt-textured modal headers (`48px`), wooden-sign analogy/error boxes (`#B98A4E → #96683A`, `#D8AC71`/`#5B3D1F` bevel), and custom `14px` scrollbars (Deepslate/stone track `#2B2B33`, Dirt thumb `#9B6A3C`).
- **Typography Enforcement:** Pixel display font (`Silkscreen` / `Jersey 10`, OFL) enforced at **`≥16px` effective size** with `2px 2px 0 rgba(0,0,0,0.75)` drop shadow (see Flagged Discrepancy `DISC-UI-01` vs ERP.html compact preview sizes). Toggles instantly to `Atkinson Hyperlegible` (`FR-1102`).
- **Reduced-Motion Cosmetics:** Emissive glow (`2.4` → `0.0`), film grain (`5%` → `0%`), and drifting motes (`70` → `0`) automatically zero out whenever `prefers-reduced-motion: reduce` or the in-game Reduced Motion toggle is active.
- **All 17 Artboards & 11 Screens:** Mapped in full in `docs/ARTBOARD-MAP.md`.

---

## 5. Knowledge Popup — The Star Feature (§10.4, FR-501–507)

### 5.1 Geometry, Chrome & Integer Scaling
- **Logical Dimensions:** `640 × 480` logical pixels, integer-scaled when viewport allows and strictly clamped to `max-width: 90vw; max-height: 85vh` (`width: min(640px * var(--ui-scale), 90vw); max-height: 85vh;` — switches to near-fullscreen `96vw × 92vh` on `<768px` Explorer Lite while keeping identical dirt header, bevels, and button bar).
- **Header (`48px`):** Procedural dirt-texture background; left `32×32` procedural SVG block icon with gentle vertical bob (`±3px` over `2.2s`, static when `reduced_motion`); concept title in pixel display font (`≥16px`, white, `2px` shadow, ellipsis on overflow); right `24×24` beveled `✕` close button (`aria-label="Close popup (Esc)"`).
- **Inventory Tab Row:**
  - `📖 Learn` (always present).
  - `🗺 Mind Map` — **CONDITIONALLY RENDERED ONLY when `ku.mindmap_available == true` AND `mindmap != MindMapPayload::Skipped { .. }`** (FR-602/603). When skipped, the tab `<button>` is **completely omitted from the DOM** — never disabled, never empty, never a placeholder canvas!
  - `❓ Quiz` (present whenever `!ku.quiz_ids.is_empty()`).
  - Active tab merges seamlessly into the `#C6C6C6` Silver panel body (`padding-bottom` overlap erasing the seam).
- **Learn Tab Body:**
  - Reading-level badge (`GRADE 8` / `GRADE 5 · SIMPLER` / `LIKE I'M 5`) + optional Advancement Insight banner (when opened from an advancement toast/node, FR-702).
  - Friendly paraphrased text (`≤120` words, `16–18px`, `line-height: 1.55`, dark ink `#20202A` on `#C6C6C6` = `11.4:1` WCAG AAA).
  - **Wooden Sign Analogy Box:** `"💡 Think of it like… {ku.analogy}"` with beveled timber chrome.
  - Concrete example strip (`border-left: 4px solid #9B6A3C`).
  - **Provenance Chip (bottom-left):** `"📄 Based on pages {start}–{end} of your PDF"` (page numbers ONLY — zero source sentences, FR-207).
  - **Connection Hook Footer:** `"🧭 {ku.connection_hook}"` + `[WAYPOINT]` button (`FR-505`): resolves `ku.connection_target_ku_id` in `WorldManifest.placements` → sets the HUD/world 3D+2D compass beacon & announces `"Compass set to <target>"`!
  - Mandatory AI Disclosure footer: `emc_core::AI_DISCLOSURE_TEXT` (`"AI-generated study aid — verify with your source."`).
  - Optional P1 TTS button (`🔊 Read Aloud` via `web_sys::SpeechSynthesis`) & P1 `Ask the Librarian` drawer trigger.
- **Footer Button Row (MC Beveled Buttons):**
  1. `GOT IT! +25 XP` (XP-green tint `#4FA82E`, `#7FEF3F` hover) — once `ku_state >= Learned` (one-time 25 XP pool paid per `ADR-006`), renders `"✓ LEARNED"` (non-re-awarding, honest copy).
  2. `EXPLAIN SIMPLER` — calls `POST /api/kus/{id}/simplify` stepping `Grade8 → Grade5 → Eli5` (`FR-205`, cached locally in `KuCache` immediately). Once at `Eli5`, shows a small `"↺ Grade 8"` pill to switch back without inflating `simpler_used_count`.
  3. `TAKE QUIZ` — switches active tab to `Quiz` (and fetches `GET /api/quizzes/{quiz_id}` if not loaded).

### 5.2 Animation, Focus Trap, Single-Popup Guarantee & Exact Input Teardown (§13 Row 16)
- **One Popup at a Time (FR-501):** `PopupStore.active: RwSignal<Option<ActivePopup>>`. Opening a new popup (e.g., from a Mind Map node click or Guardian remediation) replaces the active state cleanly; background world-break inputs are ignored while `active.is_some()`.
- **Entrance Motion:** CSS `transform: scale(0.92) → scale(1.0)` over `120 ms` (`cubic-bezier(.2,.9,.25,1)`) + WebAudio `"pop"`. Under `reduced_motion`, appears instantly at `scale(1.0)` (`0 ms`).
- **Never Auto-Closes & Never Blocks `Esc`:** Zero auto-dismiss timers. Both `Esc` and `E` (when focus is NOT inside a text `<input>`/`<textarea>` such as the P1 Librarian box) close the popup.
- **Focus Trap:** On mount, saves `previous_focus`, moves focus into `#popup-close` (or popup heading `tabindex="-1"`), traps `Tab` / `Shift+Tab` cyclically across visible focusable descendants, and restores focus cleanly on close.
- **Exact Pointer-Lock & Movement Key Teardown (§13 Row 16 — "Popup during movement"):**
  ```rust
  pub fn on_popup_open(input: &mut InputController, sim: &mut WorldSimulation, doc: &web_sys::Document) {
      // 1. Pause world simulation & zero player velocity immediately
      sim.set_paused(true);
      sim.player.velocity = glam::Vec3::ZERO;
      sim.break_state.cancel(); // Abort any in-progress hold-to-break crack timer

      // 2. Clear ALL latched movement, jump, sneak, sprint, and mouse buttons
      input.clear_all_pressed_keys(); // W, A, S, D, Space, Shift, Ctrl, LMB, RMB -> false
      input.mouse_delta_accum = glam::Vec2::ZERO;

      // 3. Release browser pointer lock cleanly (ignore if already unlocked or 2D mode)
      if doc.pointer_lock_element().is_some() {
          doc.exit_pointer_lock();
      }
  }

  pub fn on_popup_close(input: &mut InputController, sim: &mut WorldSimulation) {
      // 4. Clear keys AGAIN on close in case a keyup occurred while focus was outside window
      //    or user held 'E'/'Esc' across close boundary (prevents stuck-key drift!).
      input.clear_all_pressed_keys();
      input.ignore_key_until_keyup(KeyCode::KeyE);
      input.ignore_key_until_keyup(KeyCode::Escape);
      sim.set_paused(false);
      // 5. Do NOT auto-request pointer lock without a user gesture (browsers reject it);
      //    next click on the 3D canvas re-acquires pointer lock seamlessly.
  }
  ```
- **Per-KU Tab Memory (FR-503):** `PopupStore` reads `ku_states.get(ku_id).last_active_tab` when reopening from Codex (clamping `Mindmap` back to `Learn` if `mindmap_available == false`, and normalizing legacy `PopupTab::Overview` to `Learn`), and emits `GameplayEventType::PopupTabChanged` on tab switch.
- **Open Latency `<150 ms` (FR-507 / NFR-04):** Served in `<10 ms` from `KuCache` pre-hydrated by `RegionDetailDto` + 20-block proximity Mind Map prefetch. On cold miss, opens shell immediately (`<16 ms`) with the **Enchanting-Glyph Skeleton** shimmer until data arrives.

---

## 6. Gameplay State Machines (§6.4, §20.6)

### 6.1 Exact New-Block Reveal State Machine (`FR-402`, `ADR-006`)
Implemented as a pure, unit-testable state machine in `crates/client-app/src/gameplay/reveal.rs` (zero DOM deps — tested in `wasm-bindgen-test` and native `cargo test`):

```rust
pub enum BreakRevealAction {
    /// First break of an untaught Knowledge Ore / Insight Crystal / Formula Plinth / Campfire
    OpenKuPopup { ku_id: String, optimistic_xp: u32, is_crystal: bool },
    /// Re-break of an already-discovered/learned/mastered ore: NEVER open popup!
    RebreakRewardOnly { ku_id: String, optimistic_xp: u32 }, // +2 XP up to MAX_REBREAK_XP_COUNT (5), else 0
    /// First break of an ordinary/chapter block TYPE within `region_id`
    OpenRegionMicroCard { region_id: String, block_type: String, optimistic_xp: u32 }, // +10 XP
    /// Subsequent break of an already-taught ordinary block type in `region_id`
    SilentBreak,
    /// Blocked (e.g., Insight Crystal with Wooden/Stone pickaxe, or unbreakable Bedrock/RuneDoor)
    Rejected { code: ErrorCode },
}

pub fn evaluate_block_break_reveal(
    block: &TargetBlock,
    progress: &PlayerProgressDto,
    session_rebreaks: &HashMap<String, u16>,
) -> BreakRevealAction {
    if block.is_unbreakable() {
        return BreakRevealAction::Rejected { code: ErrorCode::Forbidden };
    }
    if block.kind == BlockKind::InsightCrystal && !emc_core::tiers::can_break_insight_crystal(progress.tool_tier) {
        return BreakRevealAction::Rejected { code: ErrorCode::InsightCrystalRequiresIron };
    }
    if let Some(ku_id) = &block.ku_id {
        let already_known = progress.ku_states.contains_key(ku_id);
        if !already_known {
            let xp = if block.kind == BlockKind::InsightCrystal {
                emc_core::xp::XP_FIRST_BREAK_CRYSTAL
            } else {
                emc_core::xp::XP_FIRST_BREAK_ORE
            };
            return BreakRevealAction::OpenKuPopup { ku_id: ku_id.clone(), optimistic_xp: xp, is_crystal: block.kind == BlockKind::InsightCrystal };
        } else {
            let mut count = *session_rebreaks.get(ku_id).unwrap_or(&0);
            let (xp, _) = emc_core::xp::evaluate_ore_break_xp(true, &mut count);
            return BreakRevealAction::RebreakRewardOnly { ku_id: ku_id.clone(), optimistic_xp: xp };
        }
    }
    // Non-ore block: per-region per-block-type "already taught" check (INC-13, INC-22)
    let taught_in_region = progress
        .taught_block_types
        .get(&block.region_id)
        .map(|v| v.iter().any(|b| b == block.wire_name()))
        .unwrap_or(false);
    if !taught_in_region {
        BreakRevealAction::OpenRegionMicroCard {
            region_id: block.region_id.clone(),
            block_type: block.wire_name().to_string(),
            optimistic_xp: emc_core::xp::XP_FIRST_BREAK_MICRO_CARD,
        }
    } else {
        BreakRevealAction::SilentBreak
    }
}
```
> **Authoritative Reconciliation:** Immediately after executing the optimistic action, the client emits `GameplayEvent { event_type: BlockBroken, at, block, ku_id, region_id }` to `PUT /api/worlds/{id}/progress`. Server `EventOutcome` confirms/reconciles XP, `open_popup`, and any `new_advancements`.

### 6.2 Hold-to-Break Feel & Pickaxe Tier Speed Scaling (`FR-405`, `§9.2`)
- **State Machine:** `Idle → Cracking { target: [i32; 3], elapsed_ms: f32, duration_ms: f32, stage: u8 (1..=10) } → Broken`.
- **Duration Formula by `emc_core::ToolTier`:**
  - Base hardness: Dirt/Leaves/Wood `450 ms`, Stone/ChapterStone `700 ms`, Knowledge Ore `850 ms`, Insight Crystal `1100 ms`.
  - Tier speed multiplier: `Wooden = 1.0×`, `Stone = 1.45×`, `Iron = 2.0×`, `Diamond = 2.6×`.
- **Visual & Audio Feedback:** Each 10% progress increment advances `crack_stage (1..10)` in the shader/2D overlay and fires subtle chip particles + material crunch tick. On completion: full particle burst (colored from block's dominant palette token), break crunch sound, miniature 3D/2D item pop-out arcing into the active hotbar slot (`300 ms` parabolic arc, instant under `reduced_motion`). Moving crosshair off the target or releasing LMB resets `Cracking → Idle`.

### 6.3 Cozy Mode (`FR-403`) & Placement Rules (`FR-406`)
- **Cozy Mode (Default & Only Mode at MVP):** Zero health/hunger bars, zero hostile mobs, zero item loss. If `player.position.y < -4.0` (e.g., falling off a `FloatingIslands` edge), client gently fades/resets player position to the nearest unlocked `region.beacon_plaza` (fallback: `manifest.spawn`) with inventory/XP 100% intact and plays a soft chime + caption `"Returned safely to Beacon!"`.
- **Placement Validation (`FR-406`):**
  - Checks `emc_core::theme::is_block_placeable(selected_item)` (which permits decorative blocks AND `beacon_of_recall`, while strictly rejecting `knowledge_ore`, `insight_crystal`, `story_campfire`, `formula_plinth`, `rune_door`, `border_bedrock`, `quiz_chest`, `guardian_shrine`, `chapter_stone`, `lore_bookshelf`).
  - Note: We explicitly use `emc_core::theme::is_block_placeable` rather than `BlockKind::is_placeable_by_player` until the flagged `BeaconOfRecall` bug in `crates/core/src/blocks.rs` is fixed (§15).
  - Placing a `beacon_of_recall` emits `GameplayEventType::BeaconPlaced` (triggers Advancement #14 *Beacon Builder* + registers review point for P1 `FR-902`).

### 6.4 Default Remappable Keymap (`§20.6`, `FR-401`)

| Action | Default Binding | Notes / Conflicts Checked |
|---|---|---|
| Move Forward / Left / Back / Right | `W` / `A` / `S` / `D` | Remappable in `KeymapStore`; persisted in `PlayerProgressDto.settings.keymap` |
| Look | Mouse (Pointer Lock) | Keyboard fallback: Arrow keys pan/pitch camera for full keyboard-only loop (`NFR-09`) |
| Jump / Sneak / Sprint | `Space` / `ShiftLeft` / `ControlLeft` | Sneak prevents walking off ledges |
| Break / Place (or Interact) | `LMB` (hold) / `RMB` | Keyboard fallback: `Enter` (hold to break) / `F` (place/interact) |
| Hotbar Select | `Digit1`–`Digit9` / Mouse Wheel | Wraps cleanly 1↔9 |
| Codex (also closes Popup) | `KeyE` | Ignored when typing in an input field |
| World Map (P0) / Atlas (P1) | `KeyM` | Strictly follows PRD §20.6 (overrides ERP.html's `M=mute` collision) |
| Advancements Tree | `Tab` | `preventDefault()` while in gameplay so focus doesn't escape canvas |
| **Quick Quiz on Targeted Learned Ore** | `KeyQ` | If crosshair targets a Knowledge Ore whose KU is `Learned`/`Mastered`, opens Popup directly to `Quiz` tab! If untaught, shows gentle hint `"Mine this ore first to learn it!"` |
| Pause / Close Popup | `Escape` | Never blocked; closes topmost modal or opens Pause menu |
| Master Mute Toggle | Top-right HUD button (+ optional remap, default `KeyV` or unbound) | Always reachable via mouse or Pause menu without colliding with `M` |

---

## 7. HUD, Toasts, Advancement Tree, Mind Map & Codex (§10.3–10.6, FR-601–901)

### 7.1 World HUD (`§10.3`)
- **Top-Left:**
  - **Chapter-Colored Minimap (`132×92 px`):** Live Canvas2D render of surrounding chunks/regions colored by `theme.biomes[]`, player directional arrow, unlocked/locked Rune Door markers, and active purple/cyan Compass Waypoint pin (`FR-505`).
  - **Quest Tracker Panel:** Current region progress (`"Forest of Cells: learn 3/8"`), active compass target distance (`"Calvin Cycle · 24m NE"`), and P1 spaced-review badge (`"3 cards due"` from `GET /api/worlds/{id}/reviews/due`, `FR-903`).
- **Top-Right:**
  - **Always-Visible Master Mute Button (`🔊`/`🔇`, default ON at 60%)** + **Settings Gear (`⚙`)**.
  - **Advancement Toast Stack** anchored cleanly directly below top-right controls (`§10.3`).
- **Center:** Crisp `18×18 px` white pixel crosshair (`2px` arms, high-contrast blend), plus subtle bottom-center **Target Block Callout** when aiming at curriculum blocks (`"Knowledge Ore — Hold LMB to mine"` or `"Insight Crystal — Iron Pickaxe required"`).
- **Bottom-Center:**
  - **Green XP Bar (`#7FEF3F`) + Level Label (`Lv N`)** driven by `progress.xp_in_level / progress.xp_for_next_level` (`100 × level` per `ADR-006`).
  - **9-Slot Beveled Hotbar (`40×40 px` slots):** Slot 1 = current Pickaxe (`Wooden`/`Stone`/`Iron`/`Diamond` procedural sprite, glows briefly on upgrade), Slots 2–5 = collected decorative blocks, Slot 6 = Beacon of Recall, Slot 7 = Codex Book, Slot 8 = Compass (shows active waypoint direction), Slot 9 = spare decorative/utility slot.

### 7.2 Advancement Toasts & 22-Node Tree (`§10.5`, `FR-701–703`)
- **Toast Component (`ToastStack`):**
  - Dimensions: `320 × 64 px` min-height, dark beveled frame (`#3A3444 → #262231`, `2px #000` outline).
  - Content: Left `32×32` procedural icon, gold pixel `"Advancement made!"`, white advancement name, subtle `"Click for insight"` subline.
  - Timing: `200 ms` slide-in from right (instant under `reduced_motion`), **`5000 ms` dwell** (even under `reduced_motion` — never shorten reading time!), `mouseenter` / `focusin` pauses dwell timer cleanly.
  - **Strict FIFO Queue:** Max **3 visible stacked**; additional earned toasts wait in `VecDeque<AdvancementToast>` and slide in as visible slots free up (never dropped!).
  - **Click → Insight Popup (`FR-702`):** Clicking any toast opens `KnowledgePopup` pre-filled with the advancement's grounded `insight_text` (+ linked `insight_ku_ref` if present) and `AI_DISCLOSURE_TEXT`. Major advancements (`auto_open_modal == true` on `AdvancementToast`) auto-open the insight popup once the current popup closes (never interrupting mid-quiz).
- **Advancement Tree (`Tab` Modal):**
  - Dark deepslate canvas (`#2B2B33`) with chapter/progression roots and connecting pixel lines (`3px`, lit `theme.accent` when both endpoints earned, `#4A4756` when locked).
  - **3 Original Node Frames:** `Task` = square bevel (`68×68`), `Goal` = double-stepped beveled frame (`76×76`, gold accent), `Challenge` = spiked corner-crenellated frame (`80×80`, amethyst accent).
  - Earned nodes render full color + click opens Insight Popup; locked nodes render grayscale (`opacity: 0.32`) with purple-bordered (`#2D0A63`) hint tooltip showing unlock requirement.
  - **Progress Counters Bar:** `"Knowledge Ores {learned}/{total} · Mind Maps {maps} · Regions {unlocked}/{total_regions} · Advancements {earned}/22"`.

### 7.3 Mind Map & Atlas Renderer (`§10.6`, `FR-601–604`)
- **Skip Guarantee (`FR-602/603`):** Whenever `MindMapPayload::Skipped { .. }`, the Mind Map tab is absent from the DOM.
- **Deterministic Radial Tree Layout (`RadialLayoutEngine`):**
  - BFS from `center` node assigning ring depth `d ∈ 0..=3`.
  - Ring radii `R(d) = d × 128` (scaled to container); angular ordering sorted deterministically by `(parent_angle, node.id)` so layout is 100% identical across sessions.
  - Edges with `loops_back == true` render as dashed curved arcs carrying a small `"loops back"` badge (`§7.5`).
- **Minecraft-Styled SVG Primitives:**
  - Center node (`52×52`) = procedural `grass` block; branch nodes (`38×38`) = procedural `ore` / `crystal` / `plinth` / `sign` / `book` blocks mapped from `MindMapNodeStyle`.
  - Labels rendered on hanging wooden signs (`#96683A` with `#5B3D1F` border, `≤4` words).
  - Edges = pixel-dashed chain/rope lines (`#4AEDD9` / `theme.accent2`) with directional arrowheads and mini `#1B1922` edge-label plaques (`≤3` words).
- **Interactions:** Pointer drag-pan, wheel + pinch-zoom clamped to `0.5×–2.0×`, `+`/`−`/`Reset` keyboard-accessible toolbar buttons; clicking any node opens a `#2D0A63` purple-bordered **Mini Card** showing node title, mastery status, and `"Open popup"` button (which navigates to that node's KU popup!).
- **Atlas View (`FR-604`, P1 — M2):** Fullscreen `#15121E` canvas aggregating all world KUs from the Concept Graph: learned/mastered nodes render lit with full icons; unlearned neighbors render as **fogged dark silhouettes** (`deepslate` + `"?"` sign) so learners see the shape of what remains.
- **Pure-Rust Export (`FR-604`, `FR-1202`, P1):** `"Export PNG"` dispatches the standalone SVG (with procedural `<defs>` symbols + `AI_DISCLOSURE_TEXT`) to `emc-export-worker` (`resvg` + `tiny-skia`, `1×–3×` scale); `"Export JSON"` downloads serialized `MindMapPayload` matching §20.4.

### 7.4 Codex (`FR-901`, `E` Key)
- Inventory-styled Silver book modal (`#C6C6C6` body, dirt header).
- **Chapter Mastery % Headers:** Grouped by `WorldManifest.regions`, showing `"{region.name} — {mastered_or_learned_pct}% ({learned}/{total})"` with segmented green/gold mastery bar.
- **Search & Filters:** Instant client-side substring search over title/analogy/example + filter chips (`All`, `Discovered`, `Learned`, `Mastered`, `Due for Review [P1]`, region dropdown).
- **Card Grid:** Each discovered KU displays its procedural block icon, state badge (`Discovered` stone / `Learned` grass / `Mastered` gold), mastery progress bar, and page provenance chip. Clicking a card opens `KnowledgePopup` restoring `ku_states[id].last_active_tab` (`FR-503`).

---

## 8. State Management & Persistence (`FR-1001–1003`, NFR-10)

### 8.1 Reactive Signal Stores (`crates/client-app/src/state/`)
All global state lives in typed Leptos contexts using fine-grained `RwSignal`s (no monolithic store rerenders):
- `AuthStore`: `Option<AuthTokenDto>`, `device_fingerprint` (random UUID stored in IndexedDB/localStorage), `auth_kind` (`guest` vs upgraded account).
- `WorldStore`: `WorldManifest`, loaded `HashMap<RegionId, RegionDetailDto>`, `KuCache` (`HashMap<KuId, KnowledgeUnitDto>`), `MindMapCache` (`HashMap<KuId, MindMapPayload>`), `StreamingStatus` (tracks which regions are `streamed_ready`).
- `ProgressStore`: mirrors `emc_core::PlayerProgressDto` (`revision`, `position`, `yaw_pitch`, `total_xp`, `level`, `xp_in_level`, `xp_for_next_level`, `tool_tier`, `unlocked_regions`, `visited_regions`, `taught_block_types`, `ku_states`, `placed_blocks`, `hotbar`, `free_roam`, `guardian_passed`).
  - Optimistic helper methods call **`emc_core::xp::compute_level_progress`**, **`emc_core::tiers::evaluate_tool_tier`**, and **`emc_core::tiers::is_region_gate_unlocked`** directly — never hand-rolled formulas!
  - `reconcile(server: PlayerProgressDto)` atomically replaces local fields with authoritative server state and triggers pickaxe-upgrade or Rune-Door-dissolve effects whenever `server.tool_tier > prev.tool_tier` or `server.unlocked_regions.len() > prev.unlocked_regions.len()`.
- `PopupStore`, `AdvancementStore`, `SettingsStore`, `SyncStore` (`Online | Saving | Offline { queued_events: usize } | ConflictRecovering`).

### 8.2 Autosave, Offline Queue & Exact Resume (`ADR-F05`)
- **Guest Token Flow (`FR-1001`):** On first action needing API access (or landing mount in background), if no valid JWT exists in IndexedDB/localStorage, client calls `POST /api/auth/guest` with `device_fingerprint` and stores `AuthTokenDto`. One-click upgrade modal calls `POST /api/auth/merge` (supporting `age_bracket` + `guardian_consent_token` for minors per §11.5) and swaps in the merged JWT while preserving all worlds.
- **Continuous Autosave (`FR-1002`, `NFR-10`):**
  1. Every gameplay mutation appends a `GameplayEvent` (with unique client `event_id: Uuid`) to the IndexedDB `mutation_outbox` AND schedules a `250 ms` debounced `PUT /api/worlds/{id}/progress`.
  2. A `10_000 ms` `gloo_timers::callback::Interval` persists current `(position, yaw_pitch, hotbar)` and fires `GameplayEventType::SessionHeartbeat { local_hour }`.
  3. On `visibilitychange(hidden)` / `pagehide`, flushes to IndexedDB + sends `fetch(..., { keepalive: true })` so crash/refresh loses `≤10 s` of movement and `0` completed mutations.
- **Offline Mid-Session (§13 Row 14):** Failed `PUT`s keep events in `mutation_outbox`, flip `SyncStore` to `Offline`, and show the top-center wooden-sign banner `"Offline — progress saved locally"`. On `window.ononline` (or exponential retry), drains the outbox in ≤500-event batches to `PUT /api/worlds/{id}/progress`; server deduplicates `event_id`s and merges monotonically (CONTRACTS §6).
- **Exact Resume:** Reopening `/world/:id` hydrates instantaneously from IndexedDB snapshot, fetches `GET /api/worlds/{id}/manifest` (with `If-None-Match: ETag` → `304`) + `GET /api/worlds/{id}/progress`, and restores exact `position`, `yaw_pitch`, `hotbar`, `placed_blocks`, `xp/level/tier`, `ku_states` (including per-KU `last_active_tab`), and `unlocked_regions`.

---

## 9. Networking, SSE & Prefetch (`crates/client-app/src/net/`, `ADR-F05`)

- **Typed REST Client (`ApiClient`):** Wraps `gloo_net::http::Request` / `web_sys::fetch`, automatically injects `Authorization: Bearer <jwt>`, parses 4xx/5xx responses into `emc_core::SignErrorEnvelope` so every error renders in `SignErrorDialog` with localized title/body and `suggested_action` button (e.g., `enter_password` opens the in-memory password prompt; `retry_build` calls `POST /api/documents/{id}/retry`; `refetch_progress` resolves `409 REVISION_CONFLICT`).
- **Authenticated SSE Stream (`AuthEventStream`):** Uses `web_sys::fetch` + `ReadableStreamDefaultReader` (solving `EventSource`'s inability to attach `Authorization: Bearer` headers) to consume `GET /api/documents/{id}/events` with `Last-Event-ID` reconnection:
  - `stage_progress` → updates dirt progress bar, role badge (`"The Cartographer is mapping concepts…"`), and Coverage ticker.
  - `language_confirmation_required` → pauses on a Minecraft sign offering `"Build in English"` (`POST /api/documents/{id}/retry?force_english_teach=true`) or `"Cancel"`.
  - `spawn_ready` → fetches manifest + initial region `r1`, transitions smoothly into `/world/:world_id` while keeping a subtle HUD banner `"Streaming remaining chapters…"` as `region_ready` events stream in!
  - `region_ready` → marks `region.streamed_ready = true`, removes chunk-loading scaffolds, and prefetches chunks when nearby.
  - `build_error` → displays `SignErrorDialog` with `retryable` action; if `spawn_playable == true`, lets player keep exploring `r1`.
- **Neighbor-KU Prefetch (`<150 ms` Budget):**
  - Region load (`GET /api/worlds/{id}/regions/{rid}`) bulk-populates all region `KnowledgeUnitDto`s into `KuCache` immediately.
  - Proximity watcher prefetches `GET /api/kus/{id}/mindmap` (`max 2 concurrent`, only when `ku.mindmap_available == true`) for unlearned clusters within `20` blocks of player.

---

## 10. Accessibility Plan (P0, `FR-1102`, `FR-1103`, `NFR-09`)

Every P0 accessibility feature is built into the core CSS/engine architecture from M0 — never bolted on later:

1. **Readable-Font Toggle (`FR-1102`, P0):** `html[data-face="hyper"]` swaps `--px` from `Silkscreen` to `Atkinson Hyperlegible` across all headers, buttons, HUD chips, toasts, and SVG mind maps instantly.
2. **UI Scale `100%–150%` (`FR-1102`, P0):** Controlled via `--ui-scale` CSS variable (`1.0` to `1.5`, step `0.1`); all HUD, popup, Codex, and button dimensions scale proportionally while remaining clamped inside `90vw/85vh` with scrollable body.
3. **Colorblind Shape & Pattern Coding (`FR-1102/1103`, P0):**
   - Every curriculum block already has a distinct 16×16 silhouette (veins vs faceted crystal vs latched chest vs vertical beacon vs rune gate).
   - Enabling `Colorblind Patterns` toggles the 8-family high-contrast pattern shader mask (`cb_pattern_array`, `CbPatternFamily` 1–8) on 3D blocks, 2D Expedition Map tiles, and Mind Map SVG nodes — zero remesh cost.
   - Quiz feedback pairs color with explicit icons (`✓` / `✕`), text labels, and explanations — never color alone.
4. **Reduced Motion (`FR-1102`, `§10.9`, P0):** Auto-initializes from `window.matchMedia("(prefers-reduced-motion: reduce)")` and user toggle (`html[data-motion="off"]`). Every §10.9 motion becomes instant:
   - Popup scale `120ms` → instant (`0ms`), icon bob → off, wrong-answer `2px` shake → off (static border highlight), toast slide `200ms` → instant appear/disappear (full `5s` dwell preserved!), emissive pulse & glow → `0.0`, drifting motes → `0`, film grain → `0%`, item/XP fly → instant counter increment, Rune Door dissolve → instant vanish, panorama pan → static.
5. **Full Keyboard Path Through Primary Loop (`NFR-09`, P0):**
   - Landing upload (`Tab` → file picker button → `Enter`), World HUD (Arrow keys look/move + `Enter` hold-to-break + `F` interact/place + `1–9` hotbar + `Q` quick quiz + `E` Codex + `M` Map + `Tab` Advancements + `Esc` Pause), Knowledge Popup (full `Tab`/`Shift+Tab` focus trap, `ArrowLeft`/`ArrowRight` across tabs per WAI-ARIA `tablist` pattern, `Enter`/`Space` on buttons/options, `E`/`Esc` close).
6. **Captions Mode (`FR-1102`, DoD-16, P0):** Toggle in Accessibility Settings replaces/augments every §10.8 audio event with a crisp bottom-right visual caption pulse pill (`role="status" aria-live="polite"`, e.g., `[Knowledge Ore revealed!]`, `[★ Advancement made: Bookworm]`, `[✓ Correct! +5 XP]`) with directional indicator for in-world cues.
7. **WCAG 2.1 AA Compliance (`NFR-09`, P0):** All 2D UI text/control pairs verified `≥4.5:1` (normal text) and `≥3:1` (large text / UI components) in `docs/design-tokens.json`; `3px solid #FCDC5F` high-contrast `:focus-visible` outlines on every interactive element.
8. **Text-to-Speech (`FR-506`, P1 — M2):** Pure-Rust wrapper around `web_sys::SpeechSynthesis` + `SpeechSynthesisUtterance` reading the Learn tab (body + analogy + example) with Play/Pause/Stop toggle, rate control, and automatic cancellation on popup close or tab switch.

---

## 11. Audio Engine (`crates/client-engine/src/audio.rs`, §10.8, DoD-16)

- **Pure-Rust WebAudio Graph (`web_sys::AudioContext`):**
  ```text
  [Biome Ambience Synth (-18 LUFS)] ──► [Ambience Gain] ──┐
  [Procedural SFX Nodes (Osc/Noise)] ──► [SFX Gain] ──────┼──► [Popup Duck Gain] ──► [Master Gain (0.60)] ──► [Destination]
  ```
- **Autoplay Policy Compliance:** `AudioContext` initializes lazily on first user gesture (click/keydown), resuming cleanly if `suspended`.
- **Instant Master Mute (`DoD-16`):** Clicking the always-visible top-right `🔊`/`🔇` HUD button sets `master_gain.gain().set_value_at_time(0.0, now)` — **instantaneous (`<10 ms`) silence** across ambience and all active SFX, persisted in settings. Default state: **ON at 60%** (`0.60`).
- **Original Assets Only (`§14`):** All P0 SFX and biome ambience are synthesized in Rust (recipes logged in `docs/ASSET-MANIFEST.md` §3). The Advancement chime is an original rising A-major 3-note triangle triad (`E5 → A5 → C#6`) — explicitly NOT Minecraft's chime. Every sound event also emits an `AudioCaptionEvent` into the HUD Captions store when Captions Mode is enabled.

---

## 12. Responsive Layout Strategy (`§10.10`, `FR-404`)

| Viewport Tier | Breakpoint | Priority | HUD & Controls Behavior | Popup & Render Behavior |
|---|---|---|---|---|
| **Desktop** | `≥1024 px` | **P0** | Full §10.3 HUD (Minimap, Quest Tracker, 9-slot Hotbar, XP Bar, Top-right Mute + Gear). Keyboard + Mouse pointer lock. | `640×480` logical integer-scaled (`≤90vw/85vh`). View distance `6` chunks, DPR cap `2.0`. |
| **Tablet / Compact** | `768–1023 px` | **P0 layout / P1 touch** | Compact HUD (smaller minimap, tighter hotbar `36px` slots, collapsible Quest Tracker). Auto-detects coarse pointer (`pointer: coarse`) to mount virtual touch joystick + look zone + Break/Place buttons (`FR-404`, P1). | `640×480` clamped to `90vw/85vh`. View distance `4–6` chunks, DPR cap `1.5`. |
| **Explorer Lite** | `<768 px` | **P1 (M2)** | Simplified HUD (minimap hidden behind `M` button, 5 visible hotbar slots + quick-cycle, larger `48px` touch targets). | **Near-fullscreen popup (`96vw × 92vh`) keeping identical Minecraft dirt header, silver bevels, tabs, and action buttons.** View distance `3` chunks, DPR cap `1.25`, glow/grain/motes off, `≥30 fps` floor. |

---

## 13. Performance Plan, Bundle Budgets & 30-Minute Soak (`NFR-03/04/06`, `DoD-19`)

### 13.1 Concrete Performance & Size Budgets

| Metric | Requirement | Budget / Target | Measurement Method |
|---|---|---|---|
| **Landing Initial Transfer** | NFR-06 (`<2 s` TTI on 4G ~1.6 Mbps) | **`≤420 KB` Brotli total** (`index.html` 3 KB + CSS 12 KB + Silkscreen/Atkinson WOFF2 62 KB + `emc-client.wasm` ≤340 KB Brotli) | CI `trunk build --release` size gate + Lighthouse/WebDriver synthetic 4G throttle |
| **3D Engine + Mesher Worker** | NFR-06 / NFR-03 | `emc-mesher-worker.wasm ≤120 KB` Brotli; **`wgpu` GPU adapter init deferred until entering `/world/:id`** (never blocks Landing TTI!) | Performance marks `nav_start → landing_interactive` (`<2.0 s`) & `world_route → first_frame` (`<1.2 s`) |
| **Lazy Export Worker (`resvg`)** | FR-604 / FR-1202 / FR-1203 | `emc-export-worker.wasm ≤550 KB` Brotli — **0 KB on landing/gameplay**, loaded on first PNG export click | Network waterfall audit |
| **Frame Rate** | NFR-03 | **60 fps** (`≤16.6 ms` frame, `≤4 ms` main-thread CPU) iGPU @1080p; **≥30 fps** (`≤33.3 ms`) Lite floor; **0 quality drop on look/drag** | In-engine `FrameBudgetMonitor` + M0 128×128 benchmark harness |
| **Popup Open Latency** | NFR-04 / FR-507 | **`<150 ms`** (target `<15 ms` from `KuCache`) | `performance.now()` delta from `BreakRevealAction::OpenKuPopup` to popup first paint |
| **30-Minute Soak** | DoD-19 | **Zero leaked listeners, zero duplicate `rAF` loops, JS/WASM heap growth `<5%` after warmup**, autosaves intact | Automated 30-min soak WebDriver script sampling `performance.memory` / `wasm_memory.buffer.byteLength`, active listener counts, and chunk pool high-water marks |

### 13.2 WASM Size Optimization Checklist
- Cargo `[profile.wasm-release]`: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
- Post-link `wasm-opt -Oz --enable-bulk-memory --enable-simd` via `Trunk.toml`.
- Keep `resvg`/`tiny-skia`/`fontdb` strictly in `crates/client-export` (never linked into `crates/client-app`).
- Keep `wgpu` shader compilation (`naga` WGSL) lean by compiling a single unified voxel uber-shader (opaque + cutout + emissive + crack + CB mask via pipeline constants).
- Pre-compress static assets (`.br` and `.zst`) with immutable content hashes (`Cache-Control: public, max-age=31536000, immutable`).

### 13.3 Zero-Leak Discipline for 30-Minute Soak (`DoD-19`)
- Every DOM event listener (`keydown`, `keyup`, `pointerlockchange`, `resize`, `online`, `offline`, `visibilitychange`) is wrapped in `gloo_events::EventListener` and registered with Leptos `on_cleanup(...)` — **zero `.forget()` calls allowed** (enforced via Clippy/grep CI rule!).
- Exactly **one** `requestAnimationFrame` handle stored in `WorldCanvasHost`, cancelled on `on_cleanup` via `cancel_animation_frame`.
- `WorldRenderer::dispose()` explicitly destroys `wgpu::Buffer`/`wgpu::Texture` pools and terminates `emc-mesher-worker` handles when leaving `/world/:id`.
- Unloaded chunks beyond `view_distance + 2` recycle their GPU arena slots (LRU pool) so walking back and forth for 30 minutes keeps GPU and linear memory strictly flat.

---

## 14. Pure-Rust Testing Strategy (`wasm-bindgen-test` + `thirtyfour` + Visual Diff)

All automated tests are written in **100% Rust** (zero Playwright/Jest/Node required):

### 14.1 Unit & Component Tests (`cargo test` + `wasm-bindgen-test --headless --chrome --firefox`)
- `gameplay::reveal::tests`: verifies FR-402 exact reveal machine (5× re-break of same KU = 1 popup + 4× `+2 XP` + 0 extra popups; per-region first-break non-ore micro-card; Insight Crystal blocked below Iron, allowed at Iron+).
- `ui::popup::tests`: verifies FR-602/603 Mind Map tab completely absent from DOM on `MindMapPayload::Skipped`, present on `Available`; verifies per-KU tab restoration (FR-503); verifies `Got it! +25 XP` → `"✓ Learned"` transition; verifies pointer-lock release & movement key teardown on open/close (§13).
- `state::progress::tests`: verifies optimistic XP/level/tier mirror matches `emc_core::xp` & `emc_core::tiers` identically and reconciles cleanly with authoritative `ProgressSyncResponse` & `409 REVISION_CONFLICT`.
- `mesher::tests` & `atlas::tests`: verifies RLE decode matches `crates/worldgen::chunks::encode_rle`, greedy mesh quad reduction (`>70%` fewer quads vs naive face meshing), AO symmetry, and deterministic procedural atlas SHA-256 hashes per theme/seed.
- `export::tests`: verifies `resvg` + `tiny-skia` rasterizes Mind Map SVG and Guardian Certificate SVG into non-empty valid PNGs containing `AI_DISCLOSURE_TEXT`.

### 14.2 All-Rust Browser E2E Suite (`thirtyfour` WebDriver over `chromedriver` / `geckodriver`)
Runs against a real local `emc-server` (`EMC_LLM_PROVIDER=mock`, serving `fixtures/pdfs/*`) + Trunk dist bundle, covering every client-owned §17 DoD item with **zero console errors**:
1. **Golden Learning Loop E2E:** Upload `photosynthesis_50p.pdf` → SSE build + Coverage Report → enter world → break Knowledge Ore → popup `<150 ms` → Explain Simpler (`8→5→eli5`) → Mind Map pan/zoom + node click → Quiz correct & wrong paths → `Got it! +25 XP` → re-break 5× (0 extra popups) → Advancement toast click → Codex search/filter/reopen tab → refresh page & assert exact resume → Rune Door unlock at 60% & Free Roam toggle → Iron upgrade & Insight Crystal → Guardian fail (2 weak KUs) & pass (fireworks + `resvg` Certificate PNG download).
2. **Mind Map Skip E2E (`FR-602 AC`):** Upload `narrative_prose.pdf` → verify zero Mind Map tab elements exist anywhere in DOM across all KUs.
3. **Accessibility & Audio E2E (`DoD-16/17`):** Verify Mute silences master gain (`0.0`), Captions Mode emits visual pulse pills, Reduced-Motion sets `data-motion="off"` and zeroes glow/grain/motes, Readable-Font switches to Atkinson, CB Pattern toggles mask, and keyboard-only traversal (`Tab`/`Enter`/`Esc`) completes a full KU learn+quiz cycle.
4. **No-WebGL2 Fallback E2E (`DoD-18`):** Launches headless Chromium with `--disable-webgl --disable-webgl2` → asserts automatic fallback to `ExpeditionMap2dRenderer`, no uncaught errors, and completes break → popup → quiz → advancement → autosave in 2D mode!
5. **Offline & Reconnect E2E (§13 Row 14):** Uses Chrome DevTools Protocol via `thirtyfour` to toggle offline mid-session → verifies `"Offline — progress saved locally"` banner, breaks ore + clicks Got it, restores network → asserts `PUT /progress` syncs with zero duplicate XP.
6. **30-Minute Soak Job (nightly CI):** Automated movement + block-break + popup-open/close + region-crossing loop verifying flat WASM heap, zero leaked listeners, and intact autosaves.

### 14.3 Pure-Rust Screenshot-Diff Visual Checks
- `thirtyfour` captures deterministic PNG screenshots (`1280×720` Desktop, `820×1180` Tablet, `390×844` Lite) of Landing, HUD, Knowledge Popup (Learn/Mind Map/Quiz), Advancement Toast/Tree, Codex, and 2D Expedition Map using fixed seed `9F27C0DE` and `reduced_motion = true`.
- A pure-Rust comparator (`image` crate perceptual/pixel diff, threshold `≤0.2%` pixel delta) diffs against golden baselines committed in `tests/visual-golden/` (updating via `UPDATE_GOLDEN=1`).

---

## 15. Flagged Contradictions (PRD ↔ ERP ↔ `crates/core`) & Backend Requirements

Per quality bar, every contradiction discovered across `PRD.md`, `ERP.html`, and the existing Rust backend (`crates/core`, `crates/worldgen`, `crates/server`) is **explicitly flagged**, not silently papered over:

### 15.1 Flagged PRD ↔ ERP ↔ Core Contradictions

| ID | Source A | Source B | Impact & Explicit Handling |
|---|---|---|---|
| **CON-F01** | `PRD §10.1`: Pixel text always `≥16px` effective | `ERP.html` CSS: `.btn` `11px`, `.ptab` `9.5px`, `.phead .pt` `13px`, `.toast .tt` `9.5px` | **Follow PRD §10.1 (`≥16px` effective)** in production client for WCAG 2.1 AA; preserve ERP visual ratios at `16px` base. |
| **CON-F02** | `PRD §10.4`: Popup `max 90vw / 85vh`, Learn body `16–18px` | `ERP.html` CSS: `max-width 92vw / 88vh`, `.pbody p` `15px` | **Follow PRD §10.4** (`90vw/85vh`, `16–18px`). |
| **CON-F03** | `PRD FR-701 / §10.5`: Toast 5s dwell, max 3 visible, rest **queued politely** | `ERP.html`: Drops oldest toast when >3; shortens dwell to `3.5s` in reduced-motion | **Follow PRD FR-701**: true FIFO queue (never drop toasts) and full `5000ms` dwell in reduced-motion (disable slide only). |
| **CON-F04** | `PRD §20.6`: `M` = Atlas/World Map; Mute is HUD top-right button | `ERP.html` line 2220: `M` key toggles master mute | **Follow PRD §20.6** (`M` = Map/Atlas; Mute is HUD button + optional remappable key). |
| **CON-F05** | `PRD FR-205` & `crates/core::ReadingLevel::next_simpler`: `8 → 5 → eli5` (saturates) | `ERP.html`: `Explain Simpler` button cycles `8 → 5 → eli5 → 8` | Step `8 → 5 → eli5` via API; show separate `"↺ Grade 8"` pill once at `eli5` so returning to Grade 8 doesn't inflate `simpler_used_count`. |
| **CON-F06** | `PRD FR-604` (Atlas is **P1**) vs `PRD FR-401 / §10.4` (`M` key & "Open in Atlas" in P0 popup; `INC-08`) | `ERP.html` AB-16 flags `INC-08` | In **M1 (P0)**, `M` opens the 2D Expedition World Map overview and `"Open in Atlas"` button is feature-flagged off; in **M2 (P1)**, `M` enables the tabbed World Map + Knowledge Atlas (`FR-604`). |
| **CON-F07** | `PRD FR-406` & `crates/core/src/theme.rs::is_block_placeable` allow placing `beacon_of_recall` | `crates/core/src/blocks.rs::BlockKind::is_placeable_by_player()` returns **`false`** for `BeaconOfRecall` | **Backend/Core Fix Required (M0):** Remove `BeaconOfRecall` from `is_curriculum_block` or explicitly allow it in `is_placeable_by_player()`. Client uses `theme::is_block_placeable` in the interim. |
| **CON-F08** | `PRD §9.3` & `docs/CONTRACTS.md §7`: 22 advancements (`adv_01_education` "Getting an Education" +20 … `adv_22_world_mastered` +100) | `crates/core/src/advancements.rs`: `ADVANCEMENT_CATALOG` has divergent slugs/names/XP (`first_break` +10 … `all_mastered` +1000) | **Backend/Core Fix Required (M1):** Reconcile `crates/core/src/advancements.rs` with `PRD §9.3` / `CONTRACTS.md §7`. Client renders whatever server returns via `GET /api/worlds/{id}/advancements` (never hardcodes catalog strings). |
| **CON-F09** | `docs/openapi.yaml` & `PRD §10.4`: `last_active_tab ∈ [learn, mindmap, quiz]` | `crates/core/src/schemas.rs`: `PopupTab` defaults to `Overview` (extra 4th variant) | **Backend/Core Fix Required (M1):** Change `#[default]` to `PopupTab::Learn` and deprecate/remove `Overview`. Client maps `Overview → Learn` defensively. |
| **CON-F10** | `PRD §8.3`: 9 distinct curriculum/world blocks + biome terrain | `crates/worldgen/src/chunks.rs`: emits only 9 basic palette strings, mapping ALL curriculum coordinates to `"knowledge_ore"` | **Backend/Worldgen Fix Requested (M1):** Emit exact block names (`insight_crystal`, `quiz_chest`, `beacon_of_recall`, `rune_door`, `chapter_stone`, `lore_bookshelf`, `story_campfire`, `formula_plinth`, biome surfaces) in chunk RLE. Client includes a deterministic `WorldManifest` overlay pass so rendering is accurate even before `chunks.rs` is expanded. |
| **CON-F11** | `PRD §11.1` / `ERP.html` AB-13: React + TS + Three.js | Hard Constraint: 100% Rust/WASM (Leptos + `wgpu`) | Superseded cleanly by `ADR-F01`. |

### 15.2 Backend & Hosting Requirements List
1. **Static Asset Hosting & Compression (`NFR-06`):** Serve `dist/` from CDN or `emc-server` fallback (`tower_http::services::ServeDir` with SPA fallback to `index.html`) with `Content-Type: application/wasm`, Brotli + Zstd pre-compressed variants, and `Cache-Control: public, max-age=31536000, immutable` on Trunk content-hashed files.
2. **COOP/COEP Headers NOT Required for P0 (`ADR-F02`):** Dedicated `gloo-worker` pool avoids `SharedArrayBuffer`, preserving OAuth popups and S3 presigned export downloads without CORP header breakage. (Documented optional COOP/COEP headers only if P2 ever adopts `wasm-bindgen-rayon`.)
3. **CORS & `Last-Event-ID` Header Allowance:** Production CORS config must explicitly allow `Authorization`, `Content-Type`, `Last-Event-ID`, `If-None-Match`, and expose `ETag` and `Retry-After` (and `X-Emc-Debug-Clock-Offset-Secs` in non-prod test envs).
4. **SSE Streaming & Optional Ticket (`ADR-F05`):** Client uses authenticated `fetch` `ReadableStream` against existing `GET /api/documents/{id}/events` (zero backend change required for M1); note `routes.rs` currently computes `run_build` synchronously inside `POST /api/documents` before returning `202` — backend must move `run_build` to background `apalis` task so `POST /api/documents` returns `202` immediately and SSE streams live `stage_progress` → `spawn_ready` → `region_ready` frames!
5. **Prefetch Support:** Keep `RegionDetailDto.kus` inline (already implemented!) and consider adding optional `GET /api/worlds/{id}/regions/{rid}/mindmaps` batch endpoint in M2 to cut proximity prefetch requests for Atlas/dense chapters.
6. **Core Crate Reconciliation (M0/M1):** Resolve `CON-F07` (`BeaconOfRecall` placeability), `CON-F08` (`ADVANCEMENT_CATALOG` parity with §9.3), `CON-F09` (`PopupTab::Learn` default), and `CON-F10` (`chunks.rs` full §8.3 palette).

---

## 16. Milestones Aligned to PRD §16 (M0 / M1 / M2)

| Milestone | Duration | Frontend Scope & Deliverables | Exit Criteria |
|---|---|---|---|
| **M0 — Spike** | Weeks 1–2 | Workspace crates (`client-engine`, `client-worker`, `client-app`), Trunk build, procedural 16×16 atlas (`emc_engine::atlas`), off-thread `gloo-worker` greedy mesher, `wgpu` 3D renderer (WebGPU + WebGL2) + `ExpeditionMap2dRenderer` skeleton, single `rAF` + pointer-lock camera, hardcoded `photosynthesis_50p.pdf` manifest → break ore → styled Knowledge Popup prototype. | 128×128×64 world runs at **60 fps** on integrated GPU @1080p; WebGL2 + no-WebGL2 2D boot verified; `emc-core` shared with zero duplicate DTOs; `wasm-opt` bundle budget tracked. |
| **M1 — MVP (All P0)** | Weeks 3–8 | Complete P0 screens (Landing/Upload + password/dedupe signs, SSE Building World + Coverage ticker, World HUD, full §10.4 Knowledge Popup w/ Learn + Mind Map + Skip Rule + Quiz + Explain Simpler + Waypoint, FIFO Toasts + 22-node Advancement Tree, Codex, Pause/Settings + Key Remaps + Free Roam, World Library, Guardian Shrine + Fireworks + `emc-export-worker` `resvg` Certificate PNG, Guest Auth + Merge, IndexedDB offline queue + 10s autosave, P0 Accessibility: Atkinson toggle, 100–150% UI scale, 8-family CB patterns, reduced-motion, keyboard loop, captions, WebAudio synth + instant mute, full 2D Expedition Map P0 parity). | All 20 §17 DoD items pass in `thirtyfour` Rust E2E (including no-WebGL2 fallback & 30-min soak); Landing TTI `<2 s` on 4G; popup `<150 ms`; zero console errors; Art/Audio Audit DoD-20 passes. |
| **M2 — Beta (All P1)** | Weeks 9–12 | P1 features behind feature flags: Full Knowledge Atlas (`FR-604`, fogged silhouettes + `resvg` PNG export), Mind Map PNG/JSON export (`FR-1202`), Study Sheet MD/PDF download (`FR-1201`), Ask the Librarian NPC & drawer (`FR-904`), Beacons of Recall SM-2 review UI & beam urgency (`FR-902/903`), Browser TTS (`FR-506`), Tablet touch controls + `<768px` Explorer Lite preset (`FR-404`), 5-theme selector (`FR-307`), Day/Night cosmetic cycle (`FR-407`), Difficulty mode UI (`FR-206`), Streaks (`FR-706`), Arabic RTL layout + `IBM Plex Sans Arabic` (`FR-106`, `NFR-12`). | Efficacy study telemetry live; P1 E2E & RTL visual-diff suites pass; crash-free sessions `≥99%`; Lite floor `≥30 fps` on low-end tablet/mobile. |
| **Post-Launch (P2)** | Post-M3 | Teacher Classroom Dashboard (`/classroom/:code`), shared read-only assignment links, cosmetic unlocks (`FR-707`), optional `wasm-bindgen-rayon` for `>256×256` Expeditions. | Per separate P2 PRDs. |

---

## 17. Risk Register & Top 5 Frontend Risks

### Full Risk Register Summary
- **R-01:** `wgpu` WebGL2 backend performance & shader quirks on Safari / Intel integrated GPUs (High impact).
- **R-02:** WASM bundle bloat (`wgpu` + `leptos` + `resvg`) breaching NFR-06 `<2 s` TTI on 4G (High impact).
- **R-03:** Off-main-thread meshing latency, worker startup overhead, or halo-copy GC stalls during rapid mining/streaming (Medium-High impact).
- **R-04:** Rust/WASM browser ecosystem gaps (Pointer Lock + keyboard edge cases across Safari/Firefox, IndexedDB private-mode quotas, WebDriver WebGL2 CI flakiness) (Medium impact).
- **R-05:** `crates/core` & backend contract drift (`CON-F07..F10`: `ADVANCEMENT_CATALOG`, `BeaconOfRecall`, `chunks.rs` palette, synchronous `POST /documents`) stalling M1 integration (Medium-High impact).
- **R-06:** Font/audio IP & licensing slip or accidental Mojang visual similarity failing DoD-20 art audit (Low likelihood / High legal impact — mitigated by 100% procedural textures + WebAudio synth + OFL font audit log).
- **R-07:** 30-minute soak memory leaks in GPU buffers, SVG DOM, or `wasm-bindgen` closures (Medium impact — mitigated by RAII `gloo_events`, GPU arena pooling, and automated soak CI).

### Top 5 Risks (Executive Summary)

1. **`wgpu` WebGL2 Performance & Compatibility on Integrated GPUs / Safari (`NFR-03`, `NFR-08`)**
   - *Why it matters:* WebGPU is not universally enabled across all student laptops/tablets; `wgpu`'s WebGL2 (`glow`) path translates WGSL→GLSL and has stricter uniform/texture limits and higher draw-call overhead than WebGPU.
   - *Mitigation:* Enforce a single 8-byte packed `VoxelVertex`, `texture_2d_array` (`sampler2DArray`, native in WebGL2), greedy meshing (`>70%` quad reduction), chunk frustum culling, pooled GPU arena buffers (`<120` draw calls/frame), and M0 spike benchmarks on real Intel iGPU + Safari WebGL2 — with the first-class P0 2D Expedition Map as an instant safety net.
2. **WASM Bundle Size Breaching NFR-06 (`<2 s` TTI on 4G)**
   - *Why it matters:* Linking `wgpu`, `leptos`, `resvg`, and fonts into a single `.wasm` easily exceeds `1.5–2.5 MB` Brotli (~8–12 s on 4G).
   - *Mitigation:* Hard `≤420 KB` Brotli CI budget on the initial landing load: split `resvg` + `tiny-skia` + embedded TTF into lazy `emc-export-worker` (`0 KB` on landing), split greedy mesher into `emc-mesher-worker`, defer `wgpu` initialization until `/world/:id`, compile with `opt-level="z"`, fat LTO, `wasm-opt -Oz`, Brotli/Zstd, and subsetted OFL WOFF2 fonts (`~62 KB`).
3. **Worker Strategy & Main-Thread Stalls During Streaming / Rapid Block Breaking (`ADR-F02`)**
   - *Why it matters:* Main-thread greedy meshing causes `20–60 ms` hitches; conversely, `wasm-bindgen-rayon` forces nightly Rust + COOP/COEP headers that break OAuth popups and S3 presigned URLs.
   - *Mitigation:* Dedicated `gloo-worker` pool (1–4 workers) on stable Rust transferring `18×18×64` halo slabs and zero-copy `Uint8Array` mesh buffers, with per-chunk monotonic `generation` cancellation and edit-priority queuing so block edits remesh in `<4 ms` without blocking `rAF`.
4. **Rust/WASM Browser Ecosystem & Input-Teardown Edge Cases (`§13`, `DoD-16/19`)**
   - *Why it matters:* Browser differences in Pointer Lock release, `keyup` events lost while focus shifts to a modal, Safari `AudioContext` autoplay suspension, and `EventSource` lacking `Authorization` headers routinely cause subtle bugs in WASM games.
   - *Mitigation:* Explicit double-clear input teardown on popup open AND close (`§5.2`), pure-Rust `fetch` `ReadableStream` SSE (`ADR-F05`), RAII `gloo_events` (zero `.forget()` leaks), IndexedDB with `localStorage` private-browsing fallback, and automated `thirtyfour` WebDriver E2E covering desktop, no-WebGL2, offline, and 30-min soak.
5. **Existing `crates/core` / Backend Drift (`CON-F07..F10`) & Asset/Trademark Compliance (`§14`)**
   - *Why it matters:* `crates/core/src/advancements.rs` currently diverges from `PRD §9.3`/`CONTRACTS.md §7`, `BlockKind::is_placeable_by_player()` blocks `BeaconOfRecall` (conflicting with `FR-406`), `chunks.rs` lacks full §8.3 block palettes, and `POST /api/documents` currently blocks synchronously instead of streaming live SSE.
   - *Mitigation:* Land the 4 scoped `crates/core`/`worldgen`/`server` alignment fixes in M0/early-M1, keep the client resilient via server-driven advancement rendering + manifest chunk overlays, and enforce the `docs/ASSET-MANIFEST.md` DoD-20 zero-Mojang audit gate in CI (plus Legal public-name review per §14).
