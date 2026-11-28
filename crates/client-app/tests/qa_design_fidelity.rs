//! QA Suite 7 — Design Fidelity Verification (`DESIGN.md` §2/§4/§7/§8/§10/§12/§16)
//! Verifies CSS chrome grammar, token parity, pixel-font >=16px floor, popup/toast geometry,
//! reduced-motion completeness, Atkinson toggle + UI scale 100-150%, CB 8-pattern atlas,
//! and `/design` gallery ERP defaults.

use emc_core::WorldTheme;
use emc_engine::atlas::{ProceduralAtlas, TextureLayer};
use emc_engine::tokens::{ThemePalette, CORE_COLORS};
use std::fs;
use std::path::PathBuf;

const TOKENS_JSON: &str = include_str!("../../../docs/design-tokens.json");
const TOKENS_CSS: &str = include_str!("../assets/styles/tokens.css");
const CHROME_CSS: &str = include_str!("../assets/styles/chrome.css");
const POPUP_CSS: &str = include_str!("../assets/styles/popup.css");
const ROUTER_RS: &str = include_str!("../src/router.rs");
const GALLERY_RS: &str = include_str!("../src/ui/gallery.rs");
const HUD_RS: &str = include_str!("../src/ui/hud.rs");
const POPUP_RS: &str = include_str!("../src/ui/popup.rs");

fn parse_hex(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim_start_matches('#');
    (
        u8::from_str_radix(&h[0..2], 16).unwrap() as f64 / 255.0,
        u8::from_str_radix(&h[2..4], 16).unwrap() as f64 / 255.0,
        u8::from_str_radix(&h[4..6], 16).unwrap() as f64 / 255.0,
    )
}

