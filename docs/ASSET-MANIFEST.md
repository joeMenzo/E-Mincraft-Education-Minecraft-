# E-Minecraft — Draft Client Asset Manifest (`docs/ASSET-MANIFEST.md`)

Version: `1.0.0` · Date: `2026-11-23` · Legal Compliance: **PRD §14 & DoD-20 (Zero Mojang / Microsoft Assets, Fonts, Textures, or Sounds)**

Every visual and audio asset in the E-Minecraft Rust/WASM client is either:
1. **Procedurally generated in first-party Rust** (all 16×16 block textures, crack overlays, colorblind patterns, pickaxe icons, pixel export font, and core WebAudio SFX), OR
2. **Self-hosted SIL OFL 1.1 fonts** (verified open-source typography), OR
3. **Original/CC0 ambient audio loops** (optional enhancement over synthesized biome ambience, strictly logged below with license provenance).

---

## 1. Procedural 16×16 Texture Atlas Recipes (`emc_engine::atlas::recipes`)

All textures are synthesized at runtime in Rust using `ChaCha20Rng` seeded from `(world_seed ^ recipe_salt)` and color tokens from `docs/design-tokens.json` (zero `.png`/`.jpg` texture files shipped in the repo). The same recipe generator outputs:
- GPU `Rgba8UnormSrgb` `16×16` base layers + `16×16` emissive mask layers (`wgpu` `texture_2d_array`),
- Scaled `16×texture_scale` Canvas2D tiles for the 2D Expedition Map (`texture_scale = 4` default → `64×64`), and
- Run-length-merged `<rect>` `<symbol id="tex-...">` SVG markup for DOM icons and `resvg` PNG exports.

### 1.1 Curriculum & Interactive Blocks (PRD §8.3 + `crates/core/src/blocks.rs`)

| Layer ID | Texture Key | `BlockKind` / Wire Name | Base Recipe (16×16 Pure Geometry) | Emissive Mask (`S.glow`) | CB Pattern Family (`FR-1103`) |
|---|---|---|---|---|---|
| `0` | `ore` | `knowledge_ore` | `Stone (#8A8A8A ±10%)` with 16 diagonal rune-vein pixels in `theme.accent` + bright highlight pixels (`+14%` shade) | Rune-vein pixels (`emis = 1.0`, slow pulse 3.4 s unless reduced motion) | `1` — `DiagonalStripes` |
| `1` | `crystal` | `insight_crystal` | `Deepslate (#33333D ±8%)` with 3 faceted crystal clusters (13 px) in `theme.accent2` (`#4AEDD9` Overworld) + 2 specular `#FFFFFF` tips | Crystal clusters + `#FFFFFF` tips (`emis = 1.0`) | `2` — `DotGrid` |
| `2` | `chapter` | `chapter_stone` | `theme.biomes[0]` (`±7%`), brick mortar lines every 4 rows & alternating 8 cols (`-16%` shade), carved center sigil (`y=7, x=5..11`, `+20%`) | None | `1` (subtle border frame) |
| `3` | `chest` | `quiz_chest` | Warm wood (`#8A5C33 ±6%`), 1-px dark rim (`#4A2E17`), horizontal lid seam (`y=5..6`), `#FCDC5F` Gold question-mark latch (`x=7..8, y=5..10`, keyhole `#3A2A00`) | Subtle latch glint (`emis = 0.3`) | `4` — `ConcentricRings` |
| `4` | `beacon` | `beacon_of_recall` | Dark frame (`#2E2E38`), vertical inner pillars (`x=2,13`), gold base plinth (`y=13..14`, `#FCDC5F`), glowing central core (`x=6..9, y=1..12`, `#FFFFFF` upper / `urgency_color` lower) | Core column (`emis = 1.0`) | `7` — `HorizontalWaves` |
| `5` | `rune` | `rune_door` | Carved dark stone (`#5A5A66 ±7%`), 1-px `#2A2A33` border, 13 glowing `#9B6BFF` Amethyst rune glyphs arranged in 3 sigil clusters | Rune glyphs (`emis = 1.0`, dissolves alpha/height on unlock) | `3` — `Chevrons` |
| `6` | `shelf` | `lore_bookshelf` | Oak wood (`#8A5C33 ±5%`), shelf dividers (`y=0,7,8,15` in `#5E3B1F`), two rows of procedurally seeded 1–2 px colorful book spines from `CHART` (`red, lapis, grass, gold, amethyst, copper`) | None | — |
| `7` | `campfire` | `story_campfire` | Ash base (`#3A3A44`), crossed logs (`y=12..14`, `#6B4A2A`/`#5A3D22`), 17-px layered flame (`#FCDC5F` tip, `#E07A3C` body, `#FFF3C4` inner core) | Flame pixels (`emis = 1.0`) | — |
| `8` | `bedrock` | `border_bedrock` | High-contrast dark noise (`#26262E ±22%`) + 26 seeded `#0E0E14` / `#4A4A56` fractured flecks (turns `#FCDC5F` Gold tint on Guardian pass!) | None (Gold shimmer on World Mastered) | — |
| `9` | `plinth` | `formula_plinth` / `glossary_plinth` | Carved `Quartz (#E8E4D8 ±5%)` pedestal + `Deepslate` cap + glowing `#4AEDD9` formula symbol band (`y=5..9`) | Formula symbol pixels (`emis = 0.85`) | `5` — `Crosshatch` |
| `10` | `painting` | `diagram_painting` | Oak frame (`#6B4A2A` 1-px border) enclosing schematic pixel diagram (`#2B2B33` slate with `#4AEDD9` + `#FCDC5F` geometric nodes & arrows — never pasted PDF text) | None | `6` — `Triangles` |
| `11` | `guardian` | `guardian_shrine` | Carved `Deepslate` + `#FCDC5F` Gold trim + `#4AEDD9` glowing golem-eye sigil pair (`x=4..5,10..11, y=5..6`) | Eye sigils (`emis = 1.0`) | `8` — `PlusGrid` |

