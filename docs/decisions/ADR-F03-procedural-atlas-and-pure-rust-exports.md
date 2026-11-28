# ADR-F03: Procedural 16×16 Texture Atlas & Pure-Rust SVG→PNG Exports (`resvg` + `tiny-skia`)

- **Status:** Accepted
- **Date:** 2026-11-23
- **Related:** PRD §8.3, §10.1, §10.6, §14, FR-604, FR-1102/1103, FR-1202, FR-1203, DoD-20; ERP.html texture engine; `docs/design-tokens.json`; `docs/ASSET-MANIFEST.md`

## Context

Two product and visual invariants sit at the heart of E-Minecraft:
1. **Zero Mojang/Microsoft assets (§14, DoD-20) & Pure-Geometry Textures (ERP.html):** ERP.html demonstrates that all 16×16 block textures, pickaxe sprites, 10-stage crack overlays, and pixel display letterforms can be generated deterministically as pure geometry from palette tokens + a deterministic seed (`9F27C0DE`). Loading external PNG texture packs adds network round-trips, licensing audit surface, and divergence between 3D blocks, 2D Expedition Map tiles, HUD icons, and Mind Map SVG nodes.
2. **Pure-Rust SVG→PNG Exports (FR-604, FR-1202, FR-1203):** Learners must export Minecraft-styled Mind Maps (PNG + JSON), full Atlas views (PNG), and "World Mastered" Certificates (PNG) — plus optional Design-Token / state snapshots — with 100% Rust logic (no hand-written JS `canvas.drawImage(svgImg)` pipeline, which also suffers from cross-browser SVG filter/font tainting bugs in Safari and Firefox).

## Decision

### 1. Single Token-Driven Procedural Texture Atlas (`emc_engine::atlas`)
- **Pure-Rust Generator:** At world entry (and theme change), `emc_engine::atlas::AtlasBuilder` synthesizes a single **2D Texture Array (`wgpu::TextureDimension::D2`, `depth_or_array_layers = 64`)** (or packed `512×512` atlas with 1-px gutter / nearest-neighbor sampling on WebGL2 where array textures have shader constraints — **WebGL2 supports `sampler2DArray` natively in GLSL ES 3.00!**, eliminating texture bleeding on greedy-meshed tiled quads!).
- **Texture Scale Parameter (ERP.html):** Logical base resolution is `16×16` texels per face, scaled by `texture_scale ∈ [2..=8]` (default `4×` → `64×64` crisp nearest-neighbor tiles for crisp 2D UI icons and optional high-DPI detail/pattern overlays; 3D voxel sampling uses `FilterMode::Nearest` on `16×16` base layers + a dedicated `16×16` emissive mask array + an 8-layer `16×16` colorblind pattern mask array + a 10-layer `16×16` crack overlay array).
- **Single Source of Truth Across 3D, 2D, and SVG:** The exact same Rust recipe functions in `emc_engine::atlas::recipes` emit:
  - `Rgba8UnormSrgb` pixel buffers for `wgpu` 3D textures and 2D Expedition Map `ImageBitmap`/`Canvas2D` tiles, AND
  - Crisp run-length-merged `<rect>` `<symbol id="tex-...">` SVG strings for Mind Map nodes, Knowledge Popup 32×32 animated block icons, Advancement Toasts, and `resvg` exports!
- **Deterministic Cosmetic Seeding:** Uses `ChaCha20Rng::seed_from_u64(recipe_salt ^ world_seed)` so textures are deterministic across browsers and never rely on `Math.random()`.

### 2. Pure-Rust SVG→PNG Rasterization (`resvg` + `tiny-skia` in Lazy WASM Worker)
- **Crate Selection:** `resvg 0.44` + `tiny-skia 0.11` + `usvg 0.44` (with `fontdb` loading ONLY our bundled subset of `Atkinson Hyperlegible` WOFF/TTF bytes for body text; pixel headings are emitted as pure 5×7 `<rect>` vector geometry directly from `emc_engine::pixel_font`, matching ERP.html so headings NEVER depend on system fonts!).
- **Bundle Size Protection (NFR-06 `<2 s` TTI):** `resvg` + `tiny-skia` + embedded font bytes add ~380–550 KB gzipped WASM. Putting them in the main `emc-client` binary would blow the landing TTI budget. Therefore, `resvg` + `tiny-skia` live in a **separate lazy-loaded WASM worker (`crates/client-export`)**, instantiated on first click of any PNG export action (Mind Map PNG, Atlas PNG, Certificate PNG) and cached in browser HTTP cache thereafter.
- **Export Flow (Zero JS):**
  1. Main thread builds the canonical standalone SVG XML string in Rust (including `AI_DISCLOSURE_TEXT = "AI-generated study aid — verify with your source."`).
  2. Posts `{ svg_xml, scale: 1 | 2 | 3, max_dim: 16000 }` to `emc-export-worker`.
  3. Worker parses via `usvg::Tree::from_str`, rasterizes via `resvg::render` into `tiny_skia::Pixmap`, encodes PNG via `pixmap.encode_png()`, and transfers `Uint8Array` back to main thread.
  4. Main thread triggers download via `web_sys::Blob` + `Url::create_object_url_with_blob` + synthetic `<a download>` click, revoking the object URL after 3 s.
- **Parity with Server Exports (`POST /api/worlds/{id}/export`):**
  - **Client-side (`resvg` WASM worker):** Mind Map PNG (FR-1202), Atlas PNG (FR-604), World Mastered Certificate PNG (FR-1203 / P0 DoD-15), SVG, Mind Map JSON, and `design-tokens.json` — instant, works offline, captures live theme/CB-pattern/zoom state.
  - **Server-side (`POST /api/worlds/{id}/export`):** Study Sheet Markdown & styled multi-page PDF (`study_sheet_md`, `study_sheet_pdf`, FR-1201 P1) and shareable server-signed Certificate URLs.

## Consequences

- **Zero Mojang IP exposure** — every pixel of every block, crack, pickaxe, and pixel letter is auditable first-party Rust code.
- **Zero texture bleeding on greedy-meshed faces** thanks to `texture_2d_array` (`sampler2DArray`) with `AddressMode::Repeat` on tiled greedy quads! (Note: standard 2D atlases break `Repeat` wrapping on greedy-merged faces unless fractional `fract()` UV math is done in the fragment shader; `texture_2d_array` solves greedy tiling cleanly on BOTH WebGPU and WebGL2!)
- **Zero impact on Landing TTI** because `resvg` is isolated in a lazy worker.
- **Flagged Risk:** `tiny-skia` PNG encoding at `3×` scale on huge canvases (e.g., 3600×3600) consumes ~52 MB transient RGBA memory inside the worker's WASM linear memory; clamp `max(w*scale, h*scale) <= 4096` for interactive browser PNG exports (or downscale `scale` automatically as ERP.html does, capped safely for mobile RAM).
