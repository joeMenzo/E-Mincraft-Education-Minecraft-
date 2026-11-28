# E-MINECRAFT — DESIGN.md
**Design System & Art Direction Contract · v1.0.0 · 2026-11-18**
*"Mine knowledge. Craft understanding."*

| | |
|---|---|
| Status | Canonical design source of truth for all engineering prompts |
| Sources | `ERP.html` (Design File v1.0.0, 2026-11-15, 17 artboards / 83 reqs) + `PRD.md` §10, §8, §9, §13, §14, §17, §20 |
| Consumers | Backend Plan/Build (tokens, themes, seed format, payload chrome strings) · Frontend Plan/Build (everything) |
| Conflict rule | PRD §10 pixel-specs are binding → ERP.html is visual truth → this file consolidates both. Anything marked `[DERIVED]` is a design decision made here; changes require a version bump + ADR. |
| Provenance legend | `[ERP]` from the design file · `[PRD]` from the PRD · `[DERIVED]` decided in this document |

---

## 1. Brand & Identity

- **Name lockup:** `E-MINECRAFT` in blocky pixel letters; the **E rendered as an emerald-green grass block** (grass top `#6FCF4A`, dirt side `#9B6A3C`, 2px black outline). `[PRD §10.1]`
- **Tagline:** "Mine knowledge. Craft understanding." `[ERP header]`
- **Subtitle:** "Education, block by block." `[PRD §10.1]`
- **Design file identity:** `E-MINECRAFT-DESIGN-1.0.0` · seed display `9F27C0DE` (8 hex chars, uppercase; manifests store lowercase `9f27c0de`) · theme label `OVERWORLD` · `NODES n` · `● AUTOSAVED` status dot (XP-green when saved, gold when pending). `[ERP footer]`
- **Legal:** internal name only pending legal review; **zero Mojang/Microsoft assets, fonts, sounds, code, logo** anywhere. Art audit is a release gate. `[PRD §14]`
- **Voice:** warm, playful, second-person, never punitive. Wrong answers are "gentle", limits are "friendly", errors are wooden signs. AI disclosure string on every teaching surface: *"AI-generated study aid — verify with your source."* `[PRD §11.5]`

---

## 2. Color System

### 2.1 Core palette (subject-locked — do not add hues outside this family) `[PRD §10.1]`

| Token | Hex | Role | Dominance rule |
|---|---|---|---|
| `--grass` | `#6FCF4A` | World fields, brand E, success-adjacent life | Largest *world* fields |
| `--dirt` | `#9B6A3C` | Popup headers, warm surfaces, scrollbar thumbs, signs | All 48px modal headers |
| `--stone` | `#8A8A8A` | Buttons, neutral blocks, slider tracks | Default button fill |
| `--silver` | `#C6C6C6` | Inventory-style panel bodies | Largest *UI* fields |
| `--xp` | `#7FEF3F` | XP bar, success, "Got it!", autosave dot | Progress & success only |
| `--gold` | `#FCDC5F` | Advancement titles, rewards, warnings | Earned moments only |
| `--diamond` | `#4AEDD9` | Mind-map edges, info, crystals, focus ring | Information & connections |
| `--redstone` | `#FF4B4B` | Danger, wrong-answer flash (gentle, never full-screen) | Sparse; never a field color |
| `--deepslate` | `#2B2B33` | Backgrounds, text on light surfaces | Tree screen bg, body text |
| `--scrim` | `rgba(16,12,24,0.72)` | Modal overlay (obsidian scrim) | Behind every popup |

### 2.2 Chrome & derived shades `[PRD bevels]` + `[DERIVED]`

| Token | Hex | Use |
|---|---|---|
| `--outline` | `#000000` | **Every** border, 2px, everywhere `[PRD]` |
| `--bevel-light` | `#FFFFFF` | Top/left inner bevel `[PRD]` |
| `--bevel-dark` | `#3F3F3F` | Bottom/right inner bevel `[PRD]` |
| `--tooltip-border` | `#2D0A63` | Item-tooltip purple border `[PRD]` |
| `--tooltip-bg` | `#100010` | Tooltip dark panel `[DERIVED]` |
| `--hover-blue` | `#7C8CD9` | Classic light-blue button hover tint `[DERIVED]` |
| `--dirt-light` / `--dirt-dark` | `#B98A54` / `#7A5230` | Thumb hover / pressed; header shadow row `[DERIVED]` |
| `--stone-light` / `--stone-dark` | `#A8A8A8` / `#5F5F5F` | Hover fills / scrollbar track `[DERIVED]` |
| `--silver-light` / `--silver-dark` | `#E2E2E2` / `#A9A9A9` | Panel inner highlight / shadow row `[DERIVED]` |
| `--deepslate-2` | `#1E1E26` | Advancement tree background `[DERIVED]` |
| `--grass-dark` | `#4E9E33` | Grass side shading, foliage `[DERIVED]` |
| `--xp-dark` | `#57B32A` | XP bar trough ticks `[DERIVED]` |
| `--gold-dark` | `#D9AE2E` | Gold bevel shadow, locked-frame tint `[DERIVED]` |
| `--diamond-dark` | `#2BB3A3` | Edge shadow, info bevel `[DERIVED]` |
| `--redstone-dark` | `#C93434` | Danger button pressed `[DERIVED]` |
| `--obsidian` | `#100C18` | Scrim base color `[DERIVED from PRD rgba]` |

