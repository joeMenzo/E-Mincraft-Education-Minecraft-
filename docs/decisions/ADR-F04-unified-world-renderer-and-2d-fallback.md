# ADR-F04: Unified `WorldRenderer` Trait & First-Class 2D "Expedition Map" Fallback (P0)

- **Status:** Accepted
- **Date:** 2026-11-23
- **Related:** PRD §11.2, §12 (NFR-08), §13 (Low-end device), §17 (DoD-18); `docs/FRONTEND-PLAN.md` §3

## Context

PRD §17 Definition of Done item 18 (P0) requires: *"No WebGL2 device → 2D Expedition Map completes the same learning loop."* PRD §11.2 specifies: *"Graceful fallback: no WebGL2 → styled 2D 'Expedition Map' mode (top-down world, same popups/curriculum) so learning never breaks."*

If the 2D fallback is bolted on late as a separate codepath, gameplay rules (FR-402 reveal rule, FR-405 hold-to-break, FR-406 placement, FR-306 Rune Doors, Iron/Diamond pickaxe gating, Guardian shrine, autosave) inevitably drift and fail QA.

## Decision

Define a **first-class `WorldRenderer` trait** inside `crates/client-engine` backed by a shared, renderer-agnostic `WorldSimulation` state machine. Both the 3D `wgpu` engine and the 2D "Expedition Map" Canvas2D renderer implement `WorldRenderer` and render the exact same `WorldState`, emit the exact same `GameplayIntent` actions, and sit underneath the exact same Leptos DOM HUD, Knowledge Popup, Codex, Advancement Tree, and Guardian UI.

```rust
pub enum RenderBackendKind {
    WgpuWebGpu,
    WgpuWebGl2,
    ExpeditionMap2d { reason: FallbackReason },
}

pub enum FallbackReason {
    NoWebGpuOrWebGl2,
    ContextLostUnrecoverable,
    UserSelected2dMode, // Also accessible in Settings for ultra-low-end devices or motion sensitivity!
}

pub trait WorldRenderer {
    fn backend_kind(&self) -> RenderBackendKind;
    fn resize(&mut self, logical_w: u32, logical_h: u32, dpr: f32);
    fn sync_chunk(&mut self, chunk: &DecodedChunk);
    fn apply_block_delta(&mut self, pos: [i32; 3], new_block: BlockId);
    fn apply_theme_and_a11y(&mut self, theme: WorldTheme, cb_patterns: bool, reduced_motion: bool, glow: f32);
    fn set_waypoint(&mut self, target: Option<[f32; 3]>);
    fn pick_target(&self, sim: &WorldSimulation, pointer_ndc: Option<[f32; 2]>) -> Option<TargetBlock>;
    fn render_frame(&mut self, sim: &WorldSimulation, dt_secs: f32);
    fn dispose(&mut self);
}
```

### Capability Detection & Automatic Selection

1. On entering `/world/:id`, `detect_and_init_renderer(canvas)`:
   - Checks user setting `renderer_preference` (`Auto | Force2d`).
   - If `Auto`, attempts `wgpu::Instance` with `Backends::BROWSER_WEBGPU` first; if adapter/device fails, retries `Backends::GL` (WebGL2).
   - If WebGL2 fails (or `webglcontextlost` cannot recover after 1 retry), seamlessly constructs `ExpeditionMap2dRenderer` on a 2D `<canvas>` (`CanvasRenderingContext2d` with `imageSmoothingEnabled = false`) and displays a non-blocking Minecraft-sign notice: *"Expedition Map Mode — your device doesn't support 3D WebGL2, so we built a crisp top-down map with the full learning loop!"*
2. **Zero Feature Parity Gaps in 2D Expedition Map:**
   - **Terrain & Biomes:** Top-down shaded relief of surface block per `(x, z)` column with elevation contour shading (`y` height deltas), biome tints, 16×16 procedural tiles (reusing `emc_engine::atlas`!), region borders, glowing ore clusters (pulsing unless `reduced_motion`), Rune Doors (dissolving animation on unlock), Quiz Chests, Beacon plazas, landmarks, Library hub, and Guardian Shrine.
   - **Navigation:** WASD / Arrow keys move the player avatar smoothly over valid walkable terrain (respecting heightmap slopes and locked Rune Doors); click/tap-to-walk pathing also supported; mouse wheel / `+`/`-` zooms map camera.
   - **Breaking & Placing:** Holding LMB (or Space/Enter) on an adjacent highlighted block runs the exact same 10-stage crack timer (`FR-405`), spawns 2D pixel particles, plays WebAudio crunch, and triggers `GameplayIntent::BreakBlock` → identical FR-402 reveal machine → identical Knowledge Popup, Quiz, Mind Map, Advancements, Codex, Pickaxe upgrades, Guardian challenge, and autosave!
   - **Dual Benefit:** The 2D Expedition Map renderer also powers the **M1 World Map modal (`M` key)** and the **HUD chapter-colored Minimap** — zero wasted code!

## Consequences

- **Guaranteed P0 DoD-18 compliance** because gameplay state, reveal rules, networking, and UI popups are 100% shared and cannot diverge between 3D and 2D.
- **Bonus accessibility & resilience:** Users who experience 3D motion sickness (`prefers-reduced-motion`) or use Chromebooks without GPU acceleration can also opt into 2D Expedition Map mode manually in Settings.
- **Easy E2E testing:** `thirtyfour` WebDriver can launch Chromium with `--disable-webgl --disable-webgl2` to verify automatic fallback and complete the entire golden learning loop end-to-end.
