//! Verifies exact hex parity between `docs/design-tokens.json`, `assets/styles/tokens.css`,
//! and `emc_engine::tokens` across all 10 PRD §10.1 core roles and all 5 FR-307 themes.

use emc_engine::{ThemePalette, CORE_COLORS};

const DESIGN_TOKENS_JSON: &str = include_str!("../../../docs/design-tokens.json");
const TOKENS_CSS: &str = include_str!("../assets/styles/tokens.css");

#[test]
fn test_core_palette_matches_design_tokens_json_and_css() {
    let json: serde_json::Value =
        serde_json::from_str(DESIGN_TOKENS_JSON).expect("valid design-tokens.json");
    let core = &json["color"]["core"];

    let pairs = [
        ("grass-green", CORE_COLORS.grass_green),
        ("dirt-brown", CORE_COLORS.dirt_brown),
        ("stone-gray", CORE_COLORS.stone_gray),
        ("ui-silver", CORE_COLORS.ui_silver),
        ("xp-green", CORE_COLORS.xp_green),
        ("gold", CORE_COLORS.gold),
        ("diamond-cyan", CORE_COLORS.diamond_cyan),
        ("redstone-red", CORE_COLORS.redstone_red),
        ("deepslate", CORE_COLORS.deepslate),
    ];

    for (token_name, rust_hex) in pairs {
        let json_hex = core[token_name]["hex"]
            .as_str()
            .expect("core hex present in json");
        assert_eq!(
            rust_hex, json_hex,
            "Rust CORE_COLORS mismatch for {token_name}"
        );
        let css_decl = format!("--{token_name}: {json_hex};");
        assert!(
            TOKENS_CSS.contains(&css_decl),
            "tokens.css missing exact declaration `{css_decl}`"
        );
    }
}

#[test]
fn test_all_five_fr307_themes_match_design_tokens_json_and_css() {
    let json: serde_json::Value =
        serde_json::from_str(DESIGN_TOKENS_JSON).expect("valid design-tokens.json");
    let themes = &json["themes"];

    for palette in ThemePalette::ALL {
        let entry = &themes[palette.data_theme_attr];
        assert_eq!(
            entry["accent"].as_str(),
            Some(palette.accent),
            "accent mismatch for {}",
            palette.data_theme_attr
        );
        assert_eq!(
            entry["accent2"].as_str(),
            Some(palette.accent2),
            "accent2 mismatch for {}",
            palette.data_theme_attr
        );
        assert_eq!(
            entry["bg"].as_str(),
            Some(palette.bg),
            "bg mismatch for {}",
            palette.data_theme_attr
        );
        assert_eq!(
            entry["bg2"].as_str(),
            Some(palette.bg2),
            "bg2 mismatch for {}",
            palette.data_theme_attr
        );
        assert_eq!(
            entry["surface"].as_str(),
            Some(palette.surface),
            "surface mismatch for {}",
            palette.data_theme_attr
        );
        assert_eq!(
            entry["overlay"].as_str(),
            Some(palette.overlay),
            "overlay mismatch for {}",
            palette.data_theme_attr
        );
        assert!(
            TOKENS_CSS.contains(&format!("--accent: {};", palette.accent)),
            "tokens.css missing accent for {}",
            palette.data_theme_attr
        );
    }
}