**Semantic mapping:** success=`--xp` · warning=`--gold` · danger=`--redstone` · info=`--diamond`.
**Rules:** no flat default gray anywhere — borders, icons, glows borrow the palette. Gradients only across genuinely related hues (e.g., deepslate→obsidian backgrounds, dirt→dirt-dark headers, sky tints per theme). Red never exceeds a 2px shake + option tint. Gold is reserved for earned moments so it stays meaningful.

### 2.3 Approved contrast pairs (WCAG 2.1 AA targets — verify at build) `[PRD §11.5/12]`

| Foreground | Background | Min ratio | Notes |
|---|---|---|---|
| `--deepslate` | `--silver` | ≥ 7:1 | Default body text |
| White pixel + 2px black shadow | `--dirt`, `--stone`, `--deepslate` | ≥ 4.5:1 effective | Shadow is mandatory, offset (2,2), no blur |
| `--gold` | `--deepslate-2` | ≥ 7:1 | Advancement titles |
| `--xp` | `--deepslate` | ≥ 7:1 | XP numbers |
| `--diamond` | `--deepslate` | ≥ 7:1 | Info links |
| `--redstone` | `--silver` | ≥ 4.5:1 | Danger labels; pair with icon, never color alone |
| White | `--hover-blue` | ≥ 4.5:1 | Hovered button text |

Forbidden: pixel text < 16px effective; any text directly on grass/texture without panel or shadow; color-only signaling (FR-1103).

### 2.4 World theme overrides (FR-307) — names `[ERP]`, tints `[DERIVED]`

Theme is AI-chosen by subject, user-overridable pre-build. Each theme overrides world tokens only; **UI chrome tokens never change** (recognition > variety).

| Theme id `[ERP]` | Subject | Grass/foliage | Ground/stone tint | Sky/fog | Emissive accent | Ambience |
|---|---|---|---|---|---|---|
| `classic_overworld` | default | `#6FCF4A` / `#4E9E33` | stone `#8A8A8A` | pale diamond `#BFF3EC` fog `#E2E2E2` | gold lanterns | soft wind |
| `crystal_caves_labs` | science | — (cave moss `#3F8F4F`) | cool stone `#7E86A0`, deepslate walls | dark `#1E1E26`, fog `#2B2B33` | diamond `#4AEDD9` crystals | cave hum |
| `ruins_desert_temples` | history | dry grass `#A8B54A` | sand `#E4C97E`, sandstone `#D9B96A` | warm pale gold `#F6E7B8` | gold torches | dry wind |
| `enchanted_forest` | literature | deep `#4E9E33` / `#3F8F4F` | mossy stone `#77806B` | mist `#CFE3D2` | gold fireflies (motes) | forest hum |
| `floating_islands` | math | bright `#6FCF4A` | cloud silver `#E2E2E2`, stone | pale diamond `#BFF3EC` | diamond runes | high wind |

### 2.5 Colorblind pattern coding (FR-1102/1103, P0) `[ERP CB PATTERN overlay]`

Every ore family carries **color + pattern + silhouette** — three redundant channels. Patterns are 16×16 geometry baked into the texture and repeated on Codex cards, minimap dots, and mind-map nodes:

| Family | Pattern | Silhouette cue |
|---|---|---|
| 1 | diagonal stripes | rounded vein blob |
| 2 | dot grid | 3 clustered squares |
| 3 | chevrons | arrow vein |
| 4 | concentric rings | ring vein |
| 5 | crosshatch | net vein |
| 6 | triangles | spike vein |
| 7 | horizontal waves | wave vein |
| 8 | plus-grid | cross vein |

CB overlay in the design gallery forces patterns visible at 100% strength for audit.

---

## 3. Typography

