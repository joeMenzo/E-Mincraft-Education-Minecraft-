//! Official Minecraft-style Player Inventory (2x2) & Crafting Table (3x3) Modal.
//! - Real Minecraft floating cursor item: click any slot to lift its stack onto your cursor so it
//!   floats under your pointer; left-click a slot to place/merge/swap; right-click to pick up half
//!   (when empty) or place 1 item at a time (when holding); Shift+Click for quick transfer.
//! - Official 2x2 Inventory crafting square (`E`) + 3x3 Crafting Table square (Right-Click placed
//!   Crafting Table block) with pixel arrow -> Result Slot.
//! - Recipe Book side panel with mini 2x2 / 3x3 pattern previews and 1-click auto-fill.
//! - Automatically returns any floating cursor item and any items left in the crafting grid back
//!   to player inventory whenever the modal closes.

use crate::gameplay::{
    consume_grid_once, item_display_name, item_max_stack, item_visual, lookup_item,
    match_crafting_grid_dim, CraftError, ItemStack, ItemVisual, CRAFTING_RECIPES, HOTBAR_SLOTS,
    INVENTORY_CRAFT_DIM, TABLE_CRAFT_DIM, TABLE_GRID_SLOTS, TOTAL_INVENTORY_SLOTS,
};
use crate::state::WorldSessionStore;
use crate::ui::focus::{
    capture_active_element, focus_first_in_container, restore_focus, trap_tab_in_container,
};
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McPanel, McSilverPanel, PickaxeIcon,
};
use emc_engine::{play_global_sound, SoundCue, TextureLayer};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotRef {
    Inventory(usize),
    CraftGrid(usize),
}

fn render_item_visual(visual: ItemVisual, size_px: u32) -> AnyView {
    match visual {
        ItemVisual::Block(layer) => view! { <BlockIcon layer=layer size_px=size_px /> }.into_any(),
        ItemVisual::Pickaxe(tier) => {
            let tier_sig = Signal::derive(move || tier);
            view! { <PickaxeIcon tier=tier_sig size_px=size_px /> }.into_any()
        }
    }
}

/// Official Minecraft left-click interaction between floating `cursor` and a target `slot`.
fn minecraft_left_click_slot(cursor: &mut Option<ItemStack>, slot: &mut Option<ItemStack>) -> bool {
    match (cursor.as_mut(), slot.as_mut()) {
        // Cursor empty, slot has stack -> pick up entire stack onto cursor!
        (None, Some(_)) => {
            *cursor = slot.take();
            true
        }
        // Cursor has stack, slot empty -> place entire stack into slot!
        (Some(_), None) => {
            *slot = cursor.take();
            true
        }
        // Both occupied
        (Some(held), Some(dst)) => {
            if held.item_id == dst.item_id {
                let max_stack = item_max_stack(&dst.item_id).max(1);
                if dst.count < max_stack {
                    let moved = held.count.min(max_stack - dst.count);
                    dst.count += moved;
                    held.count -= moved;
                    if held.count == 0 {
                        *cursor = None;
                    }
                    return true;
                }
            }
            // Different items (or full stack): swap!
            std::mem::swap(cursor, slot);
            true
        }
        (None, None) => false,
    }
}

/// Official Minecraft right-click interaction between floating `cursor` and a target `slot`:
/// - Cursor empty: pick up half (rounded up) of the slot's stack onto the cursor.
/// - Cursor holding item: place 1 single item into an empty or matching slot (or swap if different).
fn minecraft_right_click_slot(
    cursor: &mut Option<ItemStack>,
    slot: &mut Option<ItemStack>,
) -> bool {
    match (cursor.as_mut(), slot.as_mut()) {
        // Cursor empty -> pick up half (ceil)
        (None, Some(src)) => {
            let take = src.count.div_ceil(2);
            if take == 0 {
                return false;
            }
            let id = src.item_id.clone();
            src.count -= take;
            if src.count == 0 {
                *slot = None;
            }
            *cursor = Some(ItemStack {
                item_id: id,
                count: take,
            });
            true
        }
        // Cursor holding item, slot empty -> place 1 item
        (Some(held), None) => {
            if held.count == 0 {
                *cursor = None;
                return false;
            }
            let id = held.item_id.clone();
            held.count -= 1;
            if held.count == 0 {
                *cursor = None;
            }
            *slot = Some(ItemStack {
                item_id: id,
                count: 1,
            });
            true
        }
        // Cursor holding item, slot occupied
        (Some(held), Some(dst)) => {
            if held.item_id == dst.item_id {
                let max_stack = item_max_stack(&dst.item_id).max(1);
                if dst.count < max_stack {
                    dst.count += 1;
                    held.count -= 1;
                    if held.count == 0 {
                        *cursor = None;
                    }
                    return true;
                }
                false
            } else {
                std::mem::swap(cursor, slot);
                true
            }
        }
        (None, None) => false,
    }
}

