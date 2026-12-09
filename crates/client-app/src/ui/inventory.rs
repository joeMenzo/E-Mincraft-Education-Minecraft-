//! Official Minecraft-style Player Inventory & 2x2 Crafting Modal (`E` key).
//! - Classic 2x2 crafting square + arrow -> Result Slot (shaped & shapeless recipes).
//! - Left-click to move/swap/merge stacks between inventory & 2x2 grid;
//!   Right-click with a selected stack to place 1 item into a slot;
//!   Shift+Click a crafting slot to return it, or Shift+Click the Result Slot to craft max.
//! - Recipe Book side panel with visual 2x2 pattern previews and 1-click "Fill 2×2" from inventory.
//! - Automatically returns any items left in the 2x2 grid to the player's inventory on close.

use crate::gameplay::{
    item_display_name, item_max_stack, item_visual, lookup_item, match_crafting_grid, CraftError,
    ItemStack, ItemVisual, CRAFTING_GRID_SLOTS, CRAFTING_RECIPES, HOTBAR_SLOTS,
    TOTAL_INVENTORY_SLOTS,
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

fn swap_or_merge_pair(from: &mut Option<ItemStack>, to: &mut Option<ItemStack>) {
    let same = match (&*from, &*to) {
        (Some(a), Some(b)) => a.item_id == b.item_id,
        _ => false,
    };
    if same {
        if let (Some(a), Some(b)) = (from.as_mut(), to.as_mut()) {
            let max_stack = item_max_stack(&a.item_id).max(1);
            if b.count < max_stack {
                let moved = a.count.min(max_stack - b.count);
                b.count += moved;
                a.count -= moved;
                if a.count == 0 {
                    *from = None;
                }
                return;
            }
        }
    }
    std::mem::swap(from, to);
}

fn place_one_from_pair(from: &mut Option<ItemStack>, to: &mut Option<ItemStack>) -> bool {
    let Some(src) = from.as_mut() else {
        return false;
    };
    if src.count == 0 {
        *from = None;
        return false;
    }
    match to.as_mut() {
        None => {
            let id = src.item_id.clone();
            src.count -= 1;
            if src.count == 0 {
                *from = None;
            }
            *to = Some(ItemStack {
                item_id: id,
                count: 1,
            });
            true
        }
        Some(dst) if dst.item_id == src.item_id => {
            let max_stack = item_max_stack(&dst.item_id).max(1);
            if dst.count < max_stack {
                dst.count += 1;
                src.count -= 1;
                if src.count == 0 {
                    *from = None;
                }
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

#[component]
pub fn InventoryModal(#[prop(into)] on_drop_item: Callback<(String, u32)>) -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let prev_focus = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let crafting_grid =
        RwSignal::new([None, None, None, None] as [Option<ItemStack>; CRAFTING_GRID_SLOTS]);
    let selected_slot = RwSignal::new(Option::<SlotRef>::None);
    let craftable_only = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);

    let return_grid_items = move || {
        let mut grid_now = crafting_grid.get_untracked();
        if grid_now.iter().all(Option::is_none) {
            return;
        }
        let mut overflow = Vec::new();
        session.inventory.update(|inv| {
            overflow = inv.return_grid_to_inventory(&mut grid_now);
        });
        crafting_grid.set(grid_now);
        session.sync_hotbar_from_inventory();
        for (id, count) in overflow {
            on_drop_item.run((id, count));
        }
    };

    Effect::new(move |_| {
        if session.inventory_open.get() {
            selected_slot.set(None);
            status_msg.set(None);
            if prev_focus.with_value(|v| v.is_none()) {
                prev_focus.set_value(capture_active_element());
            }
            if let Some(el) = modal_ref.get_untracked() {
                focus_first_in_container(el.as_ref());
            }
        } else {
            // Return any items left in the 2x2 crafting square back to inventory on close (official Minecraft behavior!)
            return_grid_items();
            selected_slot.set(None);
            prev_focus.with_value(|el| restore_focus(el.as_ref()));
            prev_focus.set_value(None);
        }
    });

    let close = Callback::new(move |()| {
        return_grid_items();
        selected_slot.set(None);
        session.inventory_open.set(false);
    });

    let get_stack_at = move |target: SlotRef| -> Option<ItemStack> {
        match target {
            SlotRef::Inventory(idx) => session.inventory.get_untracked().slot(idx).cloned(),
            SlotRef::CraftGrid(idx) => crafting_grid.get_untracked().get(idx).cloned().flatten(),
        }
    };

    let move_or_swap = move |from: SlotRef, to: SlotRef| {
        if from == to {
            return;
        }
        match (from, to) {
            (SlotRef::Inventory(a), SlotRef::Inventory(b)) => {
                session.inventory.update(|inv| {
                    inv.swap_or_merge_slots(a, b);
                });
            }
            (SlotRef::CraftGrid(a), SlotRef::CraftGrid(b)) => {
                crafting_grid.update(|grid| {
                    let mut sa = grid[a].take();
                    let mut sb = grid[b].take();
                    swap_or_merge_pair(&mut sa, &mut sb);
                    grid[a] = sa;
                    grid[b] = sb;
                });
            }
            (SlotRef::Inventory(inv_idx), SlotRef::CraftGrid(grid_idx)) => {
                let mut g = crafting_grid.get_untracked();
                session.inventory.update(|inv| {
                    if inv_idx < inv.slots.len() && grid_idx < g.len() {
                        swap_or_merge_pair(&mut inv.slots[inv_idx], &mut g[grid_idx]);
                    }
                });
                crafting_grid.set(g);
            }
            (SlotRef::CraftGrid(grid_idx), SlotRef::Inventory(inv_idx)) => {
                let mut g = crafting_grid.get_untracked();
                session.inventory.update(|inv| {
                    if inv_idx < inv.slots.len() && grid_idx < g.len() {
                        swap_or_merge_pair(&mut g[grid_idx], &mut inv.slots[inv_idx]);
                    }
                });
                crafting_grid.set(g);
            }
        }
        session.sync_hotbar_from_inventory();
    };

    let place_single = move |from: SlotRef, to: SlotRef| -> bool {
        if from == to {
            return false;
        }
        let mut placed = false;
        match (from, to) {
            (SlotRef::Inventory(a), SlotRef::Inventory(b)) => {
                session.inventory.update(|inv| {
                    if a < inv.slots.len() && b < inv.slots.len() {
                        let mut sa = inv.slots[a].take();
                        let mut sb = inv.slots[b].take();
                        placed = place_one_from_pair(&mut sa, &mut sb);
                        inv.slots[a] = sa;
                        inv.slots[b] = sb;
                    }
                });
            }
            (SlotRef::CraftGrid(a), SlotRef::CraftGrid(b)) => {
                crafting_grid.update(|grid| {
                    let mut sa = grid[a].take();
                    let mut sb = grid[b].take();
                    placed = place_one_from_pair(&mut sa, &mut sb);
                    grid[a] = sa;
                    grid[b] = sb;
                });
            }
            (SlotRef::Inventory(inv_idx), SlotRef::CraftGrid(grid_idx)) => {
                let mut g = crafting_grid.get_untracked();
                session.inventory.update(|inv| {
                    if inv_idx < inv.slots.len() && grid_idx < g.len() {
                        placed = place_one_from_pair(&mut inv.slots[inv_idx], &mut g[grid_idx]);
                    }
                });
                crafting_grid.set(g);
            }
            (SlotRef::CraftGrid(grid_idx), SlotRef::Inventory(inv_idx)) => {
                let mut g = crafting_grid.get_untracked();
                session.inventory.update(|inv| {
                    if inv_idx < inv.slots.len() && grid_idx < g.len() {
                        placed = place_one_from_pair(&mut g[grid_idx], &mut inv.slots[inv_idx]);
                    }
                });
                crafting_grid.set(g);
            }
        }
        if placed {
            session.sync_hotbar_from_inventory();
            if get_stack_at(from).is_none() {
                selected_slot.set(None);
            }
        }
        placed
    };

    let on_slot_left_click = move |target: SlotRef, shift_key: bool| {
        let _ = play_global_sound(&SoundCue::UiClick);
        if shift_key {
            selected_slot.set(None);
            match target {
                SlotRef::Inventory(idx) => {
                    session.inventory.update(|inv| {
                        inv.quick_transfer_slot(idx);
                    });
                    session.sync_hotbar_from_inventory();
                }
                SlotRef::CraftGrid(idx) => {
                    let mut g = crafting_grid.get_untracked();
                    if let Some(st) = g[idx].take() {
                        let mut left = st.count;
                        session.inventory.update(|inv| {
                            left = inv.add_item(&st.item_id, st.count);
                        });
                        if left > 0 {
                            g[idx] = Some(ItemStack {
                                item_id: st.item_id,
                                count: left,
                            });
                        }
                        crafting_grid.set(g);
                        session.sync_hotbar_from_inventory();
                    }
                }
            }
            return;
        }
        if let Some(prev) = selected_slot.get_untracked() {
            if prev == target {
                selected_slot.set(None);
            } else {
                move_or_swap(prev, target);
                selected_slot.set(None);
            }
        } else if get_stack_at(target).is_some() {
            selected_slot.set(Some(target));
        }
    };

    let on_slot_right_click = move |target: SlotRef| {
        if let Some(prev) = selected_slot.get_untracked() {
            if place_single(prev, target) {
                let _ = play_global_sound(&SoundCue::UiClick);
            }
        } else if let SlotRef::CraftGrid(idx) = target {
            // Right-clicking an occupied crafting slot with empty cursor returns 1 back to inventory
            let mut g = crafting_grid.get_untracked();
            if let Some(st) = g[idx].as_mut() {
                let id = st.item_id.clone();
                let mut left = 1;
                session.inventory.update(|inv| {
                    left = inv.add_item(&id, 1);
                });
                if left == 0 {
                    st.count -= 1;
                    if st.count == 0 {
                        g[idx] = None;
                    }
                    crafting_grid.set(g);
                    session.sync_hotbar_from_inventory();
                    let _ = play_global_sound(&SoundCue::UiClick);
                }
            }
        }
    };

    let craft_from_output = move |craft_all: bool| {
        let mut g = crafting_grid.get_untracked();
        let mut total_crafted_count = 0u32;
        let mut last_recipe = None;
        let mut last_err = None;
        let max_iters = if craft_all { 64 } else { 1 };

        session.inventory.update(|inv| {
            for _ in 0..max_iters {
                match inv.craft_from_grid(&mut g) {
                    Ok(rec) => {
                        total_crafted_count += rec.output_count;
                        last_recipe = Some(rec);
                    }
                    Err(e) => {
                        if total_crafted_count == 0 {
                            last_err = Some(e);
                        }
                        break;
                    }
                }
            }
        });
        crafting_grid.set(g);

        if let Some(crafted) = last_recipe {
            if let Some(tier) = lookup_item(crafted.output_item).and_then(|d| d.pickaxe_tier) {
                session.progress.update(|opt| {
                    if let Some(p) = opt {
                        if tier > p.tool_tier {
                            p.tool_tier = tier;
                        }
                    }
                });
            }
            session.sync_hotbar_from_inventory();
            session.play_cue(&SoundCue::CraftSuccess);
            let msg = format!(
                "Crafted {}× {}!",
                total_crafted_count,
                item_display_name(crafted.output_item)
            );
            session.push_caption(msg.clone());
            status_msg.set(Some(msg));
            selected_slot.set(None);
        } else if let Some(CraftError::InventoryFull) = last_err {
            session.play_cue(&SoundCue::QuizWrong);
            status_msg.set(Some("Inventory is full — free a slot first.".to_string()));
        }
    };

    view! {
        // Outer closure reads ONLY `session.inventory_open.get()` so slot selection,
        // 2x2 grid placement, and crafting updates NEVER remount the dialog or trigger Effect loops.
        {move || {
            if !session.inventory_open.get() {
                return None;
            }

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-inventory-title"
                    data-testid="inventory-modal"
                    node_ref=modal_ref
                    on:mousedown=move |ev: web_sys::MouseEvent| {
                        if let Some(el) = modal_ref.get_untracked() {
                            if ev.target().map(|t| t == *el.as_ref()).unwrap_or(false) {
                                close.run(());
                            }
                        }
                    }
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        } else if let Some(el) = modal_ref.get_untracked() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <McSilverPanel style="width:min(1020px,95vw);max-height:90vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "Inventory & Crafting (E)".to_string())
                            title_id="emc-inventory-title"
                            icon=TextureLayer::OakPlanks
                            bob_icon=false
                            on_close=close
                        />

                        {move || {
                            let inv = session.inventory.get();
                            let grid = crafting_grid.get();
                            let sel = selected_slot.get();
                            let only_ready = craftable_only.get();
                            let active_hotbar = session.active_hotbar_slot.get();
                            let matched_recipe = match_crafting_grid(&grid);
                            let grid_has_items = grid.iter().any(Option::is_some);

                            // Combined view (inventory + items sitting in 2x2 grid) for Recipe Book readiness
                            let mut combined_inv = inv.clone();
                            let mut g_tmp = grid.clone();
                            let _ = combined_inv.return_grid_to_inventory(&mut g_tmp);

                            let ready_count = CRAFTING_RECIPES
                                .iter()
                                .filter(|r| combined_inv.has_recipe_materials(r))
                                .count();
                            let ready_tone = if ready_count > 0 { "xp" } else { "gold" };
                            let total_items = inv.total_item_count()
                                + grid.iter().filter_map(|s| s.as_ref().map(|x| x.count)).sum::<u32>();

                            let sel_stack = sel.and_then(|sref| match sref {
                                SlotRef::Inventory(i) => inv.slot(i).cloned(),
                                SlotRef::CraftGrid(i) => grid.get(i).cloned().flatten(),
                            });

                            view! {
                                <div class="mc-inv-layout">
                                    // Left Column: Official Minecraft 2x2 Crafting Bench + Backpack + Hotbar
                                    <section class="mc-inv-col" aria-label="2x2 Crafting and player inventory">
                                        // Top Workbench Strip: 2x2 Square -> Arrow -> Output Slot
                                        <div class="mc-mc-craft-bench" data-testid="crafting-bench-2x2">
                                            <div class="mc-mc-craft-header">
                                                <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                                    "CRAFTING"
                                                </h3>
                                                <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                                                    <McChip tone="gold">
                                                        {format!("{total_items} items")}
                                                    </McChip>
                                                    {grid_has_items.then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="mc-btn"
                                                            style="padding:4px 9px;font-size:12px;"
                                                            data-testid="crafting-clear-grid"
                                                            on:click=move |_| {
                                                                let _ = play_global_sound(&SoundCue::UiClick);
                                                                return_grid_items();
                                                                selected_slot.set(None);
                                                            }
                                                        >
                                                            "Return Items"
                                                        </button>
                                                    })}
                                                </div>
                                            </div>

                                            <div class="mc-mc-craft-row">
                                                // Official 2x2 Crafting Square
                                                <div class="mc-craft-grid-2x2" data-testid="crafting-grid-2x2" role="group" aria-label="2 by 2 crafting grid">
                                                    {(0..CRAFTING_GRID_SLOTS).map(|g_idx| {
                                                        let stack = grid[g_idx].clone();
                                                        let slot_ref = SlotRef::CraftGrid(g_idx);
                                                        let is_sel = sel == Some(slot_ref);
                                                        let slot_label = match g_idx {
                                                            0 => "Top-Left",
                                                            1 => "Top-Right",
                                                            2 => "Bottom-Left",
                                                            _ => "Bottom-Right",
                                                        };
                                                        let title = stack
                                                            .as_ref()
                                                            .map(|s| format!("Crafting {slot_label}: {} (x{}) — Click to pick up, Right-click to place 1", item_display_name(&s.item_id), s.count))
                                                            .unwrap_or_else(|| format!("Crafting {slot_label}: Empty — Click with selected item, or Right-click to place 1"));
                                                        let cls = if is_sel {
                                                            "mc-inv-slot mc-craft-slot mc-inv-slot--selected"
                                                        } else {
                                                            "mc-inv-slot mc-craft-slot"
                                                        };
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class=cls
                                                                title=title.clone()
                                                                aria-label=title
                                                                data-testid=format!("craft-grid-{g_idx}")
                                                                on:click=move |ev: web_sys::MouseEvent| {
                                                                    on_slot_left_click(slot_ref, ev.shift_key());
                                                                }
                                                                on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                    ev.prevent_default();
                                                                    on_slot_right_click(slot_ref);
                                                                }
                                                            >
                                                                {stack.map(|st| {
                                                                    let vis = item_visual(&st.item_id);
                                                                    let cnt = st.count;
                                                                    view! {
                                                                        <>
                                                                            {render_item_visual(vis, 34)}
                                                                            {(cnt > 1).then(|| view! {
                                                                                <span class="mc-slot-count">{cnt}</span>
                                                                            })}
                                                                        </>
                                                                    }
                                                                })}
                                                            </button>
                                                        }
                                                    }).collect::<Vec<_>>()}
                                                </div>

                                                // Official Minecraft Chunky Pixel Arrow ->
                                                <div
                                                    class=if matched_recipe.is_some() {
                                                        "mc-craft-arrow mc-craft-arrow--ready"
                                                    } else {
                                                        "mc-craft-arrow"
                                                    }
                                                    data-testid="crafting-arrow"
                                                    aria-hidden="true"
                                                >
                                                    <svg viewBox="0 0 36 24" width="44" height="30" shape-rendering="crispEdges">
                                                        <polygon
                                                            points="0,8 20,8 20,2 34,12 20,22 20,16 0,16"
                                                            fill="currentColor"
                                                            stroke="#000000"
                                                            stroke-width="2"
                                                        />
                                                    </svg>
                                                </div>

                                                // Result Output Slot
                                                <div class="mc-craft-output-wrap">
                                                    {match matched_recipe {
                                                        Some(rec) => {
                                                            let out_name = item_display_name(rec.output_item);
                                                            let out_vis = item_visual(rec.output_item);
                                                            let out_cnt = rec.output_count;
                                                            let out_title = format!("Click to craft {out_name} ×{out_cnt} (Shift+Click to craft all)");
                                                            view! {
                                                                <button
                                                                    type="button"
                                                                    class="mc-inv-slot mc-craft-output mc-craft-output--ready"
                                                                    title=out_title.clone()
                                                                    aria-label=out_title
                                                                    data-testid="crafting-output-slot"
                                                                    on:click=move |ev: web_sys::MouseEvent| {
                                                                        craft_from_output(ev.shift_key());
                                                                    }
                                                                >
                                                                    {render_item_visual(out_vis, 38)}
                                                                    {(out_cnt > 1).then(|| view! {
                                                                        <span class="mc-slot-count">{out_cnt}</span>
                                                                    })}
                                                                </button>
                                                                <div class="mc-craft-output-label" data-testid="crafting-output-label">
                                                                    {format!("{out_name} ×{out_cnt}")}
                                                                </div>
                                                            }.into_any()
                                                        }
                                                        None => view! {
                                                            <button
                                                                type="button"
                                                                class="mc-inv-slot mc-craft-output"
                                                                disabled=true
                                                                title="Place materials in the 2×2 square to preview & craft"
                                                                aria-label="Crafting output slot (empty)"
                                                                data-testid="crafting-output-slot"
                                                            />
                                                            <div class="mc-craft-output-label mc-craft-output-label--muted">
                                                                "Result"
                                                            </div>
                                                        }.into_any(),
                                                    }}
                                                </div>
                                            </div>

                                            <div class="mc-craft-hint">
                                                "Click an item below, then Left-click a 2×2 slot to move stack or Right-click to place 1. Click the output slot to craft!"
                                            </div>
                                        </div>

                                        // Selected Item / Holding Bar (or Empty Notice)
                                        {match (sel, sel_stack) {
                                            (Some(sref), Some(st)) => {
                                                let name = item_display_name(&st.item_id).to_string();
                                                let cat = lookup_item(&st.item_id)
                                                    .map(|d| d.category)
                                                    .unwrap_or("Item");
                                                let vis = item_visual(&st.item_id);
                                                let inv_idx_opt = match sref {
                                                    SlotRef::Inventory(i) => Some(i),
                                                    SlotRef::CraftGrid(_) => None,
                                                };
                                                view! {
                                                    <McPanel dark=true style="padding:8px 10px;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
                                                        <div style="display:flex;align-items:center;gap:8px;">
                                                            {render_item_visual(vis, 26)}
                                                            <div>
                                                                <div style="font-weight:700;color:var(--xp-green);font-size:14px;">
                                                                    {format!("Holding: {name} ×{} ({cat})", st.count)}
                                                                </div>
                                                                <div style="font-size:12px;color:var(--text-muted-on-dark);">
                                                                    "Left-click any slot to place stack · Right-click to place 1"
                                                                </div>
                                                            </div>
                                                        </div>
                                                        <div style="display:flex;gap:6px;flex-wrap:wrap;">
                                                            {inv_idx_opt.map(|i_idx| {
                                                                let transfer_label = if i_idx < HOTBAR_SLOTS {
                                                                    "To Backpack"
                                                                } else {
                                                                    "To Hotbar"
                                                                };
                                                                view! {
                                                                    <McButton
                                                                        variant=McButtonVariant::Stone
                                                                        on_click=Callback::new(move |_| {
                                                                            session.inventory.update(|inv| {
                                                                                inv.quick_transfer_slot(i_idx);
                                                                            });
                                                                            session.sync_hotbar_from_inventory();
                                                                            selected_slot.set(None);
                                                                        })
                                                                    >
                                                                        {transfer_label}
                                                                    </McButton>
                                                                    <McButton
                                                                        variant=McButtonVariant::Gold
                                                                        on_click=Callback::new(move |_| {
                                                                            let mut dropped_id = None;
                                                                            session.inventory.update(|inv| {
                                                                                if let Some(removed) = inv.consume_from_slot(i_idx, 1) {
                                                                                    dropped_id = Some(removed.item_id);
                                                                                }
                                                                            });
                                                                            if let Some(id) = dropped_id {
                                                                                session.sync_hotbar_from_inventory();
                                                                                on_drop_item.run((id.clone(), 1));
                                                                                status_msg.set(Some(format!(
                                                                                    "Dropped 1× {} into the world.",
                                                                                    item_display_name(&id)
                                                                                )));
                                                                                if session.inventory.get_untracked().slot(i_idx).is_none() {
                                                                                    selected_slot.set(None);
                                                                                }
                                                                            }
                                                                        })
                                                                    >
                                                                        "Drop 1"
                                                                    </McButton>
                                                                }
                                                            })}
                                                        </div>
                                                    </McPanel>
                                                }.into_any()
                                            }
                                            _ => {
                                                if total_items == 0 {
                                                    view! {
                                                        <div
                                                            class="mc-panel--dark"
                                                            data-testid="inventory-empty-notice"
                                                            style="padding:10px 12px;font-size:14px;color:var(--text-on-dark);"
                                                        >
                                                            "Your inventory is empty. Mine blocks in the world and walk near dropped items to pick them up!"
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    view! { <div style="display:none;" /> }.into_any()
                                                }
                                            }
                                        }}

                                        {move || status_msg.get().map(|msg| view! {
                                            <div
                                                class="mc-panel--dark"
                                                role="status"
                                                data-testid="inventory-status-msg"
                                                style="padding:8px 10px;color:var(--xp-green);font-size:14px;font-weight:700;"
                                            >
                                                {msg}
                                            </div>
                                        })}

                                        // 27 Backpack slots (3 x 9)
                                        <div style="display:flex;justify-content:space-between;align-items:center;">
                                            <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                                "BACKPACK"
                                            </h3>
                                            <span style="font-size:12px;color:var(--text-secondary-on-silver);">
                                                "Click to select/move · Right-click to place 1"
                                            </span>
                                        </div>
                                        <div class="mc-inv-grid" data-testid="inventory-backpack-grid">
                                            {(HOTBAR_SLOTS..TOTAL_INVENTORY_SLOTS).map(|idx| {
                                                let stack = inv.slot(idx).cloned();
                                                let slot_ref = SlotRef::Inventory(idx);
                                                let is_sel = sel == Some(slot_ref);
                                                let title = stack
                                                    .as_ref()
                                                    .map(|s| format!("{} (x{}) — Click to move, Shift+Click to transfer", item_display_name(&s.item_id), s.count))
                                                    .unwrap_or_else(|| "Empty backpack slot".to_string());
                                                let cls = if is_sel {
                                                    "mc-inv-slot mc-inv-slot--selected"
                                                } else {
                                                    "mc-inv-slot"
                                                };
                                                view! {
                                                    <button
                                                        type="button"
                                                        class=cls
                                                        title=title.clone()
                                                        aria-label=title
                                                        data-testid=format!("inv-slot-{idx}")
                                                        on:click=move |ev: web_sys::MouseEvent| {
                                                            on_slot_left_click(slot_ref, ev.shift_key());
                                                        }
                                                        on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                            ev.prevent_default();
                                                            on_slot_right_click(slot_ref);
                                                        }
                                                    >
                                                        {stack.map(|st| {
                                                            let vis = item_visual(&st.item_id);
                                                            let cnt = st.count;
                                                            view! {
                                                                <>
                                                                    {render_item_visual(vis, 30)}
                                                                    {(cnt > 1).then(|| view! {
                                                                        <span class="mc-slot-count">{cnt}</span>
                                                                    })}
                                                                </>
                                                            }
                                                        })}
                                                    </button>
                                                }
                                            }).collect::<Vec<_>>()}
                                        </div>

                                        // 9 Hotbar slots
                                        <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
                                            <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                                "HOTBAR (1–9)"
                                            </h3>
                                            <span style="font-size:12px;color:var(--text-secondary-on-silver);">
                                                "Shift+Click to quick-move"
                                            </span>
                                        </div>
                                        <div class="mc-inv-grid" data-testid="inventory-hotbar-grid">
                                            {(0..HOTBAR_SLOTS).map(|idx| {
                                                let stack = inv.slot(idx).cloned();
                                                let slot_ref = SlotRef::Inventory(idx);
                                                let is_sel = sel == Some(slot_ref);
                                                let is_active = active_hotbar == idx;
                                                let slot_num = idx + 1;
                                                let title = stack
                                                    .as_ref()
                                                    .map(|s| format!("Hotbar {slot_num}: {} (x{})", item_display_name(&s.item_id), s.count))
                                                    .unwrap_or_else(|| format!("Hotbar {slot_num}: Empty"));
                                                let cls = if is_sel {
                                                    "mc-inv-slot mc-inv-slot--selected"
                                                } else if is_active {
                                                    "mc-inv-slot mc-inv-slot--active"
                                                } else {
                                                    "mc-inv-slot"
                                                };
                                                view! {
                                                    <button
                                                        type="button"
                                                        class=cls
                                                        title=title.clone()
                                                        aria-label=title
                                                        data-testid=format!("inv-slot-{idx}")
                                                        on:click=move |ev: web_sys::MouseEvent| {
                                                            on_slot_left_click(slot_ref, ev.shift_key());
                                                        }
                                                        on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                            ev.prevent_default();
                                                            on_slot_right_click(slot_ref);
                                                        }
                                                    >
                                                        <span class="mc-hotbar-slot__num">{slot_num}</span>
                                                        {stack.map(|st| {
                                                            let vis = item_visual(&st.item_id);
                                                            let cnt = st.count;
                                                            view! {
                                                                <>
                                                                    {render_item_visual(vis, 30)}
                                                                    {(cnt > 1).then(|| view! {
                                                                        <span class="mc-slot-count">{cnt}</span>
                                                                    })}
                                                                </>
                                                            }
                                                        })}
                                                    </button>
                                                }
                                            }).collect::<Vec<_>>()}
                                        </div>
                                    </section>

                                    // Right Column: Minecraft Recipe Book with 2x2 Pattern Previews + Click-to-Fill
                                    <section class="mc-craft-col" aria-label="Recipe book">
                                        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                                            <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                                "📖 RECIPE BOOK"
                                            </h3>
                                            <div style="display:flex;align-items:center;gap:6px;">
                                                <McChip tone=ready_tone>
                                                    {format!("{ready_count} ready")}
                                                </McChip>
                                                <button
                                                    type="button"
                                                    class=if only_ready { "mc-btn mc-btn--xp" } else { "mc-btn" }
                                                    style="padding:5px 10px;font-size:13px;"
                                                    data-testid="crafting-filter-toggle"
                                                    on:click=move |_| {
                                                        let _ = play_global_sound(&SoundCue::UiClick);
                                                        craftable_only.update(|v| *v = !*v);
                                                    }
                                                >
                                                    {if only_ready { "Craftable Only" } else { "All Recipes" }}
                                                </button>
                                            </div>
                                        </div>

                                        <div class="mc-craft-list" data-testid="crafting-recipe-list">
                                            {
                                                let mut recipes: Vec<_> = CRAFTING_RECIPES
                                                    .iter()
                                                    .filter(|r| !only_ready || combined_inv.has_recipe_materials(r))
                                                    .collect();
                                                recipes.sort_by_key(|r| !combined_inv.has_recipe_materials(r));

                                                if recipes.is_empty() {
                                                    vec![view! {
                                                        <div class="mc-panel--dark" style="padding:12px;font-size:14px;">
                                                            "No craftable recipes yet — gather blocks in the world or switch to All Recipes to see every 2×2 pattern."
                                                        </div>
                                                    }.into_any()]
                                                } else {
                                                    recipes.into_iter().map(|recipe| {
                                                        let recipe_id = recipe.id;
                                                        let has_mats = combined_inv.has_recipe_materials(recipe);
                                                        let out_name = item_display_name(recipe.output_item);
                                                        let out_vis = item_visual(recipe.output_item);
                                                        let out_count = recipe.output_count;
                                                        let preview = recipe.preview_grid();
                                                        let badge_txt = if recipe.is_shaped() { "2×2 Pattern" } else { "Any Slot" };

                                                        let ing_views: Vec<_> = recipe
                                                            .ingredients
                                                            .iter()
                                                            .map(|ing| {
                                                                let owned = combined_inv.count_of(ing.item_id);
                                                                let ok = owned >= ing.count;
                                                                let ing_name = item_display_name(ing.item_id);
                                                                let tone = if ok { "xp" } else { "red" };
                                                                let sym = if ok { "✓" } else { "✕" };
                                                                view! {
                                                                    <McChip tone=tone>
                                                                        {format!("{sym} {ing_name} {owned}/{}", ing.count)}
                                                                    </McChip>
                                                                }
                                                            })
                                                            .collect();

                                                        view! {
                                                            <div
                                                                class=if has_mats {
                                                                    "mc-panel--dark mc-recipe-card mc-recipe-card--ready"
                                                                } else {
                                                                    "mc-panel--dark mc-recipe-card"
                                                                }
                                                                data-testid=format!("recipe-{recipe_id}")
                                                            >
                                                                <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
                                                                    // Mini 2x2 Pattern Preview -> Arrow -> Output
                                                                    <div class="mc-mini-recipe" title=recipe.description>
                                                                        <div class="mc-mini-grid-2x2">
                                                                            {preview.into_iter().map(|cell| {
                                                                                view! {
                                                                                    <div class="mc-mini-slot">
                                                                                        {cell.map(|id| render_item_visual(item_visual(id), 16))}
                                                                                    </div>
                                                                                }
                                                                            }).collect::<Vec<_>>()}
                                                                        </div>
                                                                        <span class="mc-mini-arrow" aria-hidden="true">"➔"</span>
                                                                        <div class="mc-inv-slot" style="width:36px;height:36px;cursor:default;">
                                                                            {render_item_visual(out_vis, 24)}
                                                                            {(out_count > 1).then(|| view! {
                                                                                <span class="mc-slot-count">{out_count}</span>
                                                                            })}
                                                                        </div>
                                                                    </div>

                                                                    <div style="flex:1;min-width:110px;">
                                                                        <div style="font-weight:700;color:#FFFFFF;font-size:14px;">
                                                                            {format!("{out_name} ×{out_count}")}
                                                                        </div>
                                                                        <div style="font-size:11px;color:var(--text-muted-on-dark);">
                                                                            {badge_txt}
                                                                        </div>
                                                                    </div>

                                                                    <McButton
                                                                        variant=if has_mats { McButtonVariant::Xp } else { McButtonVariant::Stone }
                                                                        disabled=Signal::derive(move || !has_mats)
                                                                        id=format!("craft-btn-{recipe_id}")
                                                                        on_click=Callback::new(move |_| {
                                                                            let mut g = crafting_grid.get_untracked();
                                                                            let mut res = Err(CraftError::UnknownRecipe);
                                                                            session.inventory.update(|inv| {
                                                                                res = inv.autofill_grid(&mut g, recipe_id);
                                                                            });
                                                                            match res {
                                                                                Ok(rec) => {
                                                                                    crafting_grid.set(g);
                                                                                    session.sync_hotbar_from_inventory();
                                                                                    selected_slot.set(None);
                                                                                    status_msg.set(Some(format!(
                                                                                        "Loaded {} into the 2×2 grid — click the Result slot to craft!",
                                                                                        item_display_name(rec.output_item)
                                                                                    )));
                                                                                }
                                                                                Err(CraftError::InventoryFull) => {
                                                                                    session.play_cue(&SoundCue::QuizWrong);
                                                                                    status_msg.set(Some("Inventory is full — free a slot first.".to_string()));
                                                                                }
                                                                                Err(_) => {
                                                                                    session.play_cue(&SoundCue::QuizWrong);
                                                                                    status_msg.set(Some("Missing required materials.".to_string()));
                                                                                }
                                                                            }
                                                                        })
                                                                    >
                                                                        "Fill 2×2"
                                                                    </McButton>
                                                                </div>
                                                                <div style="display:flex;flex-wrap:wrap;gap:5px;margin-top:7px;">
                                                                    {ing_views}
                                                                </div>
                                                            </div>
                                                        }.into_any()
                                                    }).collect::<Vec<_>>()
                                                }
                                            }
                                        </div>
                                    </section>
                                </div>
                            }
                        }}
                    </McSilverPanel>
                </div>
            })
        }}
    }
}