| Token | Value | Rule |
|---|---|---|
| Display face | **Silkscreen** or **Jersey 10** (OFL) `[PRD]` | Pixel grid base 8px; render only at integer multiples |
| Body face | Readable sans (e.g., system sans) `[PRD]` | Toggle → **Atkinson Hyperlegible** (OFL), FR-1102 `[ERP display-face control]` |
| Pixel sizes | 16 / 24 / 32 / 48 `[DERIVED scale, PRD ≥16 rule]` | 16=buttons/tabs/signs/toasts · 24=popup title · 32=screen titles · 48=brand |
| Body sizes | 16 default, 18 Learn body `[PRD §10.4]` | line-height 1.45; meta chips 14 body-font only (never pixel) |
| Pixel shadow | 2px offset (2,2), `#000`, no blur `[PRD]` | Mandatory on any textured/dark ground |
| Letter-spacing | 0; snap glyph positions to integer device pixels `[DERIVED]` | Prevents pixel-font shimmer |
| Numerals | Pixel font for XP, levels, counters, coverage `[DERIVED]` | Tabular by nature |
| Arabic (P1) | Noto Naskh Arabic (OFL), full RTL mirror `[PRD FR-106/NFR-12]` | Strings externalized from day 1 |

Font files ship in-repo with an `ASSETS-LICENSES.md` log (OFL text included). **No Minecraft font.** Toggle is global, persisted in settings, and exposed in the design gallery.

---

## 4. Chrome Grammar (the Minecraft-authentic DNA) `[PRD §10.1]`

**Universal laws:**
1. **2px black outlines** on every interactive surface and panel.
2. **3-slice bevel:** inner top/left `#FFFFFF`, inner bottom/right `#3F3F3F`, 2px.
3. **Zero border-radius, globally.** (The "rounded-bevel" goal frame in §10.5 is a *stepped pixel corner*, not CSS radius.)
4. **Hover** = `--hover-blue` tint + white text + click sound. **Press** = inverted bevel (dark top/left, light bottom/right). **Disabled** = `--stone-dark` fill, `#6E6E6E` text, no highlight, no sound.
5. **Focus-visible** (keyboard only): 2px `--diamond` outline, 2px offset `[DERIVED for a11y]`.
6. Tooltips: `--tooltip-bg` panel, 2px `--tooltip-border` purple border, white pixel 16 + shadow, max-width 280px, instant appear (80ms fade; reduced-motion: instant).
7. **Scrollbars** (every scrollable surface, including the design gallery): 12px wide `[DERIVED]`, track `--stone-dark` with inset dark bevel, thumb `--dirt` with standard bevel, hover `--dirt-light`, active `--dirt-dark`, square corner. Never browser-default. `[PRD]`

**Reference recipes (CSS custom-property driven; identical grammar in wgpu UI textures):**

```css
.mc-panel   { border:2px solid var(--outline); background:var(--silver);
              box-shadow: inset 2px 2px 0 var(--bevel-light),
                          inset -2px -2px 0 var(--bevel-dark); border-radius:0; }
.mc-button  { composes: mc-panel; background:var(--stone); height:40px;
              padding:0 16px; font:16px pixel; color:#fff; text-shadow:2px 2px 0 #000; }
.mc-button:hover  { background:var(--hover-blue); }
.mc-button:active { box-shadow: inset 2px 2px 0 var(--bevel-dark),
                                 inset -2px -2px 0 var(--bevel-light); }
.mc-tooltip { background:var(--tooltip-bg); border:2px solid var(--tooltip-border); }
```

**Button sizes** `[DERIVED]`: S 32px (icon/close 24px) · M 40px (default) · L 48px (primary CTAs). Min hit target 40px; touch 48px (P1).
**Panel anatomy:** outer 2px black → 2px bevel → fill → optional 2px `--silver-dark` inner shadow row at bottom.
**Dirt header (48px):** dirt texture tiled at 16px logical (2× preview scale), 2px `--dirt-dark` bottom row, pixel title white + shadow. `[PRD §10.4]`

---

## 5. Texture System — 16×16, 100% original, pure geometry `[ERP core claim]`

> *"Pixel lettering and all 16×16 textures are pure geometry, so they survive export exactly."* — ERP.html

**Pipeline:** every texture is generated procedurally in Rust from a seeded recipe (palette indices + deterministic noise + pattern layers + optional emissive mask). No bitmap assets. Same seed → identical atlas.

| Parameter | Value | Source |
|---|---|---|
| Tile size | 16×16 texels | `[PRD §10.1]` |
| Atlas | 256×256 (16×16 tiles), nearest-neighbor, no mipmaps | `[DERIVED]` |
| Sampling | Half-texel UV inset; tiling via `fract()` in shader → zero bleed on greedy meshes | `[DERIVED]` |
| `texture_scale` | 1–8, **default 4** — design-gallery/UI preview magnification; world faces always 16 texels/block | `[ERP control]` |
| Emissive mask | Per-tile 1-bit channel; bloom intensity = `glow` param | `[DERIVED from ERP glow]` |
| Noise | Seeded ChaCha, luminance jitter ±8% on ~35% of texels unless recipe says otherwise | `[DERIVED]` |