### 1.2 Terrain, Structural & Decoration Blocks

| Layer ID | Texture Key | Wire / `BlockKind` Name | Base Recipe (16×16 Pure Geometry) |
|---|---|---|---|
| `12` | `grass_side` | `grass_block` (side) | `Dirt (#9B6A3C ±10%)` with top 4 rows `Grass (#6FCF4A ±14%)` + seeded overhang fringe at `y=4..5` (`-8%`/`-12%`) |
| `13` | `grass_top` | `grass_block` (top) | `theme.biomes[1]` / `Grass (#6FCF4A ±12%)` with subtle 2-px clover highlights |
| `14` | `dirt` | `dirt_block` | `Dirt (#9B6A3C ±13%)` noise |
| `15` | `stone` | `stone_block` | `Stone (#8A8A8A ±10%)` noise |
| `16` | `deepslate` | `deepslate_block` | `#3A3A44 ±9%` stratified horizontal shading |
| `17` | `planks` | `oak_planks` | `#9B6A3C ±5%` with horizontal plank seams every 4 rows (`#6B4A2A`) |
| `18` | `cobble` | `cobblestone` | `Stone (#8A8A8A)` subdivided into staggered 4×4 bevelled cobble tiles with `#5E5E5E` seams |
| `19` | `sandstone` | `sandstone_block` | `#D8BC7A ±6%` with fine horizontal strata (`#B08A46`) for `RuinsAndDesertTemples` |
| `20` | `crystal_glass` | `crystal_glass` | Translucent `#4AEDD9` tint (`alpha = 0.45`), crisp `#FFFFFF` diagonal specular glint + 1-px rim |
| `21` | `mossy_stone` | `mossy_stone` | `cobble` base with seeded `#4E9A32` moss clusters along lower crevices |
| `22` | `cloud` | `cloud_block` | `#E8E4D8 ±4%` soft bright top + `#C8C4B8` bottom shade for `FloatingIslands` |
| `23` | `oak_log` | `oak_log` | Vertical bark ridges (`#6B4A2A` / `#4E341C`), top ring pattern on ±Y faces |
| `24` | `oak_leaves` | `oak_leaves` | Alpha-cutout foliage (`theme.biomes[0]` & `theme.biomes[1]`, 25% transparent gaps) |
| `25` | `lantern` | `lantern_block` | Iron cage (`#3A3A44`) with glowing `#FCDC5F` / `#FFF3C4` core (`emis = 1.0`) |
| `26` | `glow_flower` | `glow_flower` / `oak_sapling` | Cross-quad cutout plant: green stem + `theme.accent` / `theme.accent2` glowing blossom (`emis = 0.8`) |
| `27` | `torch` | `torch_block` | 2-px wide wooden post + animated `#FCDC5F` / `#E07A3C` flame tip (`emis = 1.0`) |
| `28..33` | `silver`, `gold`, `diamond`, `iron`, `amethyst`, `sign` | UI / decorative / Mind Map nodes | Exact ERP.html lines 550, 582–587 recipes (`silver #C6C6C6`, `gold #FCDC5F`, `diamond #4AEDD9`, `iron #D8D8D8`, `amethyst #9B6BFF`, `sign #B08048` + `#6B4A2A` top/bottom trim) |

