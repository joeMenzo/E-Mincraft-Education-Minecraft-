//! Canonical design tokens mirrored from `docs/design-tokens.json` and `PRD §10.1`.
//! Verified by automated parity tests against `docs/design-tokens.json` and `tokens.css`.

use emc_core::WorldTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreColors {
    pub grass_green: &'static str,
    pub dirt_brown: &'static str,
    pub stone_gray: &'static str,
    pub ui_silver: &'static str,
    pub xp_green: &'static str,
    pub gold: &'static str,
    pub diamond_cyan: &'static str,
    pub redstone_red: &'static str,
    pub deepslate: &'static str,
    pub amethyst: &'static str,
    pub copper: &'static str,
    pub lapis: &'static str,
    pub quartz: &'static str,
}

pub const CORE_COLORS: CoreColors = CoreColors {
    grass_green: "#6FCF4A",
    dirt_brown: "#9B6A3C",
    stone_gray: "#8A8A8A",
    ui_silver: "#C6C6C6",
    xp_green: "#7FEF3F",
    gold: "#FCDC5F",
    diamond_cyan: "#4AEDD9",
    redstone_red: "#FF4B4B",
    deepslate: "#2B2B33",
    amethyst: "#9B6BFF",
    copper: "#E07A3C",
    lapis: "#3C6EE0",
    quartz: "#E8E4D8",
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemePalette {
    pub theme: WorldTheme,
    pub data_theme_attr: &'static str,
    pub label: &'static str,
    pub accent: &'static str,
    pub accent2: &'static str,
    pub bg: &'static str,
    pub bg2: &'static str,
    pub surface: &'static str,
    pub overlay: &'static str,
    pub biomes: [&'static str; 4],
    pub fog_color: [f32; 3],
    pub sun_color: [f32; 3],
    pub ambient_color: [f32; 3],
}

impl ThemePalette {
    pub const fn for_theme(theme: WorldTheme) -> Self {
        match theme {
            WorldTheme::ClassicOverworld => Self {
                theme,
                data_theme_attr: "classic_overworld",
                label: "Classic Overworld",
                accent: "#6FCF4A",
                accent2: "#4AEDD9",
                bg: "#14121A",
                bg2: "#1B1922",
                surface: "#23212C",
                overlay: "#2E2B39",
                biomes: ["#4E9A32", "#6FCF4A", "#8A8A8A", "#9B6A3C"],
                fog_color: [0.55, 0.72, 0.88],
                sun_color: [1.0, 0.96, 0.88],
                ambient_color: [0.42, 0.48, 0.56],
            },
            WorldTheme::CrystalCavesLabs => Self {
                theme,
                data_theme_attr: "crystal_caves_labs",
                label: "Crystal Caves / Labs",
                accent: "#4AEDD9",
                accent2: "#9B6BFF",
                bg: "#0F1620",
                bg2: "#141E2A",
                surface: "#1B2734",
                overlay: "#22323F",
                biomes: ["#2E7C86", "#4AEDD9", "#5A6E86", "#9B6BFF"],
                fog_color: [0.10, 0.22, 0.30],
                sun_color: [0.82, 0.96, 1.0],
                ambient_color: [0.28, 0.44, 0.52],
            },
            WorldTheme::RuinsAndDesertTemples => Self {
                theme,
                data_theme_attr: "ruins_and_desert_temples",
                label: "Ruins & Desert Temples",
                accent: "#FCDC5F",
                accent2: "#E07A3C",
                bg: "#1A1410",
                bg2: "#221A14",
                surface: "#2C2119",
                overlay: "#382A1F",
                biomes: ["#B08A46", "#FCDC5F", "#9B6A3C", "#E07A3C"],
                fog_color: [0.78, 0.64, 0.44],
                sun_color: [1.0, 0.92, 0.72],
                ambient_color: [0.52, 0.44, 0.34],
            },
            WorldTheme::EnchantedForest => Self {
                theme,
                data_theme_attr: "enchanted_forest",
                label: "Enchanted Forest",
                accent: "#9B6BFF",
                accent2: "#6FCF4A",
                bg: "#120F1C",
                bg2: "#191426",
                surface: "#221B33",
                overlay: "#2C2340",
                biomes: ["#4A3A72", "#9B6BFF", "#3E7A2E", "#6FCF4A"],
                fog_color: [0.24, 0.20, 0.38],
                sun_color: [0.90, 0.88, 1.0],
                ambient_color: [0.38, 0.34, 0.50],
            },
            WorldTheme::FloatingIslands => Self {
                theme,
                data_theme_attr: "floating_islands",
                label: "Floating Islands",
                accent: "#3C6EE0",
                accent2: "#4AEDD9",
                bg: "#0D1220",
                bg2: "#121A2C",
                surface: "#182238",
                overlay: "#1F2C46",
                biomes: ["#2A4C9A", "#3C6EE0", "#4AEDD9", "#7FA8E0"],
                fog_color: [0.36, 0.54, 0.82],
                sun_color: [0.96, 0.98, 1.0],
                ambient_color: [0.44, 0.54, 0.70],
            },
        }
    }

    pub const ALL: [Self; 5] = [
        Self::for_theme(WorldTheme::ClassicOverworld),
        Self::for_theme(WorldTheme::CrystalCavesLabs),
        Self::for_theme(WorldTheme::RuinsAndDesertTemples),
        Self::for_theme(WorldTheme::EnchantedForest),
        Self::for_theme(WorldTheme::FloatingIslands),
    ];

    pub fn parse_theme_str(raw: &str) -> WorldTheme {
        match raw.trim().to_ascii_lowercase().as_str() {
            "crystal" | "crystal_caves_labs" => WorldTheme::CrystalCavesLabs,
            "ruins" | "ruins_and_desert_temples" | "ruins_desert_temples" => {
                WorldTheme::RuinsAndDesertTemples
            }
            "enchanted" | "enchanted_forest" | "enchanted_forest_science" => {
                WorldTheme::EnchantedForest
            }
            "islands" | "floating_islands" => WorldTheme::FloatingIslands,
            _ => WorldTheme::ClassicOverworld,
        }
    }
}

/// Parses `#RRGGBB` into `[r, g, b, 255]`.
pub const fn parse_hex_rgba(hex: &str) -> [u8; 4] {
    let bytes = hex.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return [138, 138, 138, 255];
    }
    let r = (hex_nibble(bytes[1]) << 4) | hex_nibble(bytes[2]);
    let g = (hex_nibble(bytes[3]) << 4) | hex_nibble(bytes[4]);
    let b = (hex_nibble(bytes[5]) << 4) | hex_nibble(bytes[6]);
    [r, g, b, 255]
}

const fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}