**Tile registry (ids match manifest block names):**

| Tile id | Recipe summary | Emissive |
|---|---|---|
| `grass_top` | grass base + noise + 4-pixel blade clusters (`--grass-dark`) | — |
| `grass_side` | dirt base, top 4 rows grass with 1px ragged edge | — |
| `dirt` | dirt base + noise + 3 darker pebble pairs | — |
| `stone` | stone base + noise + 2 crack polylines (`--stone-dark`) | — |
| `deepslate` | deepslate base + vertical striations | — |
| `bedrock` | deepslate + chaotic 4-tone mottle (unbreakable read) | — |
| `knowledge_ore` | stone base + rune-vein blob in family color + **family pattern (§2.5)** | veins |
| `insight_crystal` | deepslate base + 3 cyan crystal shards (diamond, white tip highlight) | shards |
| `chapter_stone` | stone carved: 2px inset frame + biome-tinted fill | — |
| `quiz_chest` | plank base + iron band + gold question-mark latch (pixel glyph) | latch |
| `beacon_of_recall` | stone base + diamond core; beam color set at runtime by due-count | core |
| `rune_door` | deepslate frame + carved rune column; dissolve = alpha noise mask | runes |
| `lore_bookshelf` | plank frame + 2 rows of 3px book spines (palette rotation) | — |
| `story_campfire` | log cross + ember pixels (gold/redstone) | embers |
| `plinth` | carved stone + glowing formula glyph row | glyphs |
| `sign_wood` | plank base + 2 darker grain lines (text rendered as geometry overlay) | — |
| `planks` | dirt-light base + 4 horizontal boards + nail pixels | — |
| `leaves` | grass-dark base + hole pixels (cutout) + noise | — |
| `sand` / `sandstone` | theme tints + fine noise / banding | — |
| `path_gravel` | stone/dirt mottle, flattened contrast | — |
| `lantern` | iron frame + gold core | core |
| `chain` | 2px link loop tile, transparent rest (mind-map edges) | — |
| `painting_frame` | planks frame + schematic diagram area (redrawn, never pasted) | — |
| `monument_stone` | stone + chiseled bevel grid | — |
| `cloud` | silver-light soft block (floating islands) | — |

**Crack overlay:** 10 stages, transparent tiles, crack polyline grows from center; stage = floor(progress×10). `[PRD FR-405]`
**Particles:** 4–8px quads sampling the broken tile's palette; item pop-out uses the tile icon. `[PRD §10.9]`

---

## 6. Layout, Spacing & Scaling

- **Grid:** 8px base, 4px bevel sub-grid. Spacing scale: 4 · 8 · 12 · 16 · 24 · 32 · 48 · 64 · **72 (artboard gap)** `[ERP]`.
- **Popup:** 640×480 logical, **integer-scaled** to fit ≤90vw/85vh, centered, scrim behind, world paused. `[PRD §10.4]`
- **UI scale:** 100–150% in 10% steps (FR-1102); pixel assets scale nearest-neighbor; popup clamps to next lower integer scale if overflow. `[PRD + DERIVED clamp]`
- **DPR cap:** 2 (1.25 Lite). `[PRD §11.2]`
- **Breakpoints:** ≥1024 full HUD · 768–1023 compact HUD + touch (P1) · <768 Explorer Lite (P1), popup near-fullscreen **with identical chrome**. `[PRD §10.10]`
- **Z-order** `[DERIVED]`: world canvas 0 → HUD 10 → toasts 20 → waypoint/compass 15 → scrim 30 → popup 40 → tooltips 50 → captions pulses 45 → design-gallery overlays 60.

---

## 7. Component Specifications

Every component: 2px outline + bevel grammar (§4), states default/hover/press/disabled/focus-visible, sound on press, reduced-motion variant. Sizes logical px.

