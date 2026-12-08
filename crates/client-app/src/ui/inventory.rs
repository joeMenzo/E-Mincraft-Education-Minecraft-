//! Player Inventory & Crafting Modal (`E` key).
//! - 27 backpack storage slots (indices 9..36) + 9 hotbar slots (indices 0..9).
//! - Click-to-select & click-to-swap/merge slots, quick transfer, and drop-to-world.
//! - Built-in Crafting Bench showing all available recipes, live ingredient counts,
//!   "Craftable Only" filter, and atomic material consumption on craft.

use crate::gameplay::{
    item_display_name, item_visual, lookup_item, CraftError, ItemVisual, CRAFTING_RECIPES,
    HOTBAR_SLOTS, TOTAL_INVENTORY_SLOTS,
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

fn render_item_visual(visual: ItemVisual, size_px: u32) -> AnyView {
    match visual {
        ItemVisual::Block(layer) => view! { <BlockIcon layer=layer size_px=size_px /> }.into_any(),
        ItemVisual::Pickaxe(tier) => {
            let tier_sig = Signal::derive(move || tier);
            view! { <PickaxeIcon tier=tier_sig size_px=size_px /> }.into_any()
        }
    }
}

#[component]
pub fn InventoryModal(#[prop(into)] on_drop_item: Callback<(String, u32)>) -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let prev_focus = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let selected_slot = RwSignal::new(Option::<usize>::None);
    let craftable_only = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);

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
            prev_focus.with_value(|el| restore_focus(el.as_ref()));
            prev_focus.set_value(None);
        }
    });

    let close = Callback::new(move |()| {
        selected_slot.set(None);
        session.inventory_open.set(false);
    });

    let on_slot_click = move |idx: usize, shift_key: bool| {
        let _ = play_global_sound(&SoundCue::UiClick);
        if shift_key {
            selected_slot.set(None);
            session.inventory.update(|inv| {
                inv.quick_transfer_slot(idx);
            });
            session.sync_hotbar_from_inventory();
            return;
        }
        if let Some(prev) = selected_slot.get_untracked() {
            if prev == idx {
                selected_slot.set(None);
            } else {
                session.inventory.update(|inv| {
                    inv.swap_or_merge_slots(prev, idx);
                });
                session.sync_hotbar_from_inventory();
                selected_slot.set(None);
            }
        } else if session.inventory.get_untracked().slot(idx).is_some() {
            selected_slot.set(Some(idx));
        }
    };

    view! {
        // Outer closure reads ONLY `session.inventory_open.get()` so slot selection,
        // item moves, and crafting updates NEVER remount the dialog or trigger Effect loops.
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
                    <McSilverPanel style="width:min(980px,95vw);max-height:90vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "Inventory & Crafting (E)".to_string())
                            title_id="emc-inventory-title"
                            icon=TextureLayer::OakPlanks
                            bob_icon=false
                            on_close=close
                        />

                        {move || {
                            let inv = session.inventory.get();
                            let sel = selected_slot.get();
                            let only_ready = craftable_only.get();
                            let ready_count = CRAFTING_RECIPES
                                .iter()
                                .filter(|r| inv.can_craft(r))
                                .count();
                            let ready_tone = if ready_count > 0 { "xp" } else { "gold" };
                            let total_items = inv.total_item_count();
                            let active_hotbar = session.active_hotbar_slot.get();

                            view! {
                        <div class="mc-inv-layout">
                            // Left Column: Backpack + Hotbar + Selected Item Actions
                            <section class="mc-inv-col" aria-label="Player inventory slots">
                                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                                    <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                        "BACKPACK"
                                    </h3>
                                    <McChip tone="gold">
                                        {format!("{total_items} items")}
                                    </McChip>
                                </div>

                                {inv.is_empty().then(|| view! {
                                    <div
                                        class="mc-panel--dark"
                                        data-testid="inventory-empty-notice"
                                        style="padding:10px 12px;font-size:14px;color:var(--text-on-dark);"
                                    >
                                        "Your inventory is empty. Mine blocks in the world and walk near dropped items to pick them up!"
                                    </div>
                                })}

                                // 27 Backpack slots (3 x 9)
                                <div class="mc-inv-grid" data-testid="inventory-backpack-grid">
                                    {(HOTBAR_SLOTS..TOTAL_INVENTORY_SLOTS).map(|idx| {
                                        let stack = inv.slot(idx).cloned();
                                        let is_sel = sel == Some(idx);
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
                                                    on_slot_click(idx, ev.shift_key());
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
                                <div style="display:flex;justify-content:space-between;align-items:center;margin-top:6px;">
                                    <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                        "HOTBAR (1–9)"
                                    </h3>
                                    <span style="font-size:13px;color:var(--text-secondary-on-silver);">
                                        "Click two slots to swap · Shift+Click to quick-move"
                                    </span>
                                </div>
                                <div class="mc-inv-grid" data-testid="inventory-hotbar-grid">
                                    {(0..HOTBAR_SLOTS).map(|idx| {
                                        let stack = inv.slot(idx).cloned();
                                        let is_sel = sel == Some(idx);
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
                                                    on_slot_click(idx, ev.shift_key());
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

                                // Selected slot action bar
                                {sel.and_then(|s_idx| inv.slot(s_idx).cloned().map(|st| (s_idx, st))).map(|(s_idx, st)| {
                                    let name = item_display_name(&st.item_id).to_string();
                                    let cat = lookup_item(&st.item_id)
                                        .map(|d| d.category)
                                        .unwrap_or("Item");
                                    let placeable = lookup_item(&st.item_id)
                                        .and_then(|d| d.placeable_wire)
                                        .is_some();
                                    let vis = item_visual(&st.item_id);
                                    let transfer_label = if s_idx < HOTBAR_SLOTS {
                                        "Move to Backpack"
                                    } else {
                                        "Move to Hotbar"
                                    };
                                    view! {
                                        <McPanel dark=true style="padding:10px;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
                                            <div style="display:flex;align-items:center;gap:10px;">
                                                {render_item_visual(vis, 30)}
                                                <div>
                                                    <div style="font-weight:700;color:#FFFFFF;">
                                                        {format!("{name} ×{}", st.count)}
                                                    </div>
                                                    <div style="font-size:12px;color:var(--text-muted-on-dark);">
                                                        {if placeable {
                                                            format!("{cat} · Placeable (Right-Click / F)")
                                                        } else {
                                                            format!("{cat} · Crafting Material / Tool")
                                                        }}
                                                    </div>
                                                </div>
                                            </div>
                                            <div style="display:flex;gap:8px;flex-wrap:wrap;">
                                                <McButton
                                                    variant=McButtonVariant::Stone
                                                    on_click=Callback::new(move |_| {
                                                        session.inventory.update(|inv| {
                                                            inv.quick_transfer_slot(s_idx);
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
                                                            if let Some(removed) = inv.consume_from_slot(s_idx, 1) {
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
                                                            if session.inventory.get_untracked().slot(s_idx).is_none() {
                                                                selected_slot.set(None);
                                                            }
                                                        }
                                                    })
                                                >
                                                    "Drop 1"
                                                </McButton>
                                            </div>
                                        </McPanel>
                                    }
                                })}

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
                            </section>

                            // Right Column: Crafting Bench
                            <section class="mc-craft-col" aria-label="Crafting recipes">
                                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                                    <h3 class="mc-px" style="margin:0;color:#20202A;text-shadow:none;">
                                        "CRAFTING"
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
                                        // Sort ready recipes to the top while keeping catalog order within each group
                                        let mut recipes: Vec<_> = CRAFTING_RECIPES
                                            .iter()
                                            .filter(|r| !only_ready || inv.can_craft(r))
                                            .collect();
                                        recipes.sort_by_key(|r| !inv.can_craft(r));

                                        if recipes.is_empty() {
                                            vec![view! {
                                                <div class="mc-panel--dark" style="padding:12px;font-size:14px;">
                                                    "No craftable recipes yet — gather blocks in the world or switch to All Recipes to see what you need."
                                                </div>
                                            }.into_any()]
                                        } else {
                                            recipes.into_iter().map(|recipe| {
                                                let recipe_id = recipe.id;
                                                let can_craft = inv.can_craft(recipe);
                                                let out_name = item_display_name(recipe.output_item);
                                                let out_vis = item_visual(recipe.output_item);
                                                let out_count = recipe.output_count;
                                                let desc = recipe.description;

                                                let ing_views: Vec<_> = recipe
                                                    .ingredients
                                                    .iter()
                                                    .map(|ing| {
                                                        let owned = inv.count_of(ing.item_id);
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
                                                        class=if can_craft {
                                                            "mc-panel--dark mc-recipe-card mc-recipe-card--ready"
                                                        } else {
                                                            "mc-panel--dark mc-recipe-card"
                                                        }
                                                        data-testid=format!("recipe-{recipe_id}")
                                                    >
                                                        <div style="display:flex;align-items:center;gap:10px;">
                                                            <div class="mc-inv-slot" style="width:40px;height:40px;cursor:default;">
                                                                {render_item_visual(out_vis, 28)}
                                                                {(out_count > 1).then(|| view! {
                                                                    <span class="mc-slot-count">{out_count}</span>
                                                                })}
                                                            </div>
                                                            <div style="flex:1;min-width:0;">
                                                                <div style="font-weight:700;color:#FFFFFF;font-size:15px;">
                                                                    {format!("{out_name} ×{out_count}")}
                                                                </div>
                                                                <div style="font-size:12px;color:var(--text-muted-on-dark);">
                                                                    {desc}
                                                                </div>
                                                            </div>
                                                            <McButton
                                                                variant=if can_craft { McButtonVariant::Xp } else { McButtonVariant::Stone }
                                                                disabled=Signal::derive(move || !can_craft)
                                                                id=format!("craft-btn-{recipe_id}")
                                                                on_click=Callback::new(move |_| {
                                                                    let mut result = Err(CraftError::UnknownRecipe);
                                                                    session.inventory.update(|inv| {
                                                                        result = inv.craft_recipe(recipe_id);
                                                                    });
                                                                    match result {
                                                                        Ok(crafted) => {
                                                                            // Upgrade active tool tier if a higher-tier pickaxe was crafted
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
                                                                                crafted.output_count,
                                                                                item_display_name(crafted.output_item)
                                                                            );
                                                                            session.push_caption(msg.clone());
                                                                            status_msg.set(Some(msg));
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
                                                                "Craft"
                                                            </McButton>
                                                        </div>
                                                        <div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:8px;">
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
