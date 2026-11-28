use serde::{Deserialize, Serialize};

/// Five canonical world themes (FR-307, `Design.md` §2.4, `CONTRACTS.md` §2).
/// `enchanted_forest_science` is an accepted serde alias of `EnchantedForest`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldTheme {
    #[default]
    ClassicOverworld,
    CrystalCavesLabs,
    #[serde(alias = "ruins_desert_temples")]
    RuinsAndDesertTemples,
    #[serde(alias = "enchanted_forest_science")]
    EnchantedForest,
    FloatingIslands,
}

impl WorldTheme {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClassicOverworld => "classic_overworld",
            Self::CrystalCavesLabs => "crystal_caves_labs",
            Self::RuinsAndDesertTemples => "ruins_and_desert_temples",
            Self::EnchantedForest => "enchanted_forest",
            Self::FloatingIslands => "floating_islands",
        }
    }

    pub const fn default_biome(self) -> &'static str {
        match self {
            Self::ClassicOverworld => "meadow_hills",
            Self::CrystalCavesLabs => "crystal_forest",
            Self::RuinsAndDesertTemples => "sandstone_ruins",
            Self::EnchantedForest => "enchanted_grove",
            Self::FloatingIslands => "sky_archipelago",
        }
    }

    /// Infer theme from document text/subject keywords (FR-307).
    pub fn infer_from_text(text: &str) -> Self {
        let lower = text.to_ascii_lowercase();
        if lower.contains("photosynthesis")
            || lower.contains("chloroplast")
            || lower.contains("molecule")
            || lower.contains("chemistry")
            || lower.contains("biology")
            || lower.contains("cell")
        {
            Self::CrystalCavesLabs
        } else if lower.contains("theorem")
            || lower.contains("calculus")
            || lower.contains("equation")
            || lower.contains("matrix")
        {
            Self::FloatingIslands
        } else if lower.contains("empire")
            || lower.contains("dynasty")
            || lower.contains("ancient")
            || lower.contains("century")
        {
            Self::RuinsAndDesertTemples
        } else if lower.contains("novel")
            || lower.contains("poem")
            || lower.contains("narrative")
            || lower.contains("story")
        {
            Self::EnchantedForest
        } else {
            Self::ClassicOverworld
        }
    }
}

/// Block taxonomy per PRD §8.3 and FR-406 (single source of truth in `schemas`).
pub use crate::schemas::CurriculumBlockType;

impl CurriculumBlockType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KnowledgeOre => "knowledge_ore",
            Self::InsightCrystal => "insight_crystal",
            Self::StoryCampfire => "story_campfire",
            Self::FormulaPlinth => "formula_plinth",
        }
    }
}

/// Colorblind pattern family IDs (1..=8) per `Design.md` §2.5 (FR-1102/1103).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CbPatternFamily {
    DiagonalStripes,
    DotGrid,
    Chevrons,
    ConcentricRings,
    Crosshatch,
    Triangles,
    HorizontalWaves,
    PlusGrid,
}

impl CbPatternFamily {
    pub const ALL: [Self; 8] = [
        Self::DiagonalStripes,
        Self::DotGrid,
        Self::Chevrons,
        Self::ConcentricRings,
        Self::Crosshatch,
        Self::Triangles,
        Self::HorizontalWaves,
        Self::PlusGrid,
    ];

    pub const fn from_index(idx: usize) -> Self {
        Self::ALL[idx % 8]
    }
}

/// Returns true if a block name is a placeable decorative or utility block (FR-406).
/// Curriculum blocks (`knowledge_ore`, `insight_crystal`, `rune_door`, `border_bedrock`, etc.) are never placeable.
pub fn is_block_placeable(block: &str) -> bool {
    if block == "chapter_stone" {
        return false;
    }
    crate::blocks::BlockKind::from_wire_name(block)
        .map(|b| b.is_placeable_by_player())
        .unwrap_or(false)
}