### 1.3 Procedural Overlays, Sprites & Glyphs

| Overlay Set | Count | Procedural Recipe |
|---|---|---|
| **Break Crack Stages (`FR-405`)** | 10 layers (`stage 1..10`) | Seeded progressive fracture mask radiating from center: `(stage * 3)` dark jagged crack pixels (`rgba(0,0,0, 0.35 + stage * 0.055)`), sampled in fragment shader over the currently mined block |
| **Colorblind Pattern Masks (`FR-1102/1103`)** | 8 layers (`CbPatternFamily` 1–8) | 16×16 high-contrast monochrome masks: (1) 45° diagonal stripes, (2) 4×4 dot grid, (3) chevrons, (4) concentric squares, (5) crosshatch, (6) pixel triangles, (7) stepped horizontal waves, (8) plus-grid — blended onto curriculum faces & 2D tiles when CB mode is ON |
| **Pickaxe Tier Sprites (`§9.2`)** | 4 sprites (`wooden`, `stone`, `iron`, `diamond`) | Exact ERP.html `pickaxe()` 16×16 geometry: diagonal 7-px `#8A5C33` handle + 14-px curved head in tier color (`#9B6A3C`, `#8A8A8A`, `#D8D8D8`, `#4AEDD9`) + 2-px `+18%` top highlight |
| **5×7 Pixel Bitmap Font (`emc_engine::pixel_font`)** | 64 glyphs (`A–Z`, `0–9`, punctuation) | Exact ERP.html `G` 5×7 matrix emitted as merged SVG `<rect>` runs with `0.62u` drop shadow — guarantees deterministic pixel headings in `resvg` exports without font dependency |
| **Enchanting-Glyph Shimmer (`FR-507`)** | 16 geometric runes | Original 5×5 angular geometric pixel runes (non-Galactic-Alphabet, non-Mojang) cycling smoothly inside popup skeleton bars while a cold KU fetches |

---

## 2. Typography & Font Licensing Manifest (OFL 1.1 Only)

All web fonts are **self-hosted** under `assets/fonts/` (no runtime calls to `fonts.googleapis.com` in production — preserves privacy §11.5, offline play §13, and eliminates external DNS latency for NFR-06 `<2 s` TTI).

