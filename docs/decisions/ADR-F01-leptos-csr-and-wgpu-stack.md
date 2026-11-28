# ADR-F01: 100% Rust/WASM Frontend Stack (Leptos CSR + Custom `wgpu` Voxel Engine + Trunk)

- **Status:** Accepted
- **Date:** 2026-11-23
- **Related:** PRD §10, §11.1–11.2, §12 (NFR-03, NFR-04, NFR-06, NFR-08, NFR-09), §14; ADR-001; `docs/FRONTEND-PLAN.md` §1

## Context

PRD §11.1 and ERP AB-13 sketch a React + TypeScript + Three.js client. Our hard engineering constraint is stricter: **100% of client application logic must be written in Rust and compiled to WebAssembly (`wasm32-unknown-unknown`)**, with zero hand-written JavaScript or TypeScript (only `wasm-bindgen` generated glue, a minimal static `index.html` shell, and hand-written CSS are permitted), while directly reusing `crates/core` (`emc-core`) types and rules without duplicating DTOs or progression math.

The client has two distinct workload profiles that must coexist without dropping frames:
1. **Real-time 3D voxel world** (100×100×64 to 256×256×64, 60 fps target on integrated GPU @1080p, WebGPU where available with mandatory WebGL2 fallback, plus a P0 2D fallback when WebGL2 is unavailable).
2. **Accessible, Minecraft-styled 2D DOM UI overlay** (Knowledge Popup, HUD, Advancement Toasts/Tree, Codex, Mind Map SVG, Settings, World Library, Landing/Upload) meeting WCAG 2.1 AA, full keyboard focus trapping, screen-reader landmarks, RTL readiness (P1), and `<2 s` TTI on 4G (NFR-06).

## Decision

| Concern | Choice | Justification & Rejected Alternatives |
|---|---|---|
| **UI Overlay Framework** | **`leptos 0.7` (CSR, fine-grained reactive signals)** | Fine-grained signals update individual DOM text nodes/attributes without virtual-DOM diffing overhead during 60 fps gameplay (critical for crosshair, XP bar, crack progress, toast dwell timers). First-class `aria-*` attributes, DOM focus management, and compact WASM footprint. *Rejected:* **Yew** (VDOM diffing causes GC/allocation churn on HUD ticks); **Dioxus** (heavier runtime and less predictable DOM interop for pointer-lock + SVG mind-map pan/zoom); **egui/Bevy UI** (canvas-rendered UI fails WCAG 2.1 AA screen-reader, native text selection, RTL Arabic P1, and browser focus-trap requirements). |
| **3D Voxel Engine** | **Custom voxel engine on `wgpu 23+` (`webgpu` + `webgl` features)** | `wgpu` targets WebGPU natively where supported and compiles cleanly to WebGL2 via `glow`/`wgpu-hal` on Safari/older GPUs. Writing a purpose-built greedy-meshed voxel renderer avoids engine bloat (`bevy` adds 4–8 MB gzipped WASM, breaching NFR-06 `<2 s` TTI on 4G) and gives direct control over chunk buffer pooling, single `rAF` scheduling, baked vertex AO, and 10-stage crack decals. *Rejected:* **Bevy** (bundle size & slow cold start on 4G, poor WebGL2 perf); **three-d** (WebGL-only, no WebGPU forward path). |
| **Build & Bundling** | **`trunk` (`Trunk.toml`) + `wasm-opt -Oz` + Brotli/Zstd** | Zero-JS Rust-native build pipeline with asset hashing, CSS bundling, multi-entry WASM worker compilation (`data-trunk rel="rust" data-type="worker"`), and proxy support to `emc-server`. *Rejected:* Vite/Webpack plugins (require Node/JS build scripts). |
| **Math & GPU Packing** | **`glam 0.29` + `bytemuck 1.19`** | SIMD-friendly 3D vectors/matrices (`Mat4`, `Vec3`, `IVec3`) and zero-copy `#[repr(C)]` `Pod`/`Zeroable` vertex & uniform buffers for `wgpu`. |
| **Browser Platform Glue** | **`gloo` (`timers`, `events`, `storage`, `net`, `worker`) + `web-sys`** | Idiomatic RAII listeners (`EventListener` drops automatically on unmount — prevents §17 30-min soak leaks) plus direct `web-sys` bindings for Pointer Lock, WebAudio (`AudioContext`), `ReadableStream` SSE, `SpeechSynthesis` (P1), and IndexedDB (`rexie` / `idb` over `web-sys`). |
| **Cosmetic RNG** | **`rand_chacha 0.3` (`ChaCha20Rng`)** | Matches `emc-core` & `ADR-005` for deterministic drifting motes, particle scatter, and procedural 16×16 texture grain. World layout and curriculum placement ALWAYS come from the server `WorldManifest` and `RegionDetailDto` — never re-generated client-side. |
| **SVG→PNG Export** | **`resvg` + `tiny-skia` (lazy WASM worker)** | Pure-Rust deterministic rasterization for FR-604, FR-1202, FR-1203 (see ADR-F03). |
| **Shared Domain Crate** | **`emc-core` (`crates/core`)** | Zero duplicated DTOs or XP/tier/gate/mastery formulas. Server remains authoritative; client mirrors optimistically using `emc_core::xp`, `emc_core::tiers`, and `emc_core::schemas` and reconciles on every server response. |

### Proposed Client Workspace Crates

```text
crates/
├── core/                 # Existing `emc-core` (shared, unchanged dependency contract)
├── client-engine/        # `emc-engine`: WorldRenderer trait, wgpu 3D voxel engine, 2D Expedition Map renderer, procedural 16×16 atlas, greedy mesher, WebAudio synth
├── client-worker/        # `emc-mesher-worker`: Dedicated WASM Web Worker binary for RLE decode + greedy meshing + AO baking
├── client-export/        # `emc-export-worker`: Lazy-loaded WASM worker bundling `resvg` + `tiny-skia` for SVG→PNG export (kept off landing TTI critical path)
└── client-app/           # `emc-client`: Leptos CSR UI shell, routes, signal stores, REST/SSE/IndexedDB networking, input controller, accessibility & i18n
```

## Consequences

- **Positive:** Single Cargo workspace, compile-time contract safety with `emc-server`, zero JS maintenance burden, full WCAG 2.1 AA DOM accessibility, and strict control over WASM size for NFR-06 (`<2 s` TTI).
- **Trade-off:** Custom `wgpu` voxel rendering requires disciplined WebGL2 compatibility testing (WGSL→GLSL translation via `naga`, uniform buffer alignment, 2D array texture limits). Mitigated via M0 spike benchmarks on integrated GPUs and automated WebGL2 + no-WebGL2 E2E suites.
- **PRD Contradiction Flagged:** Supersedes PRD §11.1 / ERP AB-13's illustrative React/TS/Three.js stack per the project's 100% Rust/WASM architecture mandate.
