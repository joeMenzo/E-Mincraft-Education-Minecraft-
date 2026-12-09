//! Pure-Rust player inventory & crafting system.
//! - Starts completely empty (`PlayerInventory::empty()`) whenever a new game begins.
//! - 36 total slots: slots `0..9` are the HUD hotbar, slots `9..36` are backpack storage.
//! - Supports stacking, slot swap/merge, quick-transfer between hotbar and backpack,
//!   consuming placed blocks, and recipe-based crafting with strict material deduction.

use emc_core::ToolTier;
use emc_engine::{TextureLayer, VoxelId};
use serde::{Deserialize, Serialize};

pub const HOTBAR_SLOTS: usize = 9;
pub const BACKPACK_SLOTS: usize = 27;
pub const TOTAL_INVENTORY_SLOTS: usize = HOTBAR_SLOTS + BACKPACK_SLOTS;
pub const DEFAULT_MAX_STACK: u32 = 64;

/// Visual icon kind rendered in hotbar, inventory slots, and crafting recipes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemVisual {
    Block(TextureLayer),
    Pickaxe(ToolTier),
}

/// Static metadata for an inventory item (block, crafting material, or tool).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDef {
    pub id: &'static str,
    pub display_name: &'static str,
    pub visual: ItemVisual,
    pub placeable_wire: Option<&'static str>,
    pub drop_voxel: VoxelId,
    pub max_stack: u32,
    pub pickaxe_tier: Option<ToolTier>,
    pub category: &'static str,
}

pub const ITEM_CATALOG: &[ItemDef] = &[
    // Terrain & structural blocks
    ItemDef {
        id: "grass_block",
        display_name: "Grass Block",
        visual: ItemVisual::Block(TextureLayer::GrassSide),
        placeable_wire: Some("grass_block"),
        drop_voxel: VoxelId::GrassBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "dirt",
        display_name: "Dirt",
        visual: ItemVisual::Block(TextureLayer::Dirt),
        placeable_wire: Some("dirt"),
        drop_voxel: VoxelId::DirtBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "stone",
        display_name: "Stone",
        visual: ItemVisual::Block(TextureLayer::Stone),
        placeable_wire: Some("stone"),
        drop_voxel: VoxelId::StoneBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "cobblestone",
        display_name: "Cobblestone",
        visual: ItemVisual::Block(TextureLayer::Cobblestone),
        placeable_wire: Some("cobblestone"),
        drop_voxel: VoxelId::Cobblestone,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "deepslate",
        display_name: "Deepslate",
        visual: ItemVisual::Block(TextureLayer::Deepslate),
        placeable_wire: Some("deepslate"),
        drop_voxel: VoxelId::DeepslateBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "sandstone_block",
        display_name: "Sandstone",
        visual: ItemVisual::Block(TextureLayer::Sandstone),
        placeable_wire: Some("sandstone_block"),
        drop_voxel: VoxelId::SandstoneBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "mossy_stone",
        display_name: "Mossy Stone",
        visual: ItemVisual::Block(TextureLayer::MossyStone),
        placeable_wire: Some("mossy_stone"),
        drop_voxel: VoxelId::MossyStone,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "crystal_glass",
        display_name: "Crystal Glass",
        visual: ItemVisual::Block(TextureLayer::CrystalGlass),
        placeable_wire: Some("crystal_glass"),
        drop_voxel: VoxelId::CrystalGlass,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "cloud_block",
        display_name: "Cloud Block",
        visual: ItemVisual::Block(TextureLayer::Cloud),
        placeable_wire: Some("cloud_block"),
        drop_voxel: VoxelId::CloudBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "oak_log",
        display_name: "Oak Log",
        visual: ItemVisual::Block(TextureLayer::OakLog),
        placeable_wire: Some("oak_log"),
        drop_voxel: VoxelId::OakLog,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "oak_planks",
        display_name: "Oak Planks",
        visual: ItemVisual::Block(TextureLayer::OakPlanks),
        placeable_wire: Some("oak_planks"),
        drop_voxel: VoxelId::OakPlanks,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "crafting_table",
        display_name: "Crafting Table",
        visual: ItemVisual::Block(TextureLayer::CraftingTableTop),
        placeable_wire: Some("crafting_table"),
        drop_voxel: VoxelId::CraftingTable,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Utility",
    },
    ItemDef {
        id: "oak_leaves",
        display_name: "Oak Leaves",
        visual: ItemVisual::Block(TextureLayer::OakLeaves),
        placeable_wire: Some("oak_leaves"),
        drop_voxel: VoxelId::OakLeaves,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Block",
    },
    ItemDef {
        id: "oak_sapling",
        display_name: "Glow Flower",
        visual: ItemVisual::Block(TextureLayer::GlowFlower),
        placeable_wire: Some("oak_sapling"),
        drop_voxel: VoxelId::GlowFlower,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Nature",
    },
    ItemDef {
        id: "torch_block",
        display_name: "Torch",
        visual: ItemVisual::Block(TextureLayer::Torch),
        placeable_wire: Some("torch_block"),
        drop_voxel: VoxelId::TorchBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Light",
    },
    ItemDef {
        id: "lantern",
        display_name: "Lantern",
        visual: ItemVisual::Block(TextureLayer::Lantern),
        placeable_wire: Some("lantern"),
        drop_voxel: VoxelId::LanternBlock,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Light",
    },
    ItemDef {
        id: "beacon_of_recall",
        display_name: "Beacon of Recall",
        visual: ItemVisual::Block(TextureLayer::BeaconOfRecall),
        placeable_wire: Some("beacon_of_recall"),
        drop_voxel: VoxelId::BeaconOfRecall,
        max_stack: 16,
        pickaxe_tier: None,
        category: "Utility",
    },
    // Mined curriculum resources (collectible & craftable)
    ItemDef {
        id: "knowledge_ore",
        display_name: "Knowledge Ore",
        visual: ItemVisual::Block(TextureLayer::KnowledgeOre),
        placeable_wire: None,
        drop_voxel: VoxelId::KnowledgeOre,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "insight_crystal",
        display_name: "Insight Crystal",
        visual: ItemVisual::Block(TextureLayer::InsightCrystal),
        placeable_wire: None,
        drop_voxel: VoxelId::InsightCrystal,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "lore_bookshelf",
        display_name: "Lore Bookshelf",
        visual: ItemVisual::Block(TextureLayer::LoreBookshelf),
        placeable_wire: None,
        drop_voxel: VoxelId::LoreBookshelf,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "story_campfire",
        display_name: "Story Campfire",
        visual: ItemVisual::Block(TextureLayer::StoryCampfire),
        placeable_wire: None,
        drop_voxel: VoxelId::StoryCampfire,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "formula_plinth",
        display_name: "Formula Plinth",
        visual: ItemVisual::Block(TextureLayer::FormulaPlinth),
        placeable_wire: None,
        drop_voxel: VoxelId::FormulaPlinth,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "diagram_painting",
        display_name: "Diagram Painting",
        visual: ItemVisual::Block(TextureLayer::DiagramPainting),
        placeable_wire: None,
        drop_voxel: VoxelId::DiagramPainting,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    // Crafted materials & tools
    ItemDef {
        id: "sticks",
        display_name: "Sticks",
        visual: ItemVisual::Block(TextureLayer::Sign),
        placeable_wire: None,
        drop_voxel: VoxelId::OakPlanks,
        max_stack: DEFAULT_MAX_STACK,
        pickaxe_tier: None,
        category: "Material",
    },
    ItemDef {
        id: "wooden_pickaxe",
        display_name: "Wooden Pickaxe",
        visual: ItemVisual::Pickaxe(ToolTier::Wooden),
        placeable_wire: None,
        drop_voxel: VoxelId::OakPlanks,
        max_stack: 1,
        pickaxe_tier: Some(ToolTier::Wooden),
        category: "Tool",
    },
    ItemDef {
        id: "stone_pickaxe",
        display_name: "Stone Pickaxe",
        visual: ItemVisual::Pickaxe(ToolTier::Stone),
        placeable_wire: None,
        drop_voxel: VoxelId::Cobblestone,
        max_stack: 1,
        pickaxe_tier: Some(ToolTier::Stone),
        category: "Tool",
    },
    ItemDef {
        id: "iron_pickaxe",
        display_name: "Iron Pickaxe",
        visual: ItemVisual::Pickaxe(ToolTier::Iron),
        placeable_wire: None,
        drop_voxel: VoxelId::StoneBlock,
        max_stack: 1,
        pickaxe_tier: Some(ToolTier::Iron),
        category: "Tool",
    },
    ItemDef {
        id: "diamond_pickaxe",
        display_name: "Diamond Pickaxe",
        visual: ItemVisual::Pickaxe(ToolTier::Diamond),
        placeable_wire: None,
        drop_voxel: VoxelId::InsightCrystal,
        max_stack: 1,
        pickaxe_tier: Some(ToolTier::Diamond),
        category: "Tool",
    },
];

pub fn lookup_item(id: &str) -> Option<&'static ItemDef> {
    let canonical = canonicalize_item_id(id);
    ITEM_CATALOG.iter().find(|def| def.id == canonical)
}