| Component | Anatomy & size | Behavior notes |
|---|---|---|
| **Button** | S32/M40/L48, stone fill, pixel 16 white+shadow | Hover blue tint; press inverted bevel + click; XP-green tint variant for "Got it!" `[PRD §10.4]` |
| **Close button** | 24×24 beveled, ✕ pixel glyph | Popup header right; E/Esc equivalent `[PRD]` |
| **Panel** | Silver body, bevel, optional dirt header 48px | All modals/cards/settings groups |
| **Inventory tabs** | 3 tabs, active tab merges seamlessly into body (no separating outline) | Learn / Mind Map (hidden if skipped) / Quiz `[PRD §10.4]` |
| **Wooden sign** | Planks texture, pixel 16, 2 nail pixels | Analogy box "💡 Think of it like…", hints, errors, tutorial `[PRD]` |
| **Tooltip** | §4 recipe | Item names, locked advancement hints, provenance detail |
| **Toast** | **320×64**, top-right, 32×32 icon left, gold pixel title "Advancement made!", white name below | Slide 200ms, dwell 5s, hover pauses, max 3 stacked, click→insight popup `[PRD §10.5]` |
| **Progress bar** | Dirt track, XP-green fill, 2px outline, notch ticks every 10% | Building screen; stage label above `[PRD §10.7]` |
| **XP bar + level** | Above hotbar, green fill, pixel level number centered | XP fly-to-bar animation on gain `[PRD §10.3]` |
| **Hotbar** | 9 slots 40×40, inset bevel; selected = 2px white outline offset 2 | Pickaxe tier, decorative blocks, beacon, codex book, compass `[PRD §10.3]` |
| **Minimap** | 144×144 `[DERIVED]`, chapter-colored regions, fog for unvisited, player arrow | Top-left; click → Atlas (P1) |
| **Quest tracker** | Under minimap, pixel 16 white+shadow on scrim chip | "Forest of Cells: learn 3/8"; due-cards line (P1) `[PRD]` |
| **Crosshair** | ＋ 2px white, difference blend | Center; hidden while popup open |
| **Codex card** | Silver panel, 32×32 block icon, title, state pip, mastery bar | States: discovered=stone pip / learned=gold / mastered=diamond; click reopens popup at last tab `[PRD FR-901]` |
| **Mastery bar** | 2 segments (2 correct ≥1 day apart), diamond fill | Tooltip explains spacing rule |
| **Search field** | Inset bevel, silver-light fill, pixel caret | Codex/library; instant filter |
| **Filter chips** | Small beveled toggles | Region/state filters |
| **Slider** | Stone track, dirt thumb w/ bevel, pixel value right | Sound, view distance, FOV, sensitivity, gallery params |
| **Toggle** | **Lever-style** switch on stone base `[DERIVED]` | Free Roam, captions, reduced motion, keep-source |
| **Select** | Button-styled, opens beveled panel list | Theme, graphics preset, difficulty |
| **Key-remap button** | Shows current key in pixel; "Press a key…" listening state | Esc cancels; conflict = gentle sign `[PRD FR-401]` |
| **Dropzone** | Large dirt panel, 2px dashed black inner frame + corner brackets | Drag-over = XP-green corner glow; errors as signs `[PRD §10.2]` |
| **Book-spine card** | Vertical spine, title rotated pixel, coverage/mastery % | World Library shelf; hover lifts 2px `[PRD FR-1003]` |
| **Coverage board** | Sign grid: "Covered 42/42 sections · pages 1–96" + exclusions w/ reasons | Loading screen + Library hub `[PRD FR-105]` |
| **Compass waypoint** | HUD edge arrow, diamond tint, distance in blocks | Set by connection-hook click `[PRD FR-505]` |
| **Skeleton shimmer** | Enchanting-table glyph pixels drifting over silver panel | Popup loading; never a spinner `[PRD FR-507]` |
| **Captions pulse** | Bottom-center chip: icon + label ("♪ ore chime") | Replaces every audio cue in captions mode `[PRD FR-1102]` |
| **Focus ring** | 2px diamond, offset 2, keyboard-only | On every interactive element |

---

## 8. Screen Specifications

### 8.1 Landing / Upload (P0)
Animated panorama of a demo world behind (slow pan, reduced-motion: static frame). Brand lockup §1. Big dirt-panel dropzone (≤50MB/≤300pp, validation as signs). 3-step strip: **Upload → AI reads → Mine knowledge**. Upload progress "Uploading parchment…" + cancel; duplicate hash → "Reopen existing world" / "Rebuild". `[PRD §10.2, FR-101/102]`

### 8.2 Building World (P0)
Blurred panning panorama · dirt progress bar · stage label ("The Cartographer is mapping concepts…") · **Coverage ticker** ("Reading page 41/96…") · rotating tips (verbatim, §10.7): the six lines about glowing ores, advancement insights, Explain Simpler, Beacons, learning-gated pickaxe, Guardian fairness. Honest error cards with "Retry build"; spawn stays playable if streamed. `[PRD FR-305, §13]`

### 8.3 World HUD (P0) — exact layout `[PRD §10.3]`
Minimap top-left · **🔊 Mute + ⚙ top-right, always visible** (sound on by default at **60%** `[ERP volume]`) · advancement toasts under them · quest tracker under minimap · center crosshair · XP bar + level above 9-slot hotbar. Mute silences everything instantly and shows 🔊/🔇 state.

