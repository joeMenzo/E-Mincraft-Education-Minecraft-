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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftingRecipe {
    pub id: &'static str,
    pub output_item: &'static str,
    pub output_count: u32,
    pub ingredients: &'static [RecipeIngredient],
    pub description: &'static str,
}

pub const CRAFTING_RECIPES: &[CraftingRecipe] = &[
    CraftingRecipe {
        id: "oak_planks",
        output_item: "oak_planks",
        output_count: 4,
        ingredients: &[RecipeIngredient {
            item_id: "oak_log",
            count: 1,
        }],
        description: "Saw an Oak Log into 4 building planks.",
    },
    CraftingRecipe {
        id: "sticks",
        output_item: "sticks",
        output_count: 4,
        ingredients: &[RecipeIngredient {
            item_id: "oak_planks",
            count: 2,
        }],
        description: "Craft sturdy handles for torches and pickaxes.",
    },
    CraftingRecipe {
        id: "torch_from_flower",
        output_item: "torch_block",
        output_count: 4,
        ingredients: &[
            RecipeIngredient {
                item_id: "sticks",
                count: 1,
            },
            RecipeIngredient {
                item_id: "oak_sapling",
                count: 1,
            },
        ],
        description: "Light up caves and paths using a Glow Flower.",
    },
    CraftingRecipe {
        id: "torch_from_ore",
        output_item: "torch_block",
        output_count: 4,
        ingredients: &[
            RecipeIngredient {
                item_id: "sticks",
                count: 1,
            },
            RecipeIngredient {
                item_id: "knowledge_ore",
                count: 1,
            },
        ],
        description: "Ignite luminous scholar torches with Knowledge Ore.",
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
                count: 2,
            },
        ],
        description: "A warm framed lantern block for trails and bases.",
    },
    CraftingRecipe {
        id: "cobblestone_from_stone",
        output_item: "cobblestone",
        output_count: 2,
        ingredients: &[RecipeIngredient {
            item_id: "stone",
            count: 2,
        }],
        description: "Chisel Stone into textured Cobblestone masonry.",
    },
    CraftingRecipe {
        id: "stone_from_deepslate",
        output_item: "stone",
        output_count: 2,
        ingredients: &[RecipeIngredient {
            item_id: "deepslate",
            count: 2,
        }],
        description: "Refine Deepslate into workable Stone.",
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
        description: "Weathered overgrown stone for ruins and gardens.",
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
        description: "Compact earth and stone into warm Sandstone.",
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
        description: "Clear cyan-tinted glass blocks for windows and labs.",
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
        description: "Soft luminous sky blocks for floating bridges.",
    },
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
        description: "Classic starter mining pickaxe.",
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
        description: "Mines blocks 1.45x faster than wooden tier.",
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
        description: "2.0x speed and unlocks mining Insight Crystals!",
    },
    CraftingRecipe {
        id: "beacon_of_recall",
        output_item: "beacon_of_recall",
        output_count: 1,
        ingredients: &[
            RecipeIngredient {
                item_id: "knowledge_ore",
                count: 2,
            },
            RecipeIngredient {
                item_id: "stone",
                count: 2,
            },
            RecipeIngredient {
                item_id: "torch_block",
                count: 1,
            },
        ],
        description: "Place anywhere to create a personal recall checkpoint.",
    },
];

pub fn lookup_recipe(recipe_id: &str) -> Option<&'static CraftingRecipe> {
    CRAFTING_RECIPES.iter().find(|r| r.id == recipe_id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftError {
    UnknownRecipe,
    MissingMaterials,
    InventoryFull,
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

    /// Crafts `recipe_id`, strictly consuming the required ingredients and adding the output item(s).
    pub fn craft_recipe(&mut self, recipe_id: &str) -> Result<&'static CraftingRecipe, CraftError> {
        let recipe = lookup_recipe(recipe_id).ok_or(CraftError::UnknownRecipe)?;
        if !self.has_recipe_materials(recipe) {
            return Err(CraftError::MissingMaterials);
        }
        // Simulate first so crafting is 100% atomic if inventory has no space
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
        // Cannot craft Oak Planks with empty inventory
        assert_eq!(
            inv.craft_recipe("oak_planks"),
            Err(CraftError::MissingMaterials)
        );

        // Add 1 Oak Log -> craft 4 Oak Planks -> Oak Log consumed!
        assert_eq!(inv.add_item("oak_log", 1), 0);
        assert!(inv.craft_recipe("oak_planks").is_ok());
        assert_eq!(inv.count_of("oak_log"), 0);
        assert_eq!(inv.count_of("oak_planks"), 4);

        // Craft 4 Sticks using 2 Oak Planks -> leaves 2 Oak Planks + 4 Sticks
        assert!(inv.craft_recipe("sticks").is_ok());
        assert_eq!(inv.count_of("oak_planks"), 2);
        assert_eq!(inv.count_of("sticks"), 4);

        // Add 3 Stone -> craft Stone Pickaxe (needs 3 Stone + 2 Sticks)
        assert_eq!(inv.add_item("stone", 3), 0);
        assert!(inv.craft_recipe("stone_pickaxe").is_ok());
        assert_eq!(inv.count_of("stone"), 0);
        assert_eq!(inv.count_of("sticks"), 2);
        assert_eq!(inv.count_of("stone_pickaxe"), 1);
    }

    #[test]
    fn test_crafting_is_atomic_when_inventory_full() {
        let mut inv = PlayerInventory::empty();
        // Fill all 36 slots with non-stackable wooden pickaxes except 2 logs in slot 0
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
        // Crafting 1 oak_log -> 4 oak_planks leaves 1 oak_log in slot 0, so zero free slots for planks!
        assert_eq!(
            inv.craft_recipe("oak_planks"),
            Err(CraftError::InventoryFull)
        );
        // Ingredients must NOT have been lost
        assert_eq!(inv.count_of("oak_log"), 2);
    }
}