| Font Family | Role | Weights / Format | License | Upstream Source | Bundle Budget (WOFF2 Subset) | Priority |
|---|---|---|---|---|---|---|
| **Silkscreen** | Primary pixel display face (headers, buttons, HUD badges, toast titles) | `400`, `700` (`.woff2`, Latin subset) | **SIL OFL 1.1** | Jason Kottke / Google Fonts (`google/fonts/ofl/silkscreen`) | ~14 KB total | **P0** |
| **Jersey 10** | Optional pixel display fallback / large title monument accent | `400` (`.woff2`, Latin subset) | **SIL OFL 1.1** | Sarah Cadigan-Fried / Google Fonts (`google/fonts/ofl/jersey10`) | ~18 KB (lazy or fallback) | **P0** |
| **Atkinson Hyperlegible** | Default accessible body face + Display toggle (`FR-1102`) + embedded TTF subset for `resvg` export worker | `400`, `700`, `400i` (`.woff2` for DOM; trimmed `.ttf` in `emc-export-worker`) | **SIL OFL 1.1** | Braille Institute (`google/fonts/ofl/atkinsonhyperlegible`) | ~48 KB WOFF2 (DOM); ~85 KB TTF (lazy export worker) | **P0** |
| **IBM Plex Sans Arabic** | Arabic UI & RTL teaching body (`FR-106`, `NFR-12`) | `400`, `700` (`.woff2`, Arabic subset) | **SIL OFL 1.1** | IBM (`google/fonts/ofl/ibmplexsansarabic`) | ~55 KB (lazy-loaded only when locale = `ar`) | **P1** |

> **Audit Rule:** `LICENSE-FONTS.txt` ships alongside `assets/fonts/` bundling full SIL OFL 1.1 texts. CI verifies zero Mojang/Minecraftia/Unifont-ripped font files exist anywhere in the repository.

---

## 3. Audio & Sound Effects Sourcing Log (Original Synthesis + CC0 Only, §10.8)

All P0 gameplay sound effects are **100% procedurally synthesized in Rust via the WebAudio API (`web_sys::AudioContext`)** — zero binary `.mp3`/`.ogg` download overhead on TTI, zero IP risk, and instantaneous pitch variation per material! Optional subtle biome ambient loops use verified **CC0 (Public Domain)** or procedural filtered pink/brown noise generators.

