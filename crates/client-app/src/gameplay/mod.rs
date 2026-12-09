//! Pure-Rust gameplay state machines: FR-402 reveal rule, §13 input teardown, & inventory/crafting.

pub mod input;
pub mod inventory;
pub mod reveal;

pub use input::{on_popup_close, on_popup_open, KeyAction, KeymapConfig};
pub use inventory::{
    canonicalize_item_id, item_display_name, item_max_stack, item_visual, lookup_item,
    lookup_recipe, match_crafting_grid, CraftError, CraftingRecipe, ItemDef, ItemStack, ItemVisual,
    PlayerInventory, RecipeIngredient, RecipePattern, BACKPACK_SLOTS, CRAFTING_GRID_SLOTS,
    CRAFTING_RECIPES, HOTBAR_SLOTS, ITEM_CATALOG, TOTAL_INVENTORY_SLOTS,
};
pub use reveal::{evaluate_block_break_reveal, BreakRevealAction};