### 8.4 Knowledge Popup (P0) — the star `[PRD §10.4, FR-501–507]`
- 640×480 integer-scaled, scrim, world paused, one at a time, never auto-closes, never blocks Esc.
- Header 48px dirt + bobbing 32×32 block icon + pixel title + 24px ✕.
- Tabs Learn/Mind Map/Quiz; **Mind Map hidden entirely on `{available:false}`** — never empty/forced.
- Learn: ≤120 words at 16–18px · wooden-sign analogy · provenance chip bottom-left "📄 Based on pages 12–14" (pages only) · connection-hook footer with compass link.
- Buttons: `Got it! +25 XP` (XP-green hover) · `Explain Simpler` (8→5→eli5 on repeat) · `Take Quiz`.
- Quiz tab: parchment question panel, 4 beveled options; correct = green flash + orb chime + XP fly; wrong = gentle 2px red shake (reduced-motion aware) + hint sign; explanation under each answered option; wrong never deducts.
- Entrance scale 0.92→1.0 over **120ms** + pop sound; E/Esc close; focus trapped; reopening from Codex restores last tab; **pointer lock released and all movement keys cleared on close** (§13 QA).
- Open latency **<150ms** for prefetched KUs; glyph skeleton while loading.

### 8.5 Advancement Toast & Tree (P0)
Toast per §7. Tree (Tab): `--deepslate-2` background, connecting lines, roots per chapter; frames **task=square · goal=stepped rounded-bevel · challenge=spiked** (all original); earned=lit colored icon, locked=grayscale + hint tooltip; counters ("Knowledge Ores 12/58"). 22 catalog per §9.3; major advancements auto-open insight popup. `[PRD §10.5, FR-701–703]`

### 8.6 Codex (P0)
Inventory-book grid of cards; search + region/state filters; chapter mastery % header per region; reopen restores tab. `[PRD FR-901]`

### 8.7 Pause / Settings (P0)
MC-style stacked buttons: sound (master mute + sliders), graphics presets (Fast/Fancy/Fabulous-style), view distance, FOV, sensitivity, key remaps, Free Roam toggle, difficulty (P1). Accessibility group: font toggle, UI scale, CB patterns, reduced motion, captions, TTS (P1). `[PRD FR-1101/1102]`

### 8.8 World Library (P0)
Bookshelf of book-spine cards (title, coverage %, mastery %, last played); reopen/rebuild/rename/delete with **undo toast**. `[PRD FR-1003]`

### 8.9 Atlas (P1) `[ERP "ATLAS — GROWING MAP OF KNOWLEDGE · FR-604 · P1 PREVIEW · ⬇ PNG · ✕ CLOSE"]`
Full growing map (M): learned concepts lit, unlearned as **fogged silhouettes**; radial deterministic layout; ⬇ PNG export keeps MC styling; JSON export uses §20.4 schema.

### 8.10 Guardian Shrine (P0)
Friendly stone golem portrait (glowing eyes, curious never violent) in popup chrome; 10 questions; fail → teaches 2 weakest → retry; pass → fireworks + gold world border + certificate. Requires Diamond (30 KUs **mastered**). `[PRD §8.5, FR-805]`

### 8.11 2D Expedition Map (P0 fallback)
No WebGL2 → top-down styled world using the same tiles/chrome; same popups, quizzes, advancements, saves. Learning never breaks. `[PRD §11.2, §17]`

---

## 9. Mind Map Rendering `[PRD §10.6, FR-601–603]`

Center = grass block · branches = themed blocks by node type (ore/crystal/book/plinth/sign) · labels on hanging wooden signs ≤4 words · edges = pixel chain/rope with tiny arrowheads, labels on mini plaques ≤3 words · **deterministic radial tree**, depth ≤3, 5–12 nodes, cycles collapsed + "loops back" badge. Drag-pan, wheel/pinch zoom **0.5×–2×**, click node → mini card → "Open popup". "Open in Atlas" button. Edge color `--diamond`. Skip contract honored everywhere: hidden tab, reason logged, zero placeholder canvases.

---

## 10. Motion & Feedback `[PRD §10.9]`

| Motion | Spec | Reduced-motion |
|---|---|---|
| Popup entrance | scale 0.92→1.0, **120ms**, ease-out + pop | instant |
| Toast | slide-in **200ms**; dwell **5s**; hover pauses; max 3 | instant appear/disappear |
| Block crack | 10 stages tied to hold progress | stages still shown (state, not animation) |
| Break particles / item fly-to-hotbar | 350ms arc `[DERIVED]` | instant collect |
| XP fly-to-bar | 450ms bezier `[DERIVED]` | instant increment |
| Wrong answer | 2px shake, 180ms `[DERIVED]` | red tint only |
| Gate dissolve | 600ms alpha-noise `[DERIVED]` | instant |
| Beacon beam pulse | 2s loop `[DERIVED]` | static beam |
| Header icon bob | ±2px, 1.6s loop `[DERIVED]` | static |
| Panorama pan | 60s loop `[DERIVED]` | static frame |
| Drifting motes | count param, slow drift `[ERP]` | off |
| Film grain | 5% static overlay `[ERP]` | off (toggle) |