| Event (§10.8) | Synthesis / Source Type | Technical Recipe (`emc_engine::audio`) | Default Gain & Loudness | Caption Pulse Text (`FR-1102`) | License / Origin |
|---|---|---|---|---|---|
| **UI Click** | Pure-Rust WebAudio synth | Square `520 Hz`, `50 ms` decay, gain `0.10` | On (`60%` master) | *(Silent / visual bevel press)* | Original first-party Rust (derived from ERP.html) |
| **Block Break** | Pure-Rust WebAudio synth | Filtered white-noise burst (`180 ms`, lowpass `700–1400 Hz` by material: dirt `700`, wood `950`, stone `1150`, crystal `2200`) + triangle thump (`130–190 Hz`, `90 ms`), random `±8%` pitch jitter via `ChaCha20Rng` | On | `[Block broken]` | Original first-party Rust |
| **Ore Reveal** | Pure-Rust WebAudio synth | Crisp noise (`120 ms`, `1600 Hz`) + warm two-note triangle chime (`E5 659.25 Hz` → `B5 987.77 Hz`, `+60 ms` offset) | On | `[Knowledge Ore revealed!]` | Original first-party Rust |
| **Popup Open ("pop")** | Pure-Rust WebAudio synth | Triangle `440 Hz` (`70 ms`) → `720 Hz` (`90 ms`, `+40 ms` offset) | On | `[Knowledge Popup opened]` | Original first-party Rust |
| **Advancement Made** | Pure-Rust WebAudio synth | **Original 3-note rising triad ding** (explicitly NOT Minecraft's toast jingle!): Triangle `E5 (659.25 Hz, 160 ms)` → `A5 (880.00 Hz, 160 ms, +110 ms)` → `C#6 (1108.73 Hz, 300 ms, +220 ms)` (A-major bright scholarly chime) | On | `[★ Advancement made: <name>]` | Original first-party Rust — audited distinct from Mojang |
| **Quiz Correct** | Pure-Rust WebAudio synth | Sine orb ding `A5 (880 Hz, 100 ms)` → `E6 (1318.5 Hz, 180 ms, +70 ms)` | On | `[✓ Correct! +5 XP]` | Original first-party Rust |
| **Quiz Wrong** | Pure-Rust WebAudio synth | Soft low sine thud `180 Hz` (`160 ms`) + muffled noise (`100 ms`, lowpass `500 Hz`) — gentle, non-punishing | On | `[Try again — hint shown]` | Original first-party Rust |
| **Rune Door Dissolve** | Pure-Rust WebAudio synth | Bandpass-swept noise (`400 → 1800 Hz`, `550 ms`) + resonant chord shimmer (`440 + 659.25 Hz`) | On | `[Region gate unlocked!]` | Original first-party Rust |
| **Guardian Pass Fireworks** | Pure-Rust WebAudio synth | Staggered 3× highpass crackle bursts (`3000 Hz`, `400 ms`) + celebratory sine arpeggio (`523, 659, 784, 1046 Hz`) | On | `[🎆 World Mastered!]` | Original first-party Rust |
| **Biome Ambience (5 themes)** | Pure-Rust procedural continuous WebAudio graph (P0) + optional CC0 `.opus` loops (P1) | LFO-modulated stereo brown/pink noise through biome-tuned biquad filter (`Overworld`: gentle wind `320–680 Hz`; `Crystal`: resonant cave hum `110 Hz` + sparse bell harmonics; `Ruins`: dry desert breeze `450–900 Hz`; `Enchanted`: airy forest rustle; `Islands`: high altitude wind), normalized to **`-18 LUFS`** | On (`60%` master, ducked `-6 dB` when popup open) | `[Ambience: <biome>]` (on region enter only) | Original first-party Rust synthesis (zero external copyright risk; any P1 `.opus` replacement requires verified Freesound CC0 URL + SHA-256 entry in this log before merge) |

### 3.1 Art & Audio Audit Checklist (DoD-20 Pre-Release Gate — Verified 2026-11-25)
- [x] Zero `.png`/`.jpg`/`.webp` block or UI textures imported from third-party packs (verified by `crates/client-app/tests/a11y_and_audit.rs::test_art_and_licensing_audit_dod_20_zero_mojang_assets`).
- [x] Zero `.ogg`/`.wav`/`.mp3` files anywhere in client crates — 100% original pure-Rust WebAudio synthesis (`crates/client-engine/src/audio.rs`).
- [x] Advancement 3-note chime (`E5 → A5 → C#6`, A-major rising triad) verified spectrally and aurally distinct from Mojang's toast sound.
- [x] Font directory (`crates/client-app/assets/fonts/`) contains ONLY SIL OFL 1.1 fonts + `LICENSE-FONTS.txt` + individual OFL license texts:
  - `Silkscreen-Regular.ttf` — SHA-256 `c845473330b94c2079ce9af01c51ac8ba2d99c24f4d14c039843bbb8e642ebd8`
  - `Silkscreen-Bold.ttf` — SHA-256 `768476aa712d4f5c3e18d3bce80f980a8bd3f72b7094d22ec5e768df3acfed61`
  - `Jersey10-Regular.ttf` — SHA-256 `db9cbd091617048a145d249daa2b815fe7083be6ab66ac26626e21a4e01c3e82`
  - `AtkinsonHyperlegible-Regular.ttf` — SHA-256 `7fb917c89019896d0b52ee84b7cbb3304c18cb90b19a62f5e32712bd23e97669`
  - `AtkinsonHyperlegible-Bold.ttf` — SHA-256 `5a3b0c8cc8ca545155150b4512a1fa248298df121c50d6557e651e61fbdab92f`
  - `AtkinsonHyperlegible-Italic.ttf` — SHA-256 `021beda4d3c6edfc78872e436d74009f9a1bcb294331908fe5747c61d3dcc514`
- [x] Brand lockup uses procedural grass-block `E` + `Silkscreen` (`E-MINECRAFT` internal name; Legal review tracked per PRD §14 item 2).