pub fn canonicalize_item_id(id: &str) -> &str {
    match id {
        "torch" => "torch_block",
        "glow_flower" => "oak_sapling",
        "sandstone" => "sandstone_block",
        "dirt_block" => "dirt",
        "stone_block" => "stone",
        "deepslate_block" => "deepslate",
        "lantern_block" => "lantern",
        other => other,
    }
}

pub fn item_display_name(id: &str) -> &str {
    lookup_item(id).map(|d| d.display_name).unwrap_or(id)
}

pub fn item_max_stack(id: &str) -> u32 {
    lookup_item(id)
        .map(|d| d.max_stack)
        .unwrap_or(DEFAULT_MAX_STACK)
}

pub fn item_visual(id: &str) -> ItemVisual {
    lookup_item(id)
        .map(|d| d.visual)
        .unwrap_or(ItemVisual::Block(TextureLayer::Stone))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    pub item_id: String,
    pub count: u32,
}

/// Complete player inventory: `0..9` = hotbar, `9..36` = backpack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerInventory {
    pub slots: Vec<Option<ItemStack>>,
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self::empty()
    }
}

impl PlayerInventory {
    /// Creates a completely empty inventory (used every time a new game starts).
    pub fn empty() -> Self {
        Self {
            slots: vec![None; TOTAL_INVENTORY_SLOTS],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn total_item_count(&self) -> u32 {
        self.slots
            .iter()
            .filter_map(|s| s.as_ref().map(|st| st.count))
            .sum()
    }

    pub fn slot(&self, idx: usize) -> Option<&ItemStack> {
        self.slots.get(idx).and_then(|s| s.as_ref())
    }

    pub fn hotbar_slots(&self) -> &[Option<ItemStack>] {
        &self.slots[..HOTBAR_SLOTS.min(self.slots.len())]
    }

    pub fn hotbar_wire_ids(&self) -> Vec<Option<String>> {
        (0..HOTBAR_SLOTS)
            .map(|i| self.slot(i).map(|s| s.item_id.clone()))
            .collect()
    }

    pub fn count_of(&self, item_id: &str) -> u32 {
        let target = canonicalize_item_id(item_id);
        self.slots
            .iter()
            .filter_map(|s| s.as_ref())
            .filter(|s| canonicalize_item_id(&s.item_id) == target)
            .map(|s| s.count)
            .sum()
    }

    /// Adds `count` of `item_id` into matching existing stacks first (hotbar then backpack),
    /// then into the first empty slot (hotbar then backpack). Returns any leftover that could not fit.
    pub fn add_item(&mut self, item_id: &str, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let canonical = canonicalize_item_id(item_id).to_string();
        let max_stack = item_max_stack(&canonical).max(1);
        let mut remaining = count;

        // 1. Fill existing partial stacks
        for slot in &mut self.slots {
            if remaining == 0 {
                break;
            }
            if let Some(st) = slot.as_mut() {
                if st.item_id == canonical && st.count < max_stack {
                    let room = max_stack - st.count;
                    let add = remaining.min(room);
                    st.count += add;
                    remaining -= add;
                }
            }
        }

        // 2. Fill empty slots (hotbar 0..9 first, then backpack 9..36)
        for slot in &mut self.slots {
            if remaining == 0 {
                break;
            }
            if slot.is_none() {
                let add = remaining.min(max_stack);
                *slot = Some(ItemStack {
                    item_id: canonical.clone(),
                    count: add,
                });
                remaining -= add;
            }
        }

        remaining
    }

    /// Checks whether `count` of `item_id` can fit into the inventory without mutating it.
    pub fn can_fit(&self, item_id: &str, count: u32) -> bool {
        if count == 0 {
            return true;
        }
        let canonical = canonicalize_item_id(item_id);
        let max_stack = item_max_stack(canonical).max(1);
        let mut capacity = 0u32;
        for slot in &self.slots {
            match slot {
                None => capacity = capacity.saturating_add(max_stack),
                Some(st) if canonicalize_item_id(&st.item_id) == canonical => {
                    capacity = capacity.saturating_add(max_stack.saturating_sub(st.count));
                }
                _ => {}
            }
            if capacity >= count {
                return true;
            }
        }
        false
    }

    /// Removes `count` of `item_id` across slots if enough exists. Returns `true` on success.
    pub fn remove_item(&mut self, item_id: &str, count: u32) -> bool {
        if count == 0 {
            return true;
        }
        if self.count_of(item_id) < count {
            return false;
        }
        let target = canonicalize_item_id(item_id);
        let mut remaining = count;
        // Consume from backpack slots first so hotbar stacks stay handy, then hotbar
        let order = (HOTBAR_SLOTS..self.slots.len()).chain(0..HOTBAR_SLOTS.min(self.slots.len()));
        for idx in order {
            if remaining == 0 {
                break;
            }
            let empty_after = if let Some(st) = self.slots[idx].as_mut() {
                if canonicalize_item_id(&st.item_id) == target {
                    let take = remaining.min(st.count);
                    st.count -= take;
                    remaining -= take;
                    st.count == 0
                } else {
                    false
                }
            } else {
                false
            };
            if empty_after {
                self.slots[idx] = None;
            }
        }
        remaining == 0
    }

    /// Consumes up to `count` items from a specific slot, returning the removed `ItemStack` if enough existed.
    pub fn consume_from_slot(&mut self, idx: usize, count: u32) -> Option<ItemStack> {
        if count == 0 {
            return None;
        }
        let slot = self.slots.get_mut(idx)?;
        let st = slot.as_mut()?;
        if st.count < count {
            return None;
        }
        let item_id = st.item_id.clone();
        st.count -= count;
        if st.count == 0 {
            *slot = None;
        }
        Some(ItemStack { item_id, count })
    }

    /// Swaps two slots, or merges `from` into `to` when both hold the same stackable item.
    pub fn swap_or_merge_slots(&mut self, from: usize, to: usize) {
        if from == to || from >= self.slots.len() || to >= self.slots.len() {
            return;
        }
        let same_item = match (&self.slots[from], &self.slots[to]) {
            (Some(a), Some(b)) => a.item_id == b.item_id,
            _ => false,
        };
        if same_item {
            if let Some(a) = self.slots[from].clone() {
                let max_stack = item_max_stack(&a.item_id).max(1);
                if let Some(b) = self.slots[to].as_mut() {
                    if b.count < max_stack {
                        let room = max_stack - b.count;
                        let moved = a.count.min(room);
                        b.count += moved;
                        if moved >= a.count {
                            self.slots[from] = None;
                        } else if let Some(src) = self.slots[from].as_mut() {
                            src.count -= moved;
                        }
                        return;
                    }
                }
            }
        }
        self.slots.swap(from, to);
    }

    /// Quick-moves a stack between hotbar (`0..9`) and backpack (`9..36`).
    pub fn quick_transfer_slot(&mut self, idx: usize) -> bool {
        let Some(mut moving) = self.slots.get_mut(idx).and_then(Option::take) else {
            return false;
        };
        let max_stack = item_max_stack(&moving.item_id).max(1);
        let range = if idx < HOTBAR_SLOTS {
            HOTBAR_SLOTS..self.slots.len()
        } else {
            0..HOTBAR_SLOTS.min(self.slots.len())
        };

        // 1. Merge into matching stacks in destination range
        for dst in range.clone() {
            if moving.count == 0 {
                break;
            }
            if let Some(st) = self.slots[dst].as_mut() {
                if st.item_id == moving.item_id && st.count < max_stack {
                    let add = moving.count.min(max_stack - st.count);
                    st.count += add;
                    moving.count -= add;
                }
            }
        }
        // 2. Place into empty slot in destination range
        for dst in range {
            if moving.count == 0 {
                break;
            }
            if self.slots[dst].is_none() {
                self.slots[dst] = Some(moving.clone());
                moving.count = 0;
                break;
            }
        }
        if moving.count > 0 {
            self.slots[idx] = Some(moving);
            false
        } else {
            true
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecipeIngredient {
    pub item_id: &'static str,
    pub count: u32,
}

pub const INVENTORY_CRAFT_DIM: usize = 2;
pub const TABLE_CRAFT_DIM: usize = 3;
pub const CRAFTING_GRID_SLOTS: usize = INVENTORY_CRAFT_DIM * INVENTORY_CRAFT_DIM;
pub const TABLE_GRID_SLOTS: usize = TABLE_CRAFT_DIM * TABLE_CRAFT_DIM;

/// Crafting grid pattern matching official Minecraft 2x2 inventory and 3x3 Crafting Table grids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipePattern {
    /// Shaped sub-grid (up to 2x2 for inventory, up to 3x3 for Crafting Table) that can be
    /// placed at any valid offset inside the active grid. If `mirrorable` is true, horizontal
    /// reflection also matches.
    Shaped {
        width: usize,
        height: usize,
        cells: &'static [Option<&'static str>],
        mirrorable: bool,
    },
    /// Shapeless recipe: any arrangement of the exact required single-cell items in the grid.
    Shapeless,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftingRecipe {
    pub id: &'static str,
    pub output_item: &'static str,
    pub output_count: u32,
    pub ingredients: &'static [RecipeIngredient],
    pub pattern: RecipePattern,
    pub requires_table: bool,
    pub description: &'static str,
}

impl CraftingRecipe {
    /// Minimum grid side length needed (`2` for Inventory 2x2, `3` for Crafting Table 3x3).
    pub const fn min_grid_dim(&self) -> usize {
        if self.requires_table {
            TABLE_CRAFT_DIM
        } else {
            INVENTORY_CRAFT_DIM
        }
    }

    /// Returns a `dim * dim` preview layout for Recipe Book previews and click-to-fill.
    pub fn preview_grid_dim(&self, dim: usize) -> Vec<Option<&'static str>> {
        let mut out = vec![None; dim * dim];
        match self.pattern {
            RecipePattern::Shaped {
                width,
                height,
                cells,
                ..
            } => {
                for r in 0..height.min(dim) {
                    for c in 0..width.min(dim) {
                        if let Some(&cell) = cells.get(r * width + c) {
                            out[r * dim + c] = cell;
                        }
                    }
                }
            }
            RecipePattern::Shapeless => {
                let mut cursor = 0usize;
                for ing in self.ingredients {
                    for _ in 0..ing.count {
                        if cursor < dim * dim {
                            out[cursor] = Some(ing.item_id);
                            cursor += 1;
                        }
                    }
                }
            }
        }
        out
    }

    /// Returns the canonical 2x2 grid layout for 2x2 recipes.
    pub fn preview_grid(&self) -> [Option<&'static str>; CRAFTING_GRID_SLOTS] {
        let v = self.preview_grid_dim(INVENTORY_CRAFT_DIM);
        [v[0], v[1], v[2], v[3]]
    }

    pub fn is_shaped(&self) -> bool {
        matches!(self.pattern, RecipePattern::Shaped { .. })
    }
}

pub const CRAFTING_RECIPES: &[CraftingRecipe] = &[
    // --- 2x2 Inventory Recipes (also work inside the 3x3 Crafting Table) ---
    CraftingRecipe {
        id: "oak_planks",
        output_item: "oak_planks",
        output_count: 4,
        ingredients: &[RecipeIngredient {
            item_id: "oak_log",
            count: 1,
        }],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Place 1 Oak Log in any slot for 4 Oak Planks.",
    },
    CraftingRecipe {
        id: "crafting_table",
        output_item: "crafting_table",
        output_count: 1,
        ingredients: &[RecipeIngredient {
            item_id: "oak_planks",
            count: 4,
        }],
        pattern: RecipePattern::Shaped {
            width: 2,
            height: 2,
            cells: &[
                Some("oak_planks"),
                Some("oak_planks"),
                Some("oak_planks"),
                Some("oak_planks"),
            ],
            mirrorable: false,
        },
        requires_table: false,
        description: "Fill all 4 slots with Oak Planks. Place & Right-Click for 3×3 crafting!",
    },
    CraftingRecipe {
        id: "sticks",
        output_item: "sticks",
        output_count: 4,
        ingredients: &[RecipeIngredient {
            item_id: "oak_planks",
            count: 2,
        }],
        pattern: RecipePattern::Shaped {
            width: 1,
            height: 2,
            cells: &[Some("oak_planks"), Some("oak_planks")],
            mirrorable: false,
        },
        requires_table: false,
        description: "Stack 2 Oak Planks vertically (official Minecraft pattern).",
    },
    CraftingRecipe {
        id: "torch_from_flower",
        output_item: "torch_block",
        output_count: 4,
        ingredients: &[
            RecipeIngredient {
                item_id: "oak_sapling",
                count: 1,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 1,
            height: 2,
            cells: &[Some("oak_sapling"), Some("sticks")],
            mirrorable: false,
        },
        requires_table: false,
        description: "Place a Glow Flower directly above a Stick.",
    },
    CraftingRecipe {
        id: "torch_from_ore",
        output_item: "torch_block",
        output_count: 4,
        ingredients: &[
            RecipeIngredient {
                item_id: "knowledge_ore",
                count: 1,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 1,
            height: 2,
            cells: &[Some("knowledge_ore"), Some("sticks")],
            mirrorable: false,
        },
        requires_table: false,
        description: "Place Knowledge Ore directly above a Stick.",
    },
    CraftingRecipe {
        id: "cobblestone_from_stone",
        output_item: "cobblestone",
        output_count: 2,
        ingredients: &[RecipeIngredient {
            item_id: "stone",
            count: 2,
        }],
        pattern: RecipePattern::Shaped {
            width: 2,
            height: 1,
            cells: &[Some("stone"), Some("stone")],
            mirrorable: false,
        },
        requires_table: false,
        description: "Place 2 Stone side-by-side for Cobblestone.",
    },
    CraftingRecipe {
        id: "stone_from_deepslate",
        output_item: "stone",
        output_count: 2,
        ingredients: &[RecipeIngredient {
            item_id: "deepslate",
            count: 2,
        }],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Combine 2 Deepslate to refine Stone.",
    },
    CraftingRecipe {
        id: "mossy_stone",
        output_item: "mossy_stone",
        output_count: 2,
        ingredients: &[
            RecipeIngredient {
                item_id: "stone",
                count: 1,
            },
            RecipeIngredient {
                item_id: "grass_block",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Combine 1 Stone + 1 Grass Block.",
    },
    CraftingRecipe {
        id: "sandstone",
        output_item: "sandstone_block",
        output_count: 2,
        ingredients: &[
            RecipeIngredient {
                item_id: "dirt",
                count: 2,
            },
            RecipeIngredient {
                item_id: "stone",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Compact 2 Dirt + 1 Stone into Sandstone.",
    },
    CraftingRecipe {
        id: "crystal_glass",
        output_item: "crystal_glass",
        output_count: 2,
        ingredients: &[
            RecipeIngredient {
                item_id: "sandstone_block",
                count: 2,
            },
            RecipeIngredient {
                item_id: "torch_block",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Smelt 2 Sandstone + 1 Torch into Crystal Glass.",
    },
    CraftingRecipe {
        id: "cloud_block",
        output_item: "cloud_block",
        output_count: 2,
        ingredients: &[
            RecipeIngredient {
                item_id: "oak_leaves",
                count: 2,
            },
            RecipeIngredient {
                item_id: "oak_sapling",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shapeless,
        requires_table: false,
        description: "Weave 2 Oak Leaves + 1 Glow Flower into Cloud Blocks.",
    },
    // --- 3x3 Crafting Table Recipes (official Minecraft 3x3 patterns) ---
    CraftingRecipe {
        id: "wooden_pickaxe",
        output_item: "wooden_pickaxe",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "oak_planks",
                count: 3,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 2,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("oak_planks"),
                Some("oak_planks"),
                Some("oak_planks"),
                None,
                Some("sticks"),
                None,
                None,
                Some("sticks"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "3 Oak Planks across top row + 2 Sticks down the center (Crafting Table).",
    },
    CraftingRecipe {
        id: "stone_pickaxe",
        output_item: "stone_pickaxe",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "stone",
                count: 3,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 2,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("stone"),
                Some("stone"),
                Some("stone"),
                None,
                Some("sticks"),
                None,
                None,
                Some("sticks"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "3 Stone across top row + 2 Sticks down the center (1.45× mining speed).",
    },
    CraftingRecipe {
        id: "stone_pickaxe_cobble",
        output_item: "stone_pickaxe",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "cobblestone",
                count: 3,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 2,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("cobblestone"),
                Some("cobblestone"),
                Some("cobblestone"),
                None,
                Some("sticks"),
                None,
                None,
                Some("sticks"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "3 Cobblestone across top row + 2 Sticks down the center (1.45× speed).",
    },
    CraftingRecipe {
        id: "iron_pickaxe",
        output_item: "iron_pickaxe",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "knowledge_ore",
                count: 3,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 2,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("knowledge_ore"),
                Some("knowledge_ore"),
                Some("knowledge_ore"),
                None,
                Some("sticks"),
                None,
                None,
                Some("sticks"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description:
            "3 Knowledge Ore across top + 2 Sticks down center (breaks Insight Crystals!).",
    },
    CraftingRecipe {
        id: "diamond_pickaxe",
        output_item: "diamond_pickaxe",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "insight_crystal",
                count: 3,
            },
            RecipeIngredient {
                item_id: "sticks",
                count: 2,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("insight_crystal"),
                Some("insight_crystal"),
                Some("insight_crystal"),
                None,
                Some("sticks"),
                None,
                None,
                Some("sticks"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "3 Insight Crystals across top + 2 Sticks down center (fastest pickaxe!).",
    },
    CraftingRecipe {
        id: "lantern",
        output_item: "lantern",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "torch_block",
                count: 1,
            },
            RecipeIngredient {
                item_id: "stone",
                count: 4,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                None,
                Some("stone"),
                None,
                Some("stone"),
                Some("torch_block"),
                Some("stone"),
                None,
                Some("stone"),
                None,
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "Surround 1 Torch with 4 Stone in a cross (Crafting Table).",
    },
    CraftingRecipe {
        id: "beacon_of_recall",
        output_item: "beacon_of_recall",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "knowledge_ore",
                count: 3,
            },
            RecipeIngredient {
                item_id: "stone",
                count: 5,
            },
            RecipeIngredient {
                item_id: "torch_block",
                count: 1,
            },
        ],
        pattern: RecipePattern::Shaped {
            width: 3,
            height: 3,
            cells: &[
                Some("knowledge_ore"),
                Some("knowledge_ore"),
                Some("knowledge_ore"),
                Some("stone"),
                Some("torch_block"),
                Some("stone"),
                Some("stone"),
                Some("stone"),
                Some("stone"),
            ],
            mirrorable: false,
        },
        requires_table: true,
        description: "3 Knowledge Ore on top, Stone+Torch+Stone middle, 3 Stone base.",
    },
];

pub fn lookup_recipe(recipe_id: &str) -> Option<&'static CraftingRecipe> {
    CRAFTING_RECIPES.iter().find(|r| r.id == recipe_id)
}

/// Checks if a `dim x dim` grid matches a shaped pattern (at any valid translation offset, and mirrored if allowed).
fn matches_shaped_dim(
    grid: &[Option<&str>],
    dim: usize,
    width: usize,
    height: usize,
    cells: &[Option<&str>],
    mirrorable: bool,
) -> bool {
    if width == 0 || height == 0 || width > dim || height > dim || grid.len() < dim * dim {
        return false;
    }
    let check_variant = |mirrored: bool| -> bool {
        for off_r in 0..=(dim - height) {
            for off_c in 0..=(dim - width) {
                let mut ok = true;
                for r in 0..dim {
                    for c in 0..dim {
                        let expected = if r >= off_r
                            && r < off_r + height
                            && c >= off_c
                            && c < off_c + width
                        {
                            let pr = r - off_r;
                            let pc = if mirrored {
                                (width - 1) - (c - off_c)
                            } else {
                                c - off_c
                            };
                            cells.get(pr * width + pc).copied().flatten()
                        } else {
                            None
                        };
                        if grid[r * dim + c] != expected {
                            ok = false;
                            break;
                        }
                    }
                    if !ok {
                        break;
                    }
                }
                if ok {
                    return true;
                }
            }
        }
        false
    };
    check_variant(false) || (mirrorable && check_variant(true))
}

/// Checks if a grid slice matches a shapeless recipe (exact multiset of 1-item cells, no extra items).
fn matches_shapeless_slice(grid: &[Option<&str>], ingredients: &[RecipeIngredient]) -> bool {
    let mut present: Vec<&str> = grid.iter().filter_map(|&c| c).collect();
    let mut expected: Vec<&str> = Vec::new();
    for ing in ingredients {
        for _ in 0..ing.count {
            expected.push(canonicalize_item_id(ing.item_id));
        }
    }
    if present.len() != expected.len() {
        return false;
    }
    present.sort_unstable();
    expected.sort_unstable();
    present == expected
}

/// Evaluates a `dim x dim` crafting grid (2 for Inventory, 3 for Crafting Table) and returns
/// the matching recipe, if any. All 2x2 recipes also work inside a 3x3 Crafting Table.
pub fn match_crafting_grid_dim(
    grid: &[Option<ItemStack>],
    dim: usize,
) -> Option<&'static CraftingRecipe> {
    let cell_count = dim * dim;
    if grid.len() < cell_count {
        return None;
    }
    let ids: Vec<Option<&str>> = grid[..cell_count]
        .iter()
        .map(|slot| slot.as_ref().map(|s| canonicalize_item_id(&s.item_id)))
        .collect();
    if ids.iter().all(Option::is_none) {
        return None;
    }
    // Check shaped recipes first, then shapeless
    for recipe in CRAFTING_RECIPES {
        if recipe.requires_table && dim < TABLE_CRAFT_DIM {
            continue;
        }
        if let RecipePattern::Shaped {
            width,
            height,
            cells,
            mirrorable,
        } = recipe.pattern
        {
            if matches_shaped_dim(&ids, dim, width, height, cells, mirrorable) {
                return Some(recipe);
            }
        }
    }
    for recipe in CRAFTING_RECIPES {
        if recipe.requires_table && dim < TABLE_CRAFT_DIM {
            continue;
        }
        if matches!(recipe.pattern, RecipePattern::Shapeless)
            && matches_shapeless_slice(&ids, recipe.ingredients)
        {
            return Some(recipe);
        }
    }
    None
}

/// Evaluates a 2x2 crafting grid and returns the matching recipe, if any.
pub fn match_crafting_grid(
    grid: &[Option<ItemStack>; CRAFTING_GRID_SLOTS],
) -> Option<&'static CraftingRecipe> {
    match_crafting_grid_dim(grid, INVENTORY_CRAFT_DIM)
}

/// Consumes 1 item from each non-empty cell of the matched `dim x dim` crafting grid
/// and returns the crafted recipe (used when picking up the result onto the floating cursor).
pub fn consume_grid_once(
    grid: &mut [Option<ItemStack>],
    dim: usize,
) -> Option<&'static CraftingRecipe> {
    let cell_count = dim * dim;
    let recipe = match_crafting_grid_dim(grid, dim)?;
    for cell in grid[..cell_count].iter_mut() {
        if let Some(st) = cell.as_mut() {
            st.count = st.count.saturating_sub(1);
            if st.count == 0 {
                *cell = None;
            }
        }
    }
    Some(recipe)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftError {
    UnknownRecipe,
    MissingMaterials,
    InventoryFull,
    RequiresCraftingTable,
}

impl PlayerInventory {
    /// Returns `true` when every required ingredient is present in sufficient quantity.
    pub fn has_recipe_materials(&self, recipe: &CraftingRecipe) -> bool {
        recipe
            .ingredients
            .iter()
            .all(|ing| self.count_of(ing.item_id) >= ing.count)
    }

    /// Returns `true` when the player has all required ingredients AND room for the crafted output
    /// (accounting for any slots freed when ingredients are consumed).
    pub fn can_craft(&self, recipe: &CraftingRecipe) -> bool {
        if !self.has_recipe_materials(recipe) {
            return false;
        }
        let mut simulated = self.clone();
        for ing in recipe.ingredients {
            if !simulated.remove_item(ing.item_id, ing.count) {
                return false;
            }
        }
        simulated.can_fit(recipe.output_item, recipe.output_count)
    }

    /// Crafts `recipe_id` directly from inventory, consuming required materials atomically.
    pub fn craft_recipe(&mut self, recipe_id: &str) -> Result<&'static CraftingRecipe, CraftError> {
        let recipe = lookup_recipe(recipe_id).ok_or(CraftError::UnknownRecipe)?;
        if !self.has_recipe_materials(recipe) {
            return Err(CraftError::MissingMaterials);
        }
        let mut next = self.clone();
        for ing in recipe.ingredients {
            if !next.remove_item(ing.item_id, ing.count) {
                return Err(CraftError::MissingMaterials);
            }
        }
        if next.add_item(recipe.output_item, recipe.output_count) > 0 {
            return Err(CraftError::InventoryFull);
        }
        *self = next;
        Ok(recipe)
    }

    /// Crafts 1 batch from a `dim x dim` crafting grid: consumes 1 item from each non-empty cell
    /// and adds the output item(s) to this inventory atomically.
    pub fn craft_from_grid_dim(
        &mut self,
        grid: &mut [Option<ItemStack>],
        dim: usize,
    ) -> Result<&'static CraftingRecipe, CraftError> {
        let recipe = match_crafting_grid_dim(grid, dim).ok_or(CraftError::MissingMaterials)?;
        if !self.can_fit(recipe.output_item, recipe.output_count) {
            return Err(CraftError::InventoryFull);
        }
        let cell_count = dim * dim;
        for cell in grid[..cell_count].iter_mut() {
            if let Some(st) = cell.as_mut() {
                st.count = st.count.saturating_sub(1);
                if st.count == 0 {
                    *cell = None;
                }
            }
        }
        self.add_item(recipe.output_item, recipe.output_count);
        Ok(recipe)
    }

    /// Crafts 1 batch from the 2x2 crafting grid.
    pub fn craft_from_grid(
        &mut self,
        grid: &mut [Option<ItemStack>; CRAFTING_GRID_SLOTS],
    ) -> Result<&'static CraftingRecipe, CraftError> {
        self.craft_from_grid_dim(grid, INVENTORY_CRAFT_DIM)
    }

    /// Returns all items in a crafting grid slice back to this inventory.
    /// Returns any overflow `(item_id, leftover_count)` stacks that did not fit.
    pub fn return_slice_to_inventory(
        &mut self,
        grid: &mut [Option<ItemStack>],
    ) -> Vec<(String, u32)> {
        let mut overflow = Vec::new();
        for cell in grid.iter_mut() {
            if let Some(st) = cell.take() {
                let left = self.add_item(&st.item_id, st.count);
                if left > 0 {
                    overflow.push((st.item_id, left));
                }
            }
        }
        overflow
    }

    /// Returns all items sitting in the 2x2 crafting grid back to this inventory.
    pub fn return_grid_to_inventory(
        &mut self,
        grid: &mut [Option<ItemStack>; CRAFTING_GRID_SLOTS],
    ) -> Vec<(String, u32)> {
        self.return_slice_to_inventory(grid)
    }

    /// Official Minecraft Recipe Book click-to-fill for either 2x2 Inventory or 3x3 Crafting Table:
    /// returns any current grid items to inventory, then places 1 of each required ingredient into
    /// the grid in the recipe's pattern.
    pub fn autofill_grid_dim(
        &mut self,
        grid: &mut [Option<ItemStack>],
        dim: usize,
        recipe_id: &str,
    ) -> Result<&'static CraftingRecipe, CraftError> {
        let recipe = lookup_recipe(recipe_id).ok_or(CraftError::UnknownRecipe)?;
        if recipe.requires_table && dim < TABLE_CRAFT_DIM {
            return Err(CraftError::RequiresCraftingTable);
        }
        let cell_count = dim * dim;
        if grid.len() < cell_count {
            return Err(CraftError::MissingMaterials);
        }
        // Return existing grid items first so they count toward available materials
        let mut next_inv = self.clone();
        let mut next_grid = grid.to_vec();
        let overflow = next_inv.return_slice_to_inventory(&mut next_grid);
        if !overflow.is_empty() {
            return Err(CraftError::InventoryFull);
        }
        if !next_inv.has_recipe_materials(recipe) {
            return Err(CraftError::MissingMaterials);
        }
        let pattern_cells = recipe.preview_grid_dim(dim);
        for (idx, item_opt) in pattern_cells.into_iter().enumerate() {
            if let Some(item_id) = item_opt {
                if !next_inv.remove_item(item_id, 1) {
                    return Err(CraftError::MissingMaterials);
                }
                next_grid[idx] = Some(ItemStack {
                    item_id: canonicalize_item_id(item_id).to_string(),
                    count: 1,
                });
            }
        }
        *self = next_inv;
        grid.clone_from_slice(&next_grid);
        Ok(recipe)
    }

    /// Official Minecraft Recipe Book click-to-fill for the 2x2 Inventory grid.
    pub fn autofill_grid(
        &mut self,
        grid: &mut [Option<ItemStack>; CRAFTING_GRID_SLOTS],
        recipe_id: &str,
    ) -> Result<&'static CraftingRecipe, CraftError> {
        self.autofill_grid_dim(grid, INVENTORY_CRAFT_DIM, recipe_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_inventory_starts_completely_empty() {
        let inv = PlayerInventory::empty();
        assert!(inv.is_empty());
        assert_eq!(inv.total_item_count(), 0);
        assert_eq!(inv.slots.len(), TOTAL_INVENTORY_SLOTS);
        assert_eq!(inv.hotbar_slots().len(), HOTBAR_SLOTS);
        assert!(inv.hotbar_wire_ids().iter().all(Option::is_none));
    }

    #[test]
    fn test_add_stack_consume_and_transfer_items() {
        let mut inv = PlayerInventory::empty();
        assert_eq!(inv.add_item("oak_log", 3), 0);
        assert_eq!(inv.count_of("oak_log"), 3);
        assert_eq!(inv.slot(0).map(|s| s.count), Some(3));

        // Additional pickup merges into existing hotbar stack
        assert_eq!(inv.add_item("oak_log", 2), 0);
        assert_eq!(inv.count_of("oak_log"), 5);
        assert_eq!(inv.slot(0).map(|s| s.count), Some(5));

        // Quick-transfer moves hotbar slot 0 to backpack slot 9
        assert!(inv.quick_transfer_slot(0));
        assert!(inv.slot(0).is_none());
        assert_eq!(inv.slot(HOTBAR_SLOTS).map(|s| s.count), Some(5));

        // Consume 1 from backpack slot
        let taken = inv.consume_from_slot(HOTBAR_SLOTS, 1);
        assert_eq!(
            taken,
            Some(ItemStack {
                item_id: "oak_log".to_string(),
                count: 1
            })
        );
        assert_eq!(inv.count_of("oak_log"), 4);
    }

    #[test]
    fn test_crafting_checks_and_consumes_exact_materials() {
        let mut inv = PlayerInventory::empty();
        assert_eq!(
            inv.craft_recipe("oak_planks"),
            Err(CraftError::MissingMaterials)
        );

        assert_eq!(inv.add_item("oak_log", 1), 0);
        assert!(inv.craft_recipe("oak_planks").is_ok());
        assert_eq!(inv.count_of("oak_log"), 0);
        assert_eq!(inv.count_of("oak_planks"), 4);

        assert!(inv.craft_recipe("sticks").is_ok());
        assert_eq!(inv.count_of("oak_planks"), 2);
        assert_eq!(inv.count_of("sticks"), 4);

        assert_eq!(inv.add_item("stone", 3), 0);
        assert!(inv.craft_recipe("stone_pickaxe").is_ok());
        assert_eq!(inv.count_of("stone"), 0);
        assert_eq!(inv.count_of("sticks"), 2);
        assert_eq!(inv.count_of("stone_pickaxe"), 1);
    }

    #[test]
    fn test_2x2_grid_and_3x3_crafting_table_matching_and_crafting() {
        let mut inv = PlayerInventory::empty();
        let mut grid: [Option<ItemStack>; 4] = [None, None, None, None];

        // 1. Shapeless: Oak Log in bottom-right slot [3] -> Oak Planks x4
        grid[3] = Some(ItemStack {
            item_id: "oak_log".to_string(),
            count: 2,
        });
        assert_eq!(match_crafting_grid(&grid).map(|r| r.id), Some("oak_planks"));
        // Crafting once consumes 1 log (leaving 1) and puts 4 planks in inventory
        assert!(inv.craft_from_grid(&mut grid).is_ok());
        assert_eq!(grid[3].as_ref().map(|s| s.count), Some(1));
        assert_eq!(inv.count_of("oak_planks"), 4);

        // 2. Official Minecraft Crafting Table recipe: 2x2 Oak Planks -> Crafting Table
        grid = [
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
        ];
        assert_eq!(
            match_crafting_grid(&grid).map(|r| r.id),
            Some("crafting_table")
        );
        // Picking up result onto cursor consumes 1 from each filled slot
        assert_eq!(
            consume_grid_once(&mut grid, INVENTORY_CRAFT_DIM).map(|r| r.output_item),
            Some("crafting_table")
        );
        assert!(grid.iter().all(Option::is_none));

        // 3. Shaped vertical: Sticks in right column ([1] + [3]) matches!
        grid = [
            None,
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            None,
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
        ];
        assert_eq!(match_crafting_grid(&grid).map(|r| r.id), Some("sticks"));

        // Horizontal oak planks does NOT match Sticks (must be vertical like Minecraft!)
        grid = [
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            Some(ItemStack {
                item_id: "oak_planks".to_string(),
                count: 1,
            }),
            None,
            None,
        ];
        assert_eq!(match_crafting_grid(&grid), None);

        // 4. 3x3 Crafting Table: official T-shaped Wooden & Stone Pickaxe
        let mut table_grid: [Option<ItemStack>; TABLE_GRID_SLOTS] = Default::default();
        table_grid[0] = Some(ItemStack {
            item_id: "stone".to_string(),
            count: 1,
        });
        table_grid[1] = Some(ItemStack {
            item_id: "stone".to_string(),
            count: 1,
        });
        table_grid[2] = Some(ItemStack {
            item_id: "stone".to_string(),
            count: 1,
        });
        table_grid[4] = Some(ItemStack {
            item_id: "sticks".to_string(),
            count: 1,
        });
        table_grid[7] = Some(ItemStack {
            item_id: "sticks".to_string(),
            count: 1,
        });
        assert_eq!(
            match_crafting_grid_dim(&table_grid, TABLE_CRAFT_DIM).map(|r| r.id),
            Some("stone_pickaxe")
        );

        // 2x2 recipes (like Sticks) ALSO work at any offset inside the 3x3 Crafting Table!
        let mut table_sticks: [Option<ItemStack>; TABLE_GRID_SLOTS] = Default::default();
        table_sticks[5] = Some(ItemStack {
            item_id: "oak_planks".to_string(),
            count: 1,
        });
        table_sticks[8] = Some(ItemStack {
            item_id: "oak_planks".to_string(),
            count: 1,
        });
        assert_eq!(
            match_crafting_grid_dim(&table_sticks, TABLE_CRAFT_DIM).map(|r| r.id),
            Some("sticks")
        );

        // 5. Recipe Book autofill rejects 3x3 recipes on 2x2 grid, and succeeds on 3x3 grid!
        inv.add_item("oak_log", 1);
        assert_eq!(
            inv.autofill_grid(&mut grid, "wooden_pickaxe"),
            Err(CraftError::RequiresCraftingTable)
        );
        assert!(inv.autofill_grid(&mut grid, "oak_planks").is_ok());
        assert_eq!(match_crafting_grid(&grid).map(|r| r.id), Some("oak_planks"));
    }

    #[test]
    fn test_crafting_is_atomic_when_inventory_full() {
        let mut inv = PlayerInventory::empty();
        inv.slots[0] = Some(ItemStack {
            item_id: "oak_log".to_string(),
            count: 2,
        });
        for i in 1..TOTAL_INVENTORY_SLOTS {
            inv.slots[i] = Some(ItemStack {
                item_id: "wooden_pickaxe".to_string(),
                count: 1,
            });
        }
        assert_eq!(
            inv.craft_recipe("oak_planks"),
            Err(CraftError::InventoryFull)
        );
        assert_eq!(inv.count_of("oak_log"), 2);
    }
}