All motion respects `prefers-reduced-motion` **and** the in-app toggle. No shake/pan/pulse when reduced.

---

## 11. Audio (original or CC0 only) `[PRD §10.8, ERP volume 60%]`

| Event | Sound character | Caption |
|---|---|---|
| Ambience | soft wind / cave hum per biome, −18 LUFS | "♪ wind" chip |
| Block break | material crunch, pitch varies | "♪ crunch" |
| Ore reveal | pop + warm chime | "♪ ore chime" |
| Advancement | **original 3-note ding — NOT Minecraft's** (e.g., C5–E5–G5 bell) `[DERIVED notes]` | "★ advancement" |
| Quiz correct / wrong | orb ding / soft thud | "♪ orb" / "♪ thud" |
| Guardian pass | firework cracks | "♪ fireworks" |
| UI click | short wooden tick `[DERIVED]` | none needed (visible press) |

Single master mute, top-right, always visible, 🔊/🔇 state; **on by default at 60%**; every sound tied to a visible event; captions mode replaces all cues with visual pulses.

---

## 12. Design File / Artboard Gallery (the ERP system, rebuilt in-app at `/design`)

> ERP.html is a live design file. The frontend ships it as a real gallery page — same controls, same exports, driven by the same tokens. This is also the component QA surface.

### 12.1 Artboard inventory — 17 `[ERP count]` mapped to screens `[DERIVED mapping]`

| # | Artboard | Route/component |
|---|---|---|
| 1 | Landing / Upload | `/` |
| 2 | Building World | `/build` |
| 3 | World HUD | `/world` overlay |
| 4 | Popup — Learn | popup state |
| 5 | Popup — Mind Map | popup state |
| 6 | Popup — Quiz (correct + wrong) | popup state |
| 7 | Advancement Toast | overlay |
| 8 | Advancement Tree | `Tab` screen |
| 9 | Codex | `E` screen |
| 10 | Pause / Settings | `Esc` screen |
| 11 | World Library | `/library` |
| 12 | Atlas (P1 preview) | `M` screen |
| 13 | Guardian Shrine | popup variant |
| 14 | Chrome & Components | gallery |
| 15 | Texture Atlas & Block Taxonomy | gallery |
| 16 | Typography & Tokens | gallery |
| 17 | Accessibility & Motion (CB / reduced / captions) | gallery |

### 12.2 Live design controls — permanently visible panel `[ERP, values exact]`

| Control | Range / options | Default |
|---|---|---|
| Zoom | 25–200% | **85%** |
| Layout | Sheet (1-col) · Contact sheet (3-up) · Focus (current) | Sheet |
| Artboard gap | 24–160px | **72** |
| World theme (FR-307) | 5 themes §2.4 | Classic Overworld |
| Display face (FR-1102) | Pixel Silkscreen-style · Atkinson Hyperlegible | Pixel |
| Texture scale | 1–8× | **4×** |
| Knowledge Units | 8–200 (demo density) | **58** |
| Emissive glow | 0–5 | **2.4** |
| Film grain | 0–15% | **5%** |
| Drifting motes | 0–200 | **70** |
| Volume | 0–100% | **60%** |
| Overlays | GRID · GUIDES · CALLOUTS · CB PATTERN · REDUCE MOTION · LABELS (toggles) | off |
| Actions | ⤢ FIT · 🎲 RESEED · ↺ RESET · { } TOKENS · EXPORT CURRENT STATE | — |

All controls apply **live** to every artboard. Session panel (live, real state): Level · XP 0/100 · Pickaxe WOODEN · KUs learned · Advancements 0/22 · Simpler used · 🗺 OPEN ATLAS (P1) · ↺ RESET SESSION. Clicking any ore/block/advancement row opens the **real** Knowledge Popup — *"Everything you earn is real state."* `[ERP]`

### 12.3 Export `[ERP]`
Scope: whole file / current artboard · PNG resolution 1×/2×/3× · **⬇ .SVG · ⬇ .PNG · ⧧ COPY SVG MARKUP · ⬇ DESIGN-TOKENS.JSON**. Vector output bakes live state (theme, texture scale, KU density, glow, overlays). Pixel lettering = rect/path geometry; textures = 16×16 rect grids → exports are pixel-exact. Implementation: `resvg` + `tiny-skia` (pure Rust, wasm).

### 12.4 design-tokens.json (export shape)

