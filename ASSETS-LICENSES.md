# Asset & Font Licensing Manifest (`PRD.md` §14 · `DoD-20`)

This repository contains **zero** Mojang, Microsoft, or third-party proprietary textures, models, audio files, or fonts. Every visual, typographical, and audio asset is either permissively licensed (SIL OFL 1.1) or 100% procedurally generated in Rust at runtime under CC0 / MIT-OR-Apache-2.0.

## 1. Self-Hosted Fonts (`crates/client-app/assets/fonts/`)

| Font Family | Files | Author | License | License File |
|---|---|---|---|---|
| **Silkscreen** | `Silkscreen-Regular.ttf`, `Silkscreen-Bold.ttf` | Jason Kottke | SIL Open Font License 1.1 | `crates/client-app/assets/fonts/LICENSE-SILKSCREEN-OFL.txt` |
| **Jersey 10** | `Jersey10-Regular.ttf` | Sarah Cadigan-Fried | SIL Open Font License 1.1 | `crates/client-app/assets/fonts/LICENSE-JERSEY10-OFL.txt` |
| **Atkinson Hyperlegible** | `AtkinsonHyperlegible-Regular.ttf`, `AtkinsonHyperlegible-Bold.ttf`, `AtkinsonHyperlegible-Italic.ttf` | Braille Institute of America | SIL Open Font License 1.1 | `crates/client-app/assets/fonts/LICENSE-ATKINSON-OFL.txt` |

All font checksums and license files are automatically verified in CI by `qa_art_audit::dod20_ofl_license_log_complete_and_font_sha256_verified`.

## 2. Textures & Icons (100% Procedural — CC0 / Original)

- **16×16 Voxel Texture Atlas:** Procedurally synthesized in Rust inside `crates/client-engine/src/atlas.rs` from our original color tokens (`DESIGN.md` §2.2 & §5). Zero external PNG/JPG sprite sheets are shipped.
- **UI Chrome & Block Icons:** Rendered via procedural pixel canvases (`crates/client-app/src/ui/primitives.rs`) and inline SVG/CSS.

## 3. Audio (100% Procedural Web Audio — CC0 / Original)

- **Sound Effects & Cozy Chimes:** Procedurally synthesized at runtime via the Web Audio API (`crates/client-engine/src/audio.rs`) using oscillator envelopes and noise filters. Zero external `.ogg`, `.wav`, or `.mp3` files are bundled.
- **Accessibility Captions:** Every procedural sound cue emits a visual caption pulse (`FR-1102`) and honors the top-right mute control (`M` is World Map; mute is dedicated top-right HUD control).

## 4. Legal & Trademark Notice (`PRD.md` §14)

- **AI Disclosure:** Every teaching surface, quiz modal, and exported artifact displays the canonical notice `emc_core::AI_DISCLOSURE_TEXT`: `"AI-generated study aid — verify with your source."`
- **Trademark Clearance Note:** Prior to public commercial launch, external legal counsel must clear the product name and branding under `PRD.md` §14 (NOT AN OFFICIAL MINECRAFT PRODUCT; NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT).