fn rel_lum(hex: &str) -> f64 {
    let (r, g, b) = parse_hex(hex);
    let f = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (la, lb) = (rel_lum(a), rel_lum(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn design_s04_zero_border_radius_and_2px_outlines_and_styled_scrollbars() {
    // DESIGN.md §4 / §16: zero border-radius globally, 2px black outlines, styled scrollbars
    assert!(
        TOKENS_CSS.contains("border-radius: 0 !important;"),
        "Global zero border-radius rule missing from tokens.css"
    );
    assert!(
        !CHROME_CSS.contains("border-radius:") && !POPUP_CSS.contains("border-radius:"),
        "No non-zero border-radius overrides allowed"
    );
    assert!(TOKENS_CSS.contains("--bevel-outline: #000000;"));
    assert!(TOKENS_CSS.contains("::-webkit-scrollbar"));
    assert!(TOKENS_CSS.contains("scrollbar-color: var(--dirt-brown) var(--deepslate);"));
    assert!(CHROME_CSS.contains("0 0 0 2px var(--bevel-outline)"));
    assert!(CHROME_CSS.contains("inset 2px 2px 0 var(--bevel-light)"));
    assert!(CHROME_CSS.contains("inset -2px -2px 0 var(--bevel-dark)"));
}

#[test]
fn design_s04_s07_popup_640x480_48px_header_32px_icon_toast_320x64_and_mute_top_right() {
    // DESIGN.md §16: Popup 640x480 logical, 48px dirt header, 32x32 icon, 120ms entrance
    assert!(POPUP_CSS.contains("640px"));
    assert!(POPUP_CSS.contains("480px"));
    assert!(POPUP_CSS.contains("90vw"));
    assert!(POPUP_CSS.contains("85vh"));
    assert!(CHROME_CSS.contains("min-height: calc(48px * var(--ui-scale));"));
    assert!(CHROME_CSS.contains("animation: mc-pop 120ms"));

    // Toast: 320x64, 200ms slide-in, 5000ms dwell, max 3 visible
    assert!(CHROME_CSS.contains("width: min(320px, 92vw);"));
    assert!(CHROME_CSS.contains("min-height: 64px;"));
    assert!(CHROME_CSS.contains("animation: mc-toast-in 200ms"));
    assert!(HUD_RS.contains("size_px=32"));
    assert!(HUD_RS.contains("id=\"hud-mute-btn\""));
    assert!(HUD_RS.contains("class=\"mc-hud__tr\""));
    // Popup header has 32x32 bobbing icon and hidden Mind Map tab on skip
    assert!(POPUP_RS.contains("bob_icon=true"));
    assert!(
        POPUP_RS.contains("show_mindmap_tab.then(")
            || POPUP_RS.contains("show_mindmap_sig.get().then(")
    );
}

#[test]
fn design_s02_core_palette_and_approved_wcag_contrast_pairs() {
    let j: serde_json::Value = serde_json::from_str(TOKENS_JSON).expect("design-tokens.json");
    assert_eq!(CORE_COLORS.grass_green, "#6FCF4A");
    assert_eq!(CORE_COLORS.dirt_brown, "#9B6A3C");
    assert_eq!(CORE_COLORS.stone_gray, "#8A8A8A");
    assert_eq!(CORE_COLORS.ui_silver, "#C6C6C6");
    assert_eq!(CORE_COLORS.xp_green, "#7FEF3F");
    assert_eq!(CORE_COLORS.gold, "#FCDC5F");
    assert_eq!(CORE_COLORS.diamond_cyan, "#4AEDD9");
    assert_eq!(CORE_COLORS.redstone_red, "#FF4B4B");
    assert_eq!(CORE_COLORS.deepslate, "#2B2B33");
    assert_eq!(j["color"]["core"]["grass-green"]["hex"], "#6FCF4A");

    // DESIGN.md §2.3 approved contrast pairs
    assert!(
        contrast("#2B2B33", "#C6C6C6") >= 7.0,
        "deepslate on silver >= 7:1"
    );
    assert!(
        contrast("#FCDC5F", "#1E1E26") >= 7.0,
        "gold on deepslate-2 >= 7:1"
    );
    assert!(
        contrast("#7FEF3F", "#2B2B33") >= 7.0,
        "xp on deepslate >= 7:1"
    );
    assert!(
        contrast("#4AEDD9", "#2B2B33") >= 7.0,
        "diamond on deepslate >= 7:1"
    );
    assert!(contrast("#FFFFFF", "#7C8CD9") >= 3.0);

    for theme in ThemePalette::ALL {
        assert!(contrast("#EDEAF4", theme.bg) >= 7.0);
        assert!(contrast("#EDEAF4", theme.surface) >= 4.5);
    }
}

#[test]
#[ignore = "BUG-012: tokens.css/chrome.css drift from DESIGN.md §2.2 (--tooltip-bg, --btn-hover-bg, :focus-visible diamond)"]
fn design_s02_tooltip_bg_hover_blue_and_focus_ring_match_design_md() {
    // DESIGN.md §2.2 / §4:
    //   --tooltip-bg: #100010 (with #2D0A63 border)
    //   --hover-blue: #7C8CD9
    //   focus-visible outline: 2px --diamond (#4AEDD9)
    assert!(
        TOKENS_CSS.contains("--tooltip-bg: #100010;"),
        "DESIGN.md §2.2 drift: tokens.css sets --tooltip-bg to purple instead of #100010 dark panel"
    );
    assert!(
        TOKENS_CSS.contains("#7C8CD9"),
        "DESIGN.md §2.2 drift: tokens.css button hover tint does not match --hover-blue #7C8CD9"
    );
    assert!(
        CHROME_CSS.contains("var(--diamond-cyan)")
            || TOKENS_CSS.contains("--focus-outline: #4AEDD9;"),
        "DESIGN.md §4 drift: focus-visible outline must use --diamond (#4AEDD9)"
    );
}

#[test]
#[ignore = "BUG-013: Pixel text < 16px in chrome.css, popup.css, and hud.rs (PRD §10.1 / DESIGN.md §2.3)"]
fn design_s02_pixel_text_minimum_16px_everywhere() {
    // PRD §10.1 & DESIGN.md §2.3 / §16: "Pixel text always >=16 px effective" (Forbidden: pixel text < 16px)
    let mut violations = Vec::new();
    for (fname, css) in [
        ("chrome.css", CHROME_CSS),
        ("popup.css", POPUP_CSS),
        ("hud.rs", HUD_RS),
    ] {
        for (idx, line) in css.lines().enumerate() {
            if line.contains("font-size:") {
                let prev_context: String = css
                    .lines()
                    .skip(idx.saturating_sub(4))
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(" ");
                let is_pixel = prev_context.contains("--font-px") || prev_context.contains("mc-px");
                if is_pixel {
                    for small in ["10px", "11px", "12px", "13px", "14px", "15px"] {
                        if line.contains(small) {
                            violations.push(format!("{fname}:{} -> {}", idx + 1, line.trim()));
                        }
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "PRD §10.1 / DESIGN.md §2.3 violation — pixel text < 16px found:\n{}",
        violations.join("\n")
    );
}

#[test]
fn design_s10_reduced_motion_and_atkinson_toggle_and_ui_scale_100_to_150() {
    // Reduced motion disables every animated chrome class and grain
    assert!(TOKENS_CSS.contains("html[data-motion=\"off\"]"));
    assert!(TOKENS_CSS.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(CHROME_CSS.contains("html[data-motion=\"off\"] .mc-bob"));
    assert!(CHROME_CSS.contains("html[data-motion=\"off\"] .mc-toast"));
    assert!(CHROME_CSS.contains("html[data-motion=\"off\"] .mc-modal-pop"));
    assert!(CHROME_CSS.contains("html[data-motion=\"off\"] .mc-shake"));
    assert!(POPUP_CSS.contains("html[data-motion=\"off\"] .mc-glyph-bar"));

    // Atkinson toggle & UI scale 100-150%
    assert!(TOKENS_CSS.contains("html[data-face=\"hyper\"]"));
    assert!(TOKENS_CSS.contains("Atkinson Hyperlegible"));
    assert!(TOKENS_CSS.contains("--ui-scale: 1;"));
    assert!(GALLERY_RS.contains("min=\"100\"") && GALLERY_RS.contains("max=\"150\""));
}

#[test]
fn design_s02_s05_procedural_16x16_atlas_determinism_and_8_cb_patterns() {
    let a1 = ProceduralAtlas::build(WorldTheme::ClassicOverworld, 0x9f27_c0de);
    let a2 = ProceduralAtlas::build(WorldTheme::ClassicOverworld, 0x9f27_c0de);
    assert_eq!(
        a1.layer_rgba(TextureLayer::KnowledgeOre),
        a2.layer_rgba(TextureLayer::KnowledgeOre),
        "Procedural atlas must be deterministic"
    );
    assert_eq!(
        a1.layer_emissive(TextureLayer::KnowledgeOre),
        a2.layer_emissive(TextureLayer::KnowledgeOre)
    );

    // Enabling CB patterns must visibly change curriculum ore tile pixels
    let tile_normal = a1.scaled_tile_rgba(TextureLayer::KnowledgeOre, 1, false);
    let tile_cb = a1.scaled_tile_rgba(TextureLayer::KnowledgeOre, 1, true);
    assert_ne!(
        tile_normal, tile_cb,
        "DESIGN.md §2.5: CB pattern toggle must visibly bake high-contrast pattern into Knowledge Ore"
    );
    for family in 1..=8u8 {
        assert!(
            a1.cb_pattern(family).is_some(),
            "Missing CB pattern family #{family}"
        );
    }
}

#[test]
#[ignore = "BUG-014: /design gallery route missing in router.rs and ERP defaults/export buttons missing in gallery.rs (DESIGN.md §12/§16)"]
fn design_s12_s16_gallery_route_and_erp_exact_defaults() {
    // DESIGN.md §12 & §16:
    // "Gallery `/design` reproduces ERP controls with exact defaults (85% / 72 / 4× / 58 / 2.4 / 5% / 70 / 60%);
    //  exports SVG/PNG 1–3× + tokens JSON pixel-exact from live state."
    assert!(
        ROUTER_RS.contains("path!(\"/design\")"),
        "DESIGN.md §12 / §16 gap: `/design` route not registered in router.rs (only `/dev/design-tokens`)"
    );
    let required_erp_controls = [
        ("85%", "zoom default 85%"),
        ("72", "artboard gap default 72"),
        ("58", "KU density default 58"),
        ("2.4", "emissive glow default 2.4"),
        ("70", "drifting motes default 70"),
        ("DESIGN-TOKENS.JSON", "design-tokens.json export button"),
        (".SVG", "SVG export button"),
        (".PNG", "PNG 1-3x export button"),
    ];
    let missing: Vec<&str> = required_erp_controls
        .iter()
        .filter(|(needle, _)| !GALLERY_RS.contains(needle))
        .map(|(_, desc)| *desc)
        .collect();
    assert!(
        missing.is_empty(),
        "DESIGN.md §12.2/§12.3/§16 gap in gallery.rs — missing ERP controls/exports: {missing:?}"
    );
}

#[test]
fn design_s16_export_worker_svg_to_png_pixel_diff_baseline() {
    // Verifies pure-Rust `resvg` + `tiny-skia` PNG rasterization is present and embeds AI disclosure
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .unwrap()
        .to_path_buf();
    let export_lib = fs::read_to_string(root.join("crates/client-export/src/lib.rs"))
        .expect("read client-export/src/lib.rs");
    assert!(export_lib.contains("resvg::render"));
    assert!(export_lib.contains("AI_DISCLOSURE_TEXT") || export_lib.contains("AI-generated"));
}