```json
{
  "meta": { "file": "E-MINECRAFT-DESIGN-1.0.0", "seed": "9F27C0DE", "theme": "classic_overworld", "version": "1.0.0" },
  "color": { "grass": "#6FCF4A", "dirt": "#9B6A3C", "stone": "#8A8A8A", "silver": "#C6C6C6",
             "xp": "#7FEF3F", "gold": "#FCDC5F", "diamond": "#4AEDD9", "redstone": "#FF4B4B",
             "deepslate": "#2B2B33", "scrim": "rgba(16,12,24,0.72)", "outline": "#000000",
             "bevelLight": "#FFFFFF", "bevelDark": "#3F3F3F", "tooltipBorder": "#2D0A63",
             "tooltipBg": "#100010", "hoverBlue": "#7C8CD9" },
  "type": { "display": "Silkscreen", "body": "Atkinson Hyperlegible", "pixelMin": 16, "shadowOffset": 2 },
  "space": [4, 8, 12, 16, 24, 32, 48, 64, 72],
  "chrome": { "outline": 2, "bevel": 2, "radius": 0, "scrollbar": 12 },
  "render": { "textureScale": 4, "glow": 2.4, "grain": 0.05, "motes": 70, "dprCap": 2 },
  "motion": { "popupMs": 120, "toastMs": 200, "toastDwellMs": 5000, "crackStages": 10 },
  "audio": { "volume": 0.6, "muted": false },
  "dims": { "popup": [640, 480], "popupHeader": 48, "toast": [320, 64], "icon": 32, "hotbarSlots": 9 }
}
```

---

## 13. World Rendering Art Direction `[PRD §11.2, §8]`

Static sun + baked vertex AO (4 levels) — no per-frame shadow recompute · fog per theme §2.4 · emissive accents via masks × `glow` · drifting motes (ambient life, reduced-motion off) · film grain overlay · bedrock border wall + distance fog · spawn = Library hub (title monument, coverage board, signposts, tutorial signs, exit/save totem) · view distance 6 chunks (3 Lite) · one rAF loop, damped pointer-lock camera · 60fps integrated GPU @1080p, ≥30 Lite, **no quality drop while dragging/looking** · day/night cosmetic 10-min day (P1), weather off.

---

## 14. Accessibility (P0) `[PRD FR-1102/1103, NFR-09]`

Font toggle pixel↔Atkinson · UI scale 100–150% · CB patterns §2.5 · reduced-motion §10 · full keyboard path (upload→break→learn→quiz→advance) with focus trap in popups and diamond focus rings · captions for every cue · WCAG 2.1 AA on all 2D UI · hit targets ≥40px (48 touch P1) · TTS button on Learn tab (P1) · nothing signaled by color alone.

---

## 15. Implementation Mapping (Rust stack)

| Design layer | Implementation |
|---|---|
| Tokens | `design-tokens.json` → CSS custom properties (Leptos) + wgpu uniform buffer (glow/fog/theme) |
| Textures | Procedural recipe crate → atlas at startup; deterministic seed; exported as SVG rect grids |
| Chrome/components | Leptos component crate, one grammar module (§4) reused everywhere |
| Motion | CSS transitions (UI) + engine tweens (world); single reduced-motion gate |
| Mind map / Atlas / exports | SVG scene graph → `resvg`/`tiny-skia` PNG; JSON per §20.4 |
| Gallery `/design` | Same components, live token store, ERP control panel §12.2 |
| Audio | WebAudio graph in Rust; master gain = mute/volume; captions bus |

---

## 16. Design Definition of Done (audit before delivery)

- [ ] Every surface obeys §4: 2px outlines, bevels, **zero radius**, styled scrollbars, purple tooltips.
- [ ] Popup exactly 640×480 logical / 48px dirt header / 32×32 bobbing icon / 120ms entrance; Mind Map tab **hidden** on skip; keys never stick after close.
- [ ] Toast exactly 320×64 / 200ms / 5s dwell / hover-pause / max 3 / click→insight.
- [ ] HUD matches §8.3; mute always visible top-right, default on 60%, instant silence; captions pulses work.
- [ ] All 16×16 textures original + procedural; every ore family has pattern + silhouette; CB overlay audit passes.
- [ ] Palette locked to §2; approved contrast pairs verified; pixel text ≥16px with 2px shadow.
- [ ] Reduced-motion makes every §10 motion instant; Atkinson toggle + UI scale 100–150% work everywhere.
- [ ] Gallery `/design` reproduces ERP controls with exact defaults (85% / 72 / 4× / 58 / 2.4 / 5% / 70 / 60%); exports SVG/PNG 1–3× + tokens JSON pixel-exact from live state.
- [ ] 2D Expedition Map uses identical chrome and completes the same loop.
- [ ] Art audit: **zero Mojang assets/fonts/sounds**; OFL + CC0 license log complete; AI disclosure on every teaching surface.
- [ ] Session panel shows only real state — no demo numbers in product UI.

---

*End of DESIGN.md v1.0.0 — consolidates ERP.html (Design File v1.0.0) and PRD §10. Change via version bump + ADR only.*