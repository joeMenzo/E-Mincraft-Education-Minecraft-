//! Pure-Rust gameplay state machines: FR-402 reveal rule, §13 input teardown, & inventory/crafting.

pub mod input;
pub mod inventory;
pub mod reveal;

pub use input::{on_popup_close, on_popup_open, KeyAction, KeymapConfig};
pub use inventory::{
    canonicalize_item_id, consume_grid_once, item_display_name, item_max_stack, item_visual,
    lookup_item, lookup_recipe, match_crafting_grid, match_crafting_grid_dim, CraftError,
    CraftingRecipe, ItemDef, ItemStack, ItemVisual, PlayerInventory, RecipeIngredient,
    RecipePattern, BACKPACK_SLOTS, CRAFTING_GRID_SLOTS, CRAFTING_RECIPES, HOTBAR_SLOTS,
    INVENTORY_CRAFT_DIM, ITEM_CATALOG, TABLE_CRAFT_DIM, TABLE_GRID_SLOTS, TOTAL_INVENTORY_SLOTS,
};
pub use reveal::{evaluate_block_break_reveal, BreakRevealAction};