#[component]
pub fn InventoryModal(#[prop(into)] on_drop_item: Callback<(String, u32)>) -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let prev_focus = StoredValue::new_local(None::<web_sys::HtmlElement>);

    // 9-cell crafting grid buffer: Inventory uses 0..4 (2x2), Crafting Table uses 0..9 (3x3)
    let crafting_grid = RwSignal::new(vec![None::<ItemStack>; TABLE_GRID_SLOTS]);
    // Official Minecraft floating cursor stack & pointer screen position
    let cursor_item = RwSignal::new(Option::<ItemStack>::None);
    let cursor_pos = RwSignal::new((0.0_f64, 0.0_f64));
    let craftable_only = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);

    let active_dim = move || -> usize {
        if session.crafting_table_open.get_untracked() {
            TABLE_CRAFT_DIM
        } else {
            INVENTORY_CRAFT_DIM
        }
    };

    let return_held_and_grid = move || {
        let mut held = cursor_item.get_untracked();
        let mut grid_now = crafting_grid.get_untracked();
        let has_held = held.is_some();
        let has_grid = grid_now.iter().any(Option::is_some);
        if !has_held && !has_grid {
            return;
        }
        let mut overflow: Vec<(String, u32)> = Vec::new();
        session.inventory.update(|inv| {
            if let Some(st) = held.take() {
                let left = inv.add_item(&st.item_id, st.count);
                if left > 0 {
                    overflow.push((st.item_id, left));
                }
            }
            let grid_over = inv.return_slice_to_inventory(&mut grid_now);
            overflow.extend(grid_over);
        });
        cursor_item.set(None);
        crafting_grid.set(grid_now);
        session.sync_hotbar_from_inventory();
        for (id, count) in overflow {
            on_drop_item.run((id, count));
        }
    };

    let return_grid_only = move || {
        let mut grid_now = crafting_grid.get_untracked();
        if grid_now.iter().all(Option::is_none) {
            return;
        }
        let mut overflow = Vec::new();
        session.inventory.update(|inv| {
            overflow = inv.return_slice_to_inventory(&mut grid_now);
        });
        crafting_grid.set(grid_now);
        session.sync_hotbar_from_inventory();
        for (id, count) in overflow {
            on_drop_item.run((id, count));
        }
    };

    Effect::new(move |_| {
        let inv_open = session.inventory_open.get();
        let table_open = session.crafting_table_open.get();
        if inv_open || table_open {
            status_msg.set(None);
            if prev_focus.with_value(|v| v.is_none()) {
                prev_focus.set_value(capture_active_element());
            }
            if let Some(el) = modal_ref.get_untracked() {
                focus_first_in_container(el.as_ref());
            }
        } else {
            // Safely return both floating cursor item and crafting grid items when closing!
            return_held_and_grid();
            prev_focus.with_value(|el| restore_focus(el.as_ref()));
            prev_focus.set_value(None);
        }
    });

    let close = Callback::new(move |()| {
        return_held_and_grid();
        session.inventory_open.set(false);
        session.crafting_table_open.set(false);
    });

    let upgrade_pickaxe_if_needed = move |output_item: &str| {
        if let Some(new_tier) = lookup_item(output_item).and_then(|d| d.pickaxe_tier) {
            session.progress.update(|p_opt| {
                if let Some(p) = p_opt {
                    let rank = |t: emc_core::ToolTier| match t {
                        emc_core::ToolTier::Wooden => 1,
                        emc_core::ToolTier::Stone => 2,
                        emc_core::ToolTier::Iron => 3,
                        emc_core::ToolTier::Diamond => 4,
                    };
                    if rank(new_tier) > rank(p.tool_tier) {
                        p.tool_tier = new_tier;
                    }
                }
            });
        }
    };

    // Left-click on any inventory or crafting grid slot
    let handle_slot_left_click = move |target: SlotRef, shift: bool, x: f64, y: f64| {
        cursor_pos.set((x, y));
        status_msg.set(None);

        // Shift+Click quick transfer (works even if cursor is empty)
        if shift && cursor_item.get_untracked().is_none() {
            match target {
                SlotRef::Inventory(idx) => {
                    session.inventory.update(|inv| {
                        inv.quick_transfer_slot(idx);
                    });
                    session.sync_hotbar_from_inventory();
                    play_global_sound(&SoundCue::UiClick);
                }
                SlotRef::CraftGrid(grid_idx) => {
                    let mut g = crafting_grid.get_untracked();
                    if let Some(st) = g.get_mut(grid_idx).and_then(Option::take) {
                        let mut left = 0;
                        session.inventory.update(|inv| {
                            left = inv.add_item(&st.item_id, st.count);
                        });
                        if left > 0 {
                            g[grid_idx] = Some(ItemStack {
                                item_id: st.item_id,
                                count: left,
                            });
                        }
                        crafting_grid.set(g);
                        session.sync_hotbar_from_inventory();
                        play_global_sound(&SoundCue::UiClick);
                    }
                }
            }
            return;
        }

        let mut held = cursor_item.get_untracked();
        let changed = match target {
            SlotRef::Inventory(idx) => {
                let mut did = false;
                session.inventory.update(|inv| {
                    if let Some(slot) = inv.slots.get_mut(idx) {
                        did = minecraft_left_click_slot(&mut held, slot);
                    }
                });
                did
            }
            SlotRef::CraftGrid(grid_idx) => {
                let mut did = false;
                crafting_grid.update(|grid| {
                    if let Some(slot) = grid.get_mut(grid_idx) {
                        did = minecraft_left_click_slot(&mut held, slot);
                    }
                });
                did
            }
        };
        if changed {
            cursor_item.set(held);
            session.sync_hotbar_from_inventory();
            play_global_sound(&SoundCue::UiClick);
        }
    };

    // Right-click on any inventory or crafting grid slot:
    // - Cursor empty: pick up half of stack onto cursor
    // - Cursor holding item: drop 1 single item into the slot!
    let handle_slot_right_click = move |target: SlotRef, x: f64, y: f64| {
        cursor_pos.set((x, y));
        status_msg.set(None);
        let mut held = cursor_item.get_untracked();
        let changed = match target {
            SlotRef::Inventory(idx) => {
                let mut did = false;
                session.inventory.update(|inv| {
                    if let Some(slot) = inv.slots.get_mut(idx) {
                        did = minecraft_right_click_slot(&mut held, slot);
                    }
                });
                did
            }
            SlotRef::CraftGrid(grid_idx) => {
                let mut did = false;
                crafting_grid.update(|grid| {
                    if let Some(slot) = grid.get_mut(grid_idx) {
                        did = minecraft_right_click_slot(&mut held, slot);
                    }
                });
                did
            }
        };
        if changed {
            cursor_item.set(held);
            session.sync_hotbar_from_inventory();
            play_global_sound(&SoundCue::UiClick);
        }
    };

    // Clicking the Result Slot:
    // - Left-click: crafts 1x onto the floating cursor (or stacks onto cursor if same item)!
    // - Shift+Click: crafts max batches directly into player inventory!
    let handle_craft_output_click = move |shift: bool, x: f64, y: f64| {
        cursor_pos.set((x, y));
        let dim = active_dim();
        let mut grid_now = crafting_grid.get_untracked();
        let Some(matched) = match_crafting_grid_dim(&grid_now, dim) else {
            return;
        };

        if shift {
            let mut crafted_count = 0u32;
            let mut last_err: Option<CraftError> = None;
            session.inventory.update(|inv| {
                while match_crafting_grid_dim(&grid_now, dim)
                    .map(|r| r.id == matched.id)
                    .unwrap_or(false)
                {
                    match inv.craft_from_grid_dim(&mut grid_now, dim) {
                        Ok(_) => crafted_count += 1,
                        Err(e) => {
                            last_err = Some(e);
                            break;
                        }
                    }
                }
            });
            crafting_grid.set(grid_now);
            session.sync_hotbar_from_inventory();
            if crafted_count > 0 {
                upgrade_pickaxe_if_needed(matched.output_item);
                session.play_cue(&SoundCue::CraftSuccess);
                let total_out = crafted_count * matched.output_count;
                let msg = format!(
                    "Crafted {} ×{}!",
                    item_display_name(matched.output_item),
                    total_out
                );
                status_msg.set(Some(msg.clone()));
                session.xp_flash_text.set(Some(msg));
            } else if last_err == Some(CraftError::InventoryFull) {
                session.play_cue(&SoundCue::QuizWrong);
                status_msg.set(Some(
                    "Inventory is full — free up a slot first.".to_string(),
                ));
            }
            return;
        }

        // Standard Minecraft click: lift crafted item onto floating cursor (or stack onto same cursor item)
        let mut held = cursor_item.get_untracked();
        let max_stack = item_max_stack(matched.output_item).max(1);
        let can_pickup_to_cursor = match &held {
            None => true,
            Some(st) => {
                st.item_id == matched.output_item && st.count + matched.output_count <= max_stack
            }
        };
        if !can_pickup_to_cursor {
            session.play_cue(&SoundCue::QuizWrong);
            status_msg.set(Some(
                "Drop the item on your cursor before picking up a different crafted item."
                    .to_string(),
            ));
            return;
        }

        if let Some(recipe) = consume_grid_once(&mut grid_now, dim) {
            match &mut held {
                None => {
                    held = Some(ItemStack {
                        item_id: recipe.output_item.to_string(),
                        count: recipe.output_count,
                    });
                }
                Some(st) => {
                    st.count += recipe.output_count;
                }
            }
            crafting_grid.set(grid_now);
            cursor_item.set(held);
            upgrade_pickaxe_if_needed(recipe.output_item);
            session.play_cue(&SoundCue::CraftSuccess);
            let msg = format!(
                "Crafted {} ×{} — click a slot to place!",
                item_display_name(recipe.output_item),
                recipe.output_count
            );
            status_msg.set(Some(msg.clone()));
            session.xp_flash_text.set(Some(format!(
                "Crafted {} ×{}!",
                item_display_name(recipe.output_item),
                recipe.output_count
            )));
        }
    };

    // Recipe Book click-to-fill into active 2x2 or 3x3 crafting grid
    let handle_autofill = move |recipe_id: &'static str| {
        // Return any floating cursor item first so its materials count toward crafting!
        if let Some(st) = cursor_item.get_untracked() {
            let mut left = 0;
            session.inventory.update(|inv| {
                left = inv.add_item(&st.item_id, st.count);
            });
            if left == 0 {
                cursor_item.set(None);
            } else {
                cursor_item.set(Some(ItemStack {
                    item_id: st.item_id,
                    count: left,
                }));
            }
        }

        let dim = active_dim();
        let mut grid_now = crafting_grid.get_untracked();
        let mut res = Err(CraftError::MissingMaterials);
        session.inventory.update(|inv| {
            res = inv.autofill_grid_dim(&mut grid_now, dim, recipe_id);
        });
        match res {
            Ok(recipe) => {
                crafting_grid.set(grid_now);
                session.sync_hotbar_from_inventory();
                play_global_sound(&SoundCue::UiClick);
                status_msg.set(Some(format!(
                    "Loaded {} into the {}×{} grid — click the Result Slot to craft!",
                    item_display_name(recipe.output_item),
                    dim,
                    dim
                )));
            }
            Err(CraftError::RequiresCraftingTable) => {
                session.play_cue(&SoundCue::QuizWrong);
                status_msg.set(Some(
                    "Needs a 3×3 Crafting Table! Craft one with 4 Oak Planks, place it, and Right-Click it."
                        .to_string(),
                ));
            }
            Err(CraftError::MissingMaterials) => {
                session.play_cue(&SoundCue::QuizWrong);
                status_msg.set(Some(
                    "Not enough materials yet — mine more blocks first!".to_string(),
                ));
            }
            Err(CraftError::InventoryFull) => {
                session.play_cue(&SoundCue::QuizWrong);
                status_msg.set(Some(
                    "Clear a slot in your inventory to swap crafting grid items.".to_string(),
                ));
            }
            Err(CraftError::UnknownRecipe) => {}
        }
    };

    let drop_cursor_item_to_world = move |_: web_sys::MouseEvent| {
        if let Some(st) = cursor_item.get_untracked() {
            cursor_item.set(None);
            on_drop_item.run((st.item_id.clone(), st.count));
            play_global_sound(&SoundCue::UiClick);
            status_msg.set(Some(format!(
                "Dropped {} ×{} into the world.",
                item_display_name(&st.item_id),
                st.count
            )));
        }
    };

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if let Some(el) = modal_ref.get_untracked() {
            trap_tab_in_container(&ev, el.as_ref());
        }
        let code = ev.code();
        let km = session.settings.get_untracked().keymap;
        if ev.key() == "Escape" || code == km.inventory {
            ev.prevent_default();
            ev.stop_propagation();
            close.run(());
        }
    };

    view! {
        {move || {
            // Outer closure reads ONLY `(inventory_open, crafting_table_open)` so clicking slots,
            // moving the floating cursor, or crafting NEVER remounts the modal DOM!
            let inv_open = session.inventory_open.get();
            let table_open = session.crafting_table_open.get();
            if !inv_open && !table_open {
                return None;
            }
            let dim = if table_open { TABLE_CRAFT_DIM } else { INVENTORY_CRAFT_DIM };
            let grid_len = dim * dim;
            let modal_title = if table_open {
                "Crafting Table (3×3)"
            } else {
                "Inventory & Crafting (2×2)"
            };
            let header_icon = if table_open {
                TextureLayer::CraftingTableTop
            } else {
                TextureLayer::OakPlanks
            };

            Some(view! {
                <div
                    class=move || {
                        if cursor_item.get().is_some() {
                            "mc-modal-backdrop mc-holding-cursor"
                        } else {
                            "mc-modal-backdrop"
                        }
                    }
                    on:pointermove=move |ev: web_sys::PointerEvent| {
                        cursor_pos.set((ev.client_x() as f64, ev.client_y() as f64));
                    }
                    on:click=move |_| {
                        if cursor_item.get_untracked().is_some() {
                            // Clicking outside while holding an item returns it safely instead of losing it
                            if let Some(st) = cursor_item.get_untracked() {
                                let mut left = 0;
                                session.inventory.update(|inv| {
                                    left = inv.add_item(&st.item_id, st.count);
                                });
                                if left == 0 {
                                    cursor_item.set(None);
                                } else {
                                    cursor_item.set(Some(ItemStack {
                                        item_id: st.item_id,
                                        count: left,
                                    }));
                                }
                                session.sync_hotbar_from_inventory();
                                play_global_sound(&SoundCue::UiClick);
                            }
                        } else {
                            close.run(());
                        }
                    }
                >
                    <div
                        node_ref=modal_ref
                        role="dialog"
                        aria-modal="true"
                        aria-label=modal_title
                        tabindex="-1"
                        data-testid="inventory-modal"
                        data-craft-mode=if table_open { "crafting-table" } else { "inventory" }
                        on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        on:contextmenu=move |ev: web_sys::MouseEvent| ev.prevent_default()
                        on:keydown=on_keydown
                        style="width: min(1020px, 96vw); max-height: 92vh; display: flex; flex-direction: column;"
                    >
                        <McSilverPanel>
                            <McDirtHeader
                                title=modal_title.to_string()
                                icon=header_icon
                                on_close=close
                            />

                            <div class="mc-inv-layout">
                                // Left column: Official 2x2 or 3x3 Crafting Square + Arrow -> Output, then Inventory
                                <div class="mc-inv-col">
                                    // Official Minecraft Crafting Area
                                    <div class="mc-mc-craft-bench" data-testid="crafting-bench">
                                        <div class="mc-mc-craft-header">
                                            <span class="mc-px" style="font-size: 16px; color: #1E1E24;">
                                                {if table_open {
                                                    "Crafting Table (3×3)"
                                                } else {
                                                    "Crafting (2×2)"
                                                }}
                                            </span>
                                            <div style="display: flex; gap: 6px; align-items: center; flex-wrap: wrap;">
                                                {move || {
                                                    cursor_item.get().map(|st| {
                                                        view! {
                                                            <McChip tone="gold">
                                                                {format!(
                                                                    "Holding: {} ×{}",
                                                                    item_display_name(&st.item_id),
                                                                    st.count
                                                                )}
                                                            </McChip>
                                                            <McButton
                                                                variant=McButtonVariant::Stone
                                                                aria_label="Drop floating item into world"
                                                                on_click=Callback::new(drop_cursor_item_to_world)
                                                            >
                                                                "Drop to World"
                                                            </McButton>
                                                        }
                                                    })
                                                }}
                                                <McButton
                                                    variant=McButtonVariant::Stone
                                                    disabled=Signal::derive(move || {
                                                        crafting_grid.get().iter().all(Option::is_none)
                                                    })
                                                    on_click=Callback::new(move |_| {
                                                        return_grid_only();
                                                        play_global_sound(&SoundCue::UiClick);
                                                    })
                                                >
                                                    "Return Grid"
                                                </McButton>
                                            </div>
                                        </div>

                                        <div class="mc-mc-craft-row">
                                            // 2x2 or 3x3 Square Crafting Grid
                                            <div
                                                class=if table_open {
                                                    "mc-craft-grid-3x3"
                                                } else {
                                                    "mc-craft-grid-2x2"
                                                }
                                                role="grid"
                                                aria-label=if table_open {
                                                    "3 by 3 crafting table grid"
                                                } else {
                                                    "2 by 2 crafting grid"
                                                }
                                                data-testid=if table_open {
                                                    "crafting-grid-3x3"
                                                } else {
                                                    "crafting-grid-2x2"
                                                }
                                            >
                                                {(0..grid_len).map(|g_idx| {
                                                    let row = g_idx / dim + 1;
                                                    let col = g_idx % dim + 1;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || {
                                                                let holding = cursor_item.get().is_some();
                                                                if holding {
                                                                    "mc-inv-slot mc-craft-slot mc-inv-slot--drop-target"
                                                                } else {
                                                                    "mc-inv-slot mc-craft-slot"
                                                                }
                                                            }
                                                            data-testid=format!("craft-grid-{g_idx}")
                                                            title=move || {
                                                                crafting_grid
                                                                    .get()
                                                                    .get(g_idx)
                                                                    .cloned()
                                                                    .flatten()
                                                                    .map(|s| format!(
                                                                        "{} ×{} — Click to pick up, Right-click for half/1, Shift+Click to return",
                                                                        item_display_name(&s.item_id),
                                                                        s.count
                                                                    ))
                                                                    .unwrap_or_else(|| {
                                                                        format!("Crafting slot ({row},{col}) — Left-click to place stack, Right-click to place 1")
                                                                    })
                                                            }
                                                            on:click=move |ev: web_sys::MouseEvent| {
                                                                handle_slot_left_click(
                                                                    SlotRef::CraftGrid(g_idx),
                                                                    ev.shift_key(),
                                                                    ev.client_x() as f64,
                                                                    ev.client_y() as f64,
                                                                );
                                                            }
                                                            on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                ev.prevent_default();
                                                                handle_slot_right_click(
                                                                    SlotRef::CraftGrid(g_idx),
                                                                    ev.client_x() as f64,
                                                                    ev.client_y() as f64,
                                                                );
                                                            }
                                                        >
                                                            {move || {
                                                                crafting_grid
                                                                    .get()
                                                                    .get(g_idx)
                                                                    .cloned()
                                                                    .flatten()
                                                                    .map(|st| {
                                                                        let vis = item_visual(&st.item_id);
                                                                        let cnt = st.count;
                                                                        view! {
                                                                            {render_item_visual(vis, 34)}
                                                                            {(cnt > 1).then(|| view! {
                                                                                <span class="mc-slot-count">{cnt}</span>
                                                                            })}
                                                                        }
                                                                    })
                                                            }}
                                                        </button>
                                                    }
                                                }).collect_view()}
                                            </div>

                                            // Official Minecraft Crafting Arrow
                                            <div
                                                class=move || {
                                                    let ready = match_crafting_grid_dim(&crafting_grid.get(), dim).is_some();
                                                    if ready {
                                                        "mc-craft-arrow mc-craft-arrow--ready"
                                                    } else {
                                                        "mc-craft-arrow"
                                                    }
                                                }
                                                aria-hidden="true"
                                                data-testid="crafting-arrow"
                                            >
                                                <svg width="46" height="32" viewBox="0 0 46 32" fill="none">
                                                    <path
                                                        d="M2 11H27V4L44 16L27 28V21H2V11Z"
                                                        fill="currentColor"
                                                        stroke="#16161C"
                                                        stroke-width="2.5"
                                                        stroke-linejoin="miter"
                                                    />
                                                </svg>
                                            </div>

                                            // Official Result Slot (click lifts crafted item onto floating cursor!)
                                            <div class="mc-craft-output-wrap">
                                                <button
                                                    type="button"
                                                    class=move || {
                                                        let ready = match_crafting_grid_dim(&crafting_grid.get(), dim).is_some();
                                                        if ready {
                                                            "mc-inv-slot mc-craft-output mc-craft-output--ready"
                                                        } else {
                                                            "mc-inv-slot mc-craft-output"
                                                        }
                                                    }
                                                    data-testid="crafting-output-slot"
                                                    disabled=move || {
                                                        match_crafting_grid_dim(&crafting_grid.get(), dim).is_none()
                                                    }
                                                    title=move || {
                                                        match_crafting_grid_dim(&crafting_grid.get(), dim)
                                                            .map(|r| format!(
                                                                "Click to craft {} ×{} onto cursor (Shift+Click to craft all to inventory)",
                                                                item_display_name(r.output_item),
                                                                r.output_count
                                                            ))
                                                            .unwrap_or_else(|| "Place a valid recipe in the grid to preview output".to_string())
                                                    }
                                                    on:click=move |ev: web_sys::MouseEvent| {
                                                        handle_craft_output_click(
                                                            ev.shift_key(),
                                                            ev.client_x() as f64,
                                                            ev.client_y() as f64,
                                                        );
                                                    }
                                                >
                                                    {move || {
                                                        match_crafting_grid_dim(&crafting_grid.get(), dim).map(|r| {
                                                            let vis = item_visual(r.output_item);
                                                            let cnt = r.output_count;
                                                            view! {
                                                                {render_item_visual(vis, 38)}
                                                                {(cnt > 1).then(|| view! {
                                                                    <span class="mc-slot-count">{cnt}</span>
                                                                })}
                                                            }
                                                        })
                                                    }}
                                                </button>
                                                {move || {
                                                    match match_crafting_grid_dim(&crafting_grid.get(), dim) {
                                                        Some(r) => view! {
                                                            <span class="mc-craft-output-label">
                                                                {format!("{} ×{}", item_display_name(r.output_item), r.output_count)}
                                                            </span>
                                                        }.into_any(),
                                                        None => view! {
                                                            <span class="mc-craft-output-label mc-craft-output-label--muted">
                                                                "Result"
                                                            </span>
                                                        }.into_any(),
                                                    }
                                                }}
                                            </div>
                                        </div>

                                        <div class="mc-craft-hint">
                                            "Left-click a block to lift & float it · Left-click slot to drop stack · Right-click to drop 1 (or split half) · Shift+Click to quick-move."
                                        </div>
                                    </div>

                                    {move || {
                                        status_msg.get().map(|msg| {
                                            view! {
                                                <div
                                                    role="status"
                                                    style="padding: 8px 10px; background: #222632; color: #F5F5FA; border: 2px solid #000000; font-size: 13px;"
                                                >
                                                    {msg}
                                                </div>
                                            }
                                        })
                                    }}

                                    // Player Backpack (27 slots: 9..36)
                                    <div style="display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap;">
                                        <span class="mc-px" style="font-size: 15px; color: #1E1E24;">
                                            "Inventory (27)"
                                        </span>
                                        {move || {
                                            let inv = session.inventory.get();
                                            let held_n = cursor_item.get().map(|s| s.count).unwrap_or(0);
                                            let grid_n: u32 = crafting_grid
                                                .get()
                                                .iter()
                                                .filter_map(|c| c.as_ref().map(|s| s.count))
                                                .sum();
                                            let total = inv.total_item_count() + grid_n + held_n;
                                            let tone = if total == 0 { "" } else { "gold" };
                                            view! {
                                                <McChip tone=tone>
                                                    {if total == 0 {
                                                        "Empty — Mine blocks to collect!".to_string()
                                                    } else {
                                                        format!("{total} items")
                                                    }}
                                                </McChip>
                                            }
                                        }}
                                    </div>

                                    <div class="mc-inv-grid" role="grid" aria-label="Backpack slots" data-testid="inventory-backpack-grid">
                                        {(HOTBAR_SLOTS..TOTAL_INVENTORY_SLOTS).map(|idx| {
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || {
                                                        if cursor_item.get().is_some() {
                                                            "mc-inv-slot mc-inv-slot--drop-target"
                                                        } else {
                                                            "mc-inv-slot"
                                                        }
                                                    }
                                                    data-testid=format!("inv-slot-{idx}")
                                                    title=move || {
                                                        session.inventory.get().slot(idx)
                                                            .map(|s| format!(
                                                                "{} ×{} — Left-click to pick up, Right-click for half, Shift+Click to quick-move",
                                                                item_display_name(&s.item_id),
                                                                s.count
                                                            ))
                                                            .unwrap_or_else(|| "Empty backpack slot".to_string())
                                                    }
                                                    on:click=move |ev: web_sys::MouseEvent| {
                                                        handle_slot_left_click(
                                                            SlotRef::Inventory(idx),
                                                            ev.shift_key(),
                                                            ev.client_x() as f64,
                                                            ev.client_y() as f64,
                                                        );
                                                    }
                                                    on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                        ev.prevent_default();
                                                        handle_slot_right_click(
                                                            SlotRef::Inventory(idx),
                                                            ev.client_x() as f64,
                                                            ev.client_y() as f64,
                                                        );
                                                    }
                                                >
                                                    {move || {
                                                        session.inventory.get().slot(idx).cloned().map(|st| {
                                                            let vis = item_visual(&st.item_id);
                                                            let cnt = st.count;
                                                            view! {
                                                                {render_item_visual(vis, 30)}
                                                                {(cnt > 1).then(|| view! {
                                                                    <span class="mc-slot-count">{cnt}</span>
                                                                })}
                                                            }
                                                        })
                                                    }}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>

                                    // Hotbar (9 slots: 0..9)
                                    <span class="mc-px" style="font-size: 15px; color: #1E1E24; margin-top: 2px;">
                                        "Hotbar (Keys 1–9)"
                                    </span>
                                    <div class="mc-inv-grid" role="grid" aria-label="Hotbar slots" data-testid="inventory-hotbar-grid">
                                        {(0..HOTBAR_SLOTS).map(|idx| {
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || {
                                                        let active = session.active_hotbar_slot.get() == idx;
                                                        let holding = cursor_item.get().is_some();
                                                        match (active, holding) {
                                                            (true, true) => "mc-inv-slot mc-inv-slot--active mc-inv-slot--drop-target",
                                                            (true, false) => "mc-inv-slot mc-inv-slot--active",
                                                            (false, true) => "mc-inv-slot mc-inv-slot--drop-target",
                                                            (false, false) => "mc-inv-slot",
                                                        }
                                                    }
                                                    data-testid=format!("inv-hotbar-slot-{idx}")
                                                    title=move || {
                                                        session.inventory.get().slot(idx)
                                                            .map(|s| format!(
                                                                "Hotbar {} — {} ×{} (Left-click to pick up, Right-click for half)",
                                                                idx + 1,
                                                                item_display_name(&s.item_id),
                                                                s.count
                                                            ))
                                                            .unwrap_or_else(|| format!("Hotbar slot {} (Empty)", idx + 1))
                                                    }
                                                    on:click=move |ev: web_sys::MouseEvent| {
                                                        handle_slot_left_click(
                                                            SlotRef::Inventory(idx),
                                                            ev.shift_key(),
                                                            ev.client_x() as f64,
                                                            ev.client_y() as f64,
                                                        );
                                                    }
                                                    on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                        ev.prevent_default();
                                                        handle_slot_right_click(
                                                            SlotRef::Inventory(idx),
                                                            ev.client_x() as f64,
                                                            ev.client_y() as f64,
                                                        );
                                                    }
                                                >
                                                    <span class="mc-hotbar-slot__num">{idx + 1}</span>
                                                    {move || {
                                                        session.inventory.get().slot(idx).cloned().map(|st| {
                                                            let vis = item_visual(&st.item_id);
                                                            let cnt = st.count;
                                                            view! {
                                                                {render_item_visual(vis, 30)}
                                                                {(cnt > 1).then(|| view! {
                                                                    <span class="mc-slot-count">{cnt}</span>
                                                                })}
                                                            }
                                                        })
                                                    }}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>

                                // Right column: Official Minecraft Recipe Book (2x2 & 3x3 pattern guides + click-to-fill)
                                <div class="mc-craft-col" data-testid="crafting-panel">
                                    <div style="display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap;">
                                        <span class="mc-px" style="font-size: 16px; color: #1E1E24;">
                                            "Recipe Book"
                                        </span>
                                        <div style="display: flex; gap: 6px; align-items: center;">
                                            {move || {
                                                let mut combined = session.inventory.get();
                                                for st in crafting_grid.get().into_iter().flatten() {
                                                    combined.add_item(&st.item_id, st.count);
                                                }
                                                if let Some(st) = cursor_item.get() {
                                                    combined.add_item(&st.item_id, st.count);
                                                }
                                                let ready_count = CRAFTING_RECIPES
                                                    .iter()
                                                    .filter(|r| (!r.requires_table || table_open) && combined.has_recipe_materials(r))
                                                    .count();
                                                let ready_tone = if ready_count > 0 { "xp" } else { "" };
                                                view! {
                                                    <McChip tone=ready_tone>
                                                        {format!("{ready_count} ready")}
                                                    </McChip>
                                                }
                                            }}
                                            <McButton
                                                variant=McButtonVariant::Stone
                                                on_click=Callback::new(move |_| {
                                                    craftable_only.update(|v| *v = !*v);
                                                    play_global_sound(&SoundCue::UiClick);
                                                })
                                            >
                                                {move || if craftable_only.get() { "All Recipes" } else { "Craftable Only" }}
                                            </McButton>
                                        </div>
                                    </div>

                                    <div class="mc-craft-list" role="list" aria-label="Crafting recipes">
                                        {move || {
                                            let mut combined = session.inventory.get();
                                            for st in crafting_grid.get().into_iter().flatten() {
                                                combined.add_item(&st.item_id, st.count);
                                            }
                                            if let Some(st) = cursor_item.get() {
                                                combined.add_item(&st.item_id, st.count);
                                            }
                                            let only_ready = craftable_only.get();

                                            let matching: Vec<_> = CRAFTING_RECIPES
                                                .iter()
                                                .filter(|r| {
                                                    !only_ready
                                                        || ((!r.requires_table || table_open)
                                                            && combined.has_recipe_materials(r))
                                                })
                                                .collect();

                                            if matching.is_empty() {
                                                return view! {
                                                    <McPanel>
                                                        <p style="margin: 0; font-size: 14px; color: var(--text-dim);">
                                                            "No recipes craftable yet. Mine Oak Logs, Stone, or Knowledge Ore and pick up the dropped blocks!"
                                                        </p>
                                                    </McPanel>
                                                }.into_any();
                                            }

                                            matching.into_iter().map(|recipe| {
                                                let needs_table_now = recipe.requires_table && !table_open;
                                                let has_mats = combined.has_recipe_materials(recipe);
                                                let can_fill = !needs_table_now && has_mats;
                                                let recipe_id = recipe.id;
                                                let out_vis = item_visual(recipe.output_item);
                                                let out_name = item_display_name(recipe.output_item);
                                                let preview_dim = recipe.min_grid_dim();
                                                let preview = recipe.preview_grid_dim(preview_dim);
                                                let ing_chips = recipe.ingredients.iter().map(|ing| {
                                                    let owned = combined.count_of(ing.item_id);
                                                    let ok = owned >= ing.count;
                                                    let tone = if ok { "xp" } else { "" };
                                                    view! {
                                                        <McChip tone=tone>
                                                            {format!(
                                                                "{} {}/{}",
                                                                item_display_name(ing.item_id),
                                                                owned,
                                                                ing.count
                                                            )}
                                                        </McChip>
                                                    }
                                                }).collect_view();

                                                view! {
                                                    <div
                                                        class=if can_fill { "mc-panel mc-recipe-card mc-recipe-card--ready" } else { "mc-panel mc-recipe-card" }
                                                        role="listitem"
                                                        data-testid=format!("recipe-{recipe_id}")
                                                    >
                                                        <div style="display: flex; justify-content: space-between; align-items: center; gap: 10px;">
                                                            <div style="display: flex; align-items: center; gap: 10px; min-width: 0;">
                                                                // Mini 2x2 or 3x3 pattern preview -> output
                                                                <div class="mc-mini-recipe" aria-hidden="true">
                                                                    <div class=if preview_dim == 3 { "mc-mini-grid-3x3" } else { "mc-mini-grid-2x2" }>
                                                                        {preview.into_iter().map(|cell| {
                                                                            view! {
                                                                                <div class=if preview_dim == 3 { "mc-mini-slot mc-mini-slot--sm" } else { "mc-mini-slot" }>
                                                                                    {cell.map(|cid| render_item_visual(
                                                                                        item_visual(cid),
                                                                                        if preview_dim == 3 { 14 } else { 18 },
                                                                                    ))}
                                                                                </div>
                                                                            }
                                                                        }).collect_view()}
                                                                    </div>
                                                                    <span class="mc-mini-arrow">"➔"</span>
                                                                    <div class="mc-inv-slot" style="width: 34px; height: 34px; min-height: 34px; cursor: default;">
                                                                        {render_item_visual(out_vis, 22)}
                                                                        {(recipe.output_count > 1).then(|| view! {
                                                                            <span class="mc-slot-count">{recipe.output_count}</span>
                                                                        })}
                                                                    </div>
                                                                </div>

                                                                <div style="min-width: 0;">
                                                                    <div style="display: flex; align-items: center; gap: 6px; flex-wrap: wrap;">
                                                                        <span class="mc-px" style="font-size: 14px; color: #FFFFFF;">
                                                                            {format!("{out_name} ×{}", recipe.output_count)}
                                                                        </span>
                                                                        {recipe.requires_table.then(|| view! {
                                                                            <McChip tone=if table_open { "amethyst" } else { "gold" }>
                                                                                "3×3 Table"
                                                                            </McChip>
                                                                        })}
                                                                    </div>
                                                                    <div style="font-size: 12px; color: var(--text-dim);">
                                                                        {recipe.description}
                                                                    </div>
                                                                </div>
                                                            </div>
                                                            <McButton
                                                                variant=if can_fill { McButtonVariant::Xp } else { McButtonVariant::Stone }
                                                                disabled=Signal::derive(move || !can_fill)
                                                                aria_label=format!("Fill crafting grid for {out_name}")
                                                                on_click=Callback::new(move |_| handle_autofill(recipe_id))
                                                            >
                                                                {if needs_table_now {
                                                                    "Use Table"
                                                                } else if table_open {
                                                                    "Fill 3×3"
                                                                } else {
                                                                    "Fill 2×2"
                                                                }}
                                                            </McButton>
                                                        </div>
                                                        <div style="display: flex; gap: 6px; flex-wrap: wrap; margin-top: 8px;">
                                                            {ing_chips}
                                                        </div>
                                                    </div>
                                                }
                                            }).collect_view().into_any()
                                        }}
                                    </div>
                                </div>
                            </div>
                        </McSilverPanel>
                    </div>

                    // Official Minecraft Floating Cursor Stack (follows mouse pointer smoothly!)
                    {move || {
                        cursor_item.get().map(|st| {
                            let vis = item_visual(&st.item_id);
                            let cnt = st.count;
                            view! {
                                <div
                                    class="mc-floating-cursor"
                                    data-testid="floating-cursor-item"
                                    aria-hidden="true"
                                    style=move || {
                                        let (x, y) = cursor_pos.get();
                                        format!("left: {x:.1}px; top: {y:.1}px;")
                                    }
                                >
                                    {render_item_visual(vis, 38)}
                                    {(cnt > 1).then(|| view! {
                                        <span class="mc-slot-count mc-floating-cursor__count">{cnt}</span>
                                    })}
                                </div>
                            }
                        })
                    }}
                </div>
            })
        }}
    }
}
