use serde::{Deserialize, Serialize};

/// Block taxonomy per PRD §8.3 and Design.md §2.5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    // Curriculum blocks (cannot be placed by player, FR-406)
    KnowledgeOre,
    InsightCrystal,
    RuneDoor,
    QuizChest,
    GlossaryPlinth,
    DiagramPainting,
    CampfireSign,
    BookshelfBlock,
    BeaconOfRecall,
    GuardianShrine,
    BedrockBorder,

    // Terrain & structural blocks
    GrassBlock,
    DirtBlock,
    StoneBlock,
    DeepslateBlock,
    OakPlanks,
    CraftingTable,
    Cobblestone,
    SandstoneBlock,
    CrystalGlass,
    MossyStone,
    CloudBlock,

    // Decoration blocks (re-rollable via decoration_nonce, FR-303)
    OakLog,
    OakLeaves,
    LanternBlock,
    GlowFlower,
    TorchBlock,
}

impl BlockKind {
    /// Curriculum blocks cannot be placed by the player (`FR-406`) and are never moved on decoration re-roll.
    pub fn is_curriculum_block(&self) -> bool {
        matches!(
            self,
            Self::KnowledgeOre
                | Self::InsightCrystal
                | Self::RuneDoor
                | Self::QuizChest
                | Self::GlossaryPlinth
                | Self::DiagramPainting
                | Self::CampfireSign
                | Self::BookshelfBlock
                | Self::BeaconOfRecall
                | Self::GuardianShrine
                | Self::BedrockBorder
        )
    }

    /// Whether the player is allowed to place this block (`FR-406`).
    /// Beacons of Recall are explicitly placeable to create personal review points.
    pub fn is_placeable_by_player(&self) -> bool {
        matches!(self, Self::BeaconOfRecall) || !self.is_curriculum_block()
    }

    /// Canonical wire name used in chunk palettes, manifests, and progress events.
    pub const fn wire_name(&self) -> &'static str {
        match self {
            Self::KnowledgeOre => "knowledge_ore",
            Self::InsightCrystal => "insight_crystal",
            Self::RuneDoor => "rune_door",
            Self::QuizChest => "quiz_chest",
            Self::GlossaryPlinth => "formula_plinth",
            Self::DiagramPainting => "diagram_painting",
            Self::CampfireSign => "story_campfire",
            Self::BookshelfBlock => "lore_bookshelf",
            Self::BeaconOfRecall => "beacon_of_recall",
            Self::GuardianShrine => "guardian_shrine",
            Self::BedrockBorder => "border_bedrock",
            Self::GrassBlock => "grass_block",
            Self::DirtBlock => "dirt",
            Self::StoneBlock => "stone",
            Self::DeepslateBlock => "deepslate",
            Self::OakPlanks => "oak_planks",
            Self::CraftingTable => "crafting_table",
            Self::Cobblestone => "cobblestone",
            Self::SandstoneBlock => "sandstone_block",
            Self::CrystalGlass => "crystal_glass",
            Self::MossyStone => "mossy_stone",
            Self::CloudBlock => "cloud_block",
            Self::OakLog => "oak_log",
            Self::OakLeaves => "oak_leaves",
            Self::LanternBlock => "lantern",
            Self::GlowFlower => "oak_sapling",
            Self::TorchBlock => "torch_block",
        }
    }

    /// Parse a wire name (chunk palette / manifest block name) into a `BlockKind`.
    pub fn from_wire_name(name: &str) -> Option<Self> {
        match name {
            "knowledge_ore" => Some(Self::KnowledgeOre),
            "insight_crystal" => Some(Self::InsightCrystal),
            "rune_door" => Some(Self::RuneDoor),
            "quiz_chest" => Some(Self::QuizChest),
            "formula_plinth" | "glossary_plinth" => Some(Self::GlossaryPlinth),
            "diagram_painting" => Some(Self::DiagramPainting),
            "story_campfire" | "campfire_sign" => Some(Self::CampfireSign),
            "lore_bookshelf" | "bookshelf_block" => Some(Self::BookshelfBlock),
            "beacon_of_recall" => Some(Self::BeaconOfRecall),
            "guardian_shrine" => Some(Self::GuardianShrine),
            "border_bedrock" | "bedrock_border" => Some(Self::BedrockBorder),
            "grass_block" => Some(Self::GrassBlock),
            "dirt" | "dirt_block" => Some(Self::DirtBlock),
            "stone" | "stone_block" | "chapter_stone" => Some(Self::StoneBlock),
            "deepslate" | "deepslate_block" => Some(Self::DeepslateBlock),
            "oak_planks" => Some(Self::OakPlanks),
            "crafting_table" => Some(Self::CraftingTable),
            "cobblestone" => Some(Self::Cobblestone),
            "sandstone_block" | "sandstone" => Some(Self::SandstoneBlock),
            "crystal_glass" => Some(Self::CrystalGlass),
            "mossy_stone" => Some(Self::MossyStone),
            "cloud_block" => Some(Self::CloudBlock),
            "oak_log" => Some(Self::OakLog),
            "oak_leaves" => Some(Self::OakLeaves),
            "lantern" | "lantern_block" => Some(Self::LanternBlock),
            "glow_flower" | "oak_sapling" => Some(Self::GlowFlower),
            "torch_block" | "torch" => Some(Self::TorchBlock),
            _ => None,
        }
    }

    /// Whether breaking this block requires at least an Iron Pickaxe (`FR-403`, `§9.2`).
    pub fn requires_iron_pickaxe(&self) -> bool {
        matches!(self, Self::InsightCrystal)
    }

    /// Whether this block is unbreakable (`FR-306`).
    pub fn is_unbreakable(&self) -> bool {
        matches!(
            self,
            Self::BedrockBorder | Self::GuardianShrine | Self::RuneDoor
        )
    }

    /// Redundant colorblind pattern family (`1..=8`, Design.md §2.5, FR-1102/1103).
    pub fn colorblind_pattern_family(&self) -> u8 {
        match self {
            Self::KnowledgeOre => 1,    // diagonal stripes
            Self::InsightCrystal => 2,  // dot grid
            Self::RuneDoor => 3,        // chevrons
            Self::QuizChest => 4,       // concentric rings
            Self::GlossaryPlinth => 5,  // crosshatch
            Self::DiagramPainting => 6, // triangles
            Self::BeaconOfRecall => 7,  // horizontal waves
            Self::GuardianShrine => 8,  // plus-grid
            _ => 1,
        }
    }
}
