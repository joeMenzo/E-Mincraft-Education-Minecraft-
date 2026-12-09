//! World HUD Overlay (`PRD §10.3`, `§10.5`, `FR-701–705`, `FR-1102`).
//! Includes: chapter-colored Minimap (132x92), Quest Tracker, Crosshair + Target Callout,
//! green XP bar + Level, 9-slot Hotbar with Pickaxe Tier, always-visible top-right Mute (default 60%),
//! Settings Gear, FIFO Advancement Toast Stack (max 3 visible, hover-pause, 5s dwell),
//! Offline/Streaming/Mini-World banners, and Captions Pulse Bar.

use crate::gameplay::{item_display_name, item_visual, ItemVisual, HOTBAR_SLOTS};
use crate::state::{ControlDeviceMode, SyncStatus, WorldSessionStore};
use crate::ui::primitives::{
    BlockIcon, McChip, McIconButton, McProgressBar, McProgressVariant, McSign, PickaxeIcon,
};
use emc_engine::{play_global_sound, SoundCue, TextureLayer};
use leptos::prelude::*;

#[component]
pub fn WorldHud(
    minimap_ref: NodeRef<leptos::html::Canvas>,
    #[prop(into)] on_select_hotbar: Callback<usize>,
) -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();

    view! {
        <div class="mc-hud" data-testid="world-hud">
            // Top-Left: Chapter-Colored Minimap + Quest Tracker (PRD §10.3)
            <div class="mc-hud__tl">
                <div class="mc-minimap-frame" title="Chapter-colored minimap (press M for full map)">
                    <canvas
                        node_ref=minimap_ref
                        width="132"
                        height="92"
                        style="width:132px;height:92px;display:block;image-rendering:pixelated;"
                    />
                </div>

                <div class="mc-panel--dark mc-fade-up" style="padding:8px 10px;font-size:14px;">
                    <div class="mc-px" style="color:var(--gold);margin-bottom:4px;font-size:14px;">
                        "QUEST TRACKER"
                    </div>
                    <div data-testid="quest-tracker-text">
                        {move || {
                            let manifest = session.manifest.get();
                            let prog = session.progress.get();
                            let total_kus = manifest
                                .as_ref()
                                .map(|m| {
                                    let mut ids = std::collections::HashSet::new();
                                    for p in &m.placements {
                                        if let emc_core::Placement::KuCluster { ku_id, .. } = p {
                                            ids.insert(ku_id.clone());
                                        }
                                    }
                                    ids.len()
                                })
                                .filter(|&n| n > 0)
                                .unwrap_or_else(|| session.kus.get().len());
                            let learned = prog.as_ref().map(|p| p.kus_learned_count).unwrap_or(0);
                            let region_name = manifest
                                .as_ref()
                                .and_then(|m| m.regions.first().map(|r| r.name.clone()))
                                .unwrap_or_else(|| "The Library".to_string());
                            format!("{region_name}: {learned}/{total_kus} quizzes")
                        }}
                    </div>
                    <div style="margin-top:6px;">
                        <McProgressBar
                            pct=Signal::derive(move || {
                                let total = session
                                    .manifest
                                    .get()
                                    .map(|m| {
                                        let mut ids = std::collections::HashSet::new();
                                        for p in &m.placements {
                                            if let emc_core::Placement::KuCluster { ku_id, .. } = p {
                                                ids.insert(ku_id.clone());
                                            }
                                        }
                                        ids.len()
                                    })
                                    .filter(|&n| n > 0)
                                    .unwrap_or_else(|| session.kus.get().len());
                                let learned = session
                                    .progress
                                    .get()
                                    .map(|p| p.kus_learned_count)
                                    .unwrap_or(0);
                                if total == 0 {
                                    0.0
                                } else {
                                    ((learned as f32) / (total as f32) * 100.0).min(100.0)
                                }
                            })
                            variant=McProgressVariant::Xp
                            label=Signal::derive(move || {
                                let learned = session
                                    .progress
                                    .get()
                                    .map(|p| p.kus_learned_count)
                                    .unwrap_or(0);
                                let total = session
                                    .manifest
                                    .get()
                                    .map(|m| {
                                        let mut ids = std::collections::HashSet::new();
                                        for p in &m.placements {
                                            if let emc_core::Placement::KuCluster { ku_id, .. } = p {
                                                ids.insert(ku_id.clone());
                                            }
                                        }
                                        ids.len()
                                    })
                                    .filter(|&n| n > 0)
                                    .unwrap_or_else(|| session.kus.get().len());
                                format!("PDF {learned}/{total}")
                            })
                        />
                    </div>
                    {move || {
                        session.waypoint_ku_id.get().map(|wp| {
                            view! {
                                <div style="margin-top:4px;color:var(--diamond-cyan);font-weight:700;">
                                    {format!("🧭 Waypoint: {wp}")}
                                </div>
                            }
                        })
                    }}
                    {move || {
                        let due = session.due_review_count.get();
                        if due > 0 {
                            Some(view! {
                                <div style="margin-top:4px;color:var(--copper);font-weight:700;">
                                    {format!("🔔 {due} cards due for review")}
                                </div>
                            })
                        } else {
                            None
                        }
                    }}
                    {#[cfg(feature = "p1-streaks")]
                    {
                        move || {
                            let streak = session.progress.get().map(|p| p.streak_days).unwrap_or(0);
                            (streak > 0).then(|| view! {
                                <div style="margin-top:4px;color:var(--gold);font-weight:700;">
                                    {format!("🔥 {streak}-day study streak")}
                                </div>
                            })
                        }
                    }}
                </div>
            </div>

            // Top-Center Banners: Offline, Streaming, Mini World Notice
            <div style="position:absolute;top:12px;left:50%;transform:translateX(-50%);display:flex;flex-direction:column;gap:6px;align-items:center;pointer-events:auto;">
                {move || match session.sync_status.get() {
                    SyncStatus::Offline { queued } => Some(view! {
                        <div data-testid="offline-banner">
                            <McSign title="Offline — progress saved locally">
                                {format!("{queued} change(s) queued for automatic sync on reconnect.")}
                            </McSign>
                        </div>
                    }),
                    _ => None,
                }}
                {move || {
                    session.streaming_banner.get().map(|msg| {
                        view! { <McChip tone="amethyst">{msg}</McChip> }
                    })
                }}
                {move || {
                    session.manifest.get().and_then(|m| {
                        if m.mini_world {
                            Some(view! {
                                <McChip tone="gold">
                                    {m.mini_world_notice.unwrap_or_else(|| emc_core::MINI_WORLD_NOTICE.to_string())}
                                </McChip>
                            })
                        } else {
                            None
                        }
                    })
                }}
            </div>

            // Top-Right: Always-Visible Mute (default ON 60%), Settings Gear, Backend Badge, FIFO Toast Stack
            <div class="mc-hud__tr">
                <div class="mc-hud__tr-bar">
                    {move || {
                        session.backend_kind.get().map(|bk| {
                            view! {
                                <McChip tone=if bk.is_2d() { "gold" } else { "xp" }>
                                    {bk.label()}
                                </McChip>
                            }
                        })
                    }}
                    {move || {
                        session.device_mode.get().map(|dm| {
                            let label = match dm {
                                ControlDeviceMode::Pc => "🖥️ PC",
                                ControlDeviceMode::Mobile => "📱 Mobile",
                            };
                            view! {
                                <button
                                    type="button"
                                    class="mc-btn"
                                    data-testid="hud-device-toggle"
                                    title="Switch between PC and Mobile touch controls"
                                    style="min-height:36px;padding:4px 10px;font-size:13px;"
                                    on:click=move |_| {
                                        let next = match session.device_mode.get_untracked() {
                                            Some(ControlDeviceMode::Mobile) => ControlDeviceMode::Pc,
                                            _ => ControlDeviceMode::Mobile,
                                        };
                                        session.device_mode.set(Some(next));
                                    }
                                >
                                    {label}
                                </button>
                            }
                        })
                    }}
                    <McIconButton
                        id="hud-inventory-btn"
                        aria_label="Open Inventory and Crafting (E)"
                        pressed=Signal::derive(move || {
                            session.inventory_open.get() || session.crafting_table_open.get()
                        })
                        on_click=Callback::new(move |_| {
                            if session.crafting_table_open.get_untracked() {
                                session.crafting_table_open.set(false);
                            } else {
                                session.inventory_open.update(|v| *v = !*v);
                            }
                        })
                    >
                        "🎒"
                    </McIconButton>
                    <McIconButton
                        id="hud-codex-btn"
                        aria_label="Open Knowledge Codex (C)"
                        pressed=Signal::derive(move || session.codex_open.get())
                        on_click=Callback::new(move |_| session.codex_open.update(|v| *v = !*v))
                    >
                        "📖"
                    </McIconButton>
                    <McIconButton
                        id="hud-map-btn"
                        aria_label="Open World Map (M)"
                        pressed=Signal::derive(move || session.map_open.get())
                        on_click=Callback::new(move |_| session.map_open.update(|v| *v = !*v))
                    >
                        "🗺"
                    </McIconButton>
                    <McIconButton
                        id="hud-adv-btn"
                        aria_label="Open Advancements (Tab)"
                        pressed=Signal::derive(move || session.adv_tree_open.get())
                        on_click=Callback::new(move |_| session.adv_tree_open.update(|v| *v = !*v))
                    >
                        "★"
                    </McIconButton>
                    <McIconButton
                        id="hud-mute-btn"
                        aria_label="Toggle master mute"
                        pressed=Signal::derive(move || !session.settings.get().muted)
                        on_click=Callback::new(move |_| session.toggle_mute())
                    >
                        {move || if session.settings.get().muted { "🔇" } else { "🔊" }}
                    </McIconButton>
                    <McIconButton
                        id="hud-settings-btn"
                        aria_label="Open Pause and Settings (Esc)"
                        on_click=Callback::new(move |_| session.pause_open.update(|v| *v = !*v))
                    >
                        "⚙"
                    </McIconButton>
                </div>

                // FIFO Advancement Toast Stack (max 3 visible, hover-pauses 5s dwell, click -> insight popup)
                <div class="mc-toast-stack" aria-live="polite" data-testid="toast-stack">
                    {move || {
                        session.visible_toasts.get().into_iter().map(|vt| {
                            let id = vt.toast.id;
                            let toast_clone = vt.toast.clone();
                            let name = vt.toast.name.clone();
                            let xp = vt.toast.xp;
                            let icon = match vt.toast.frame {
                                emc_core::AdvancementFrame::Challenge => TextureLayer::Diamond,
                                emc_core::AdvancementFrame::Goal => TextureLayer::Gold,
                                emc_core::AdvancementFrame::Task => TextureLayer::GrassSide,
                            };
                            view! {
                                <button
                                    type="button"
                                    class="mc-toast"
                                    role="status"
                                    data-testid=format!("adv-toast-{id}")
                                    on:mouseenter=move |_| session.set_toast_paused(id, true)
                                    on:mouseleave=move |_| session.set_toast_paused(id, false)
                                    on:focusin=move |_| session.set_toast_paused(id, true)
                                    on:focusout=move |_| session.set_toast_paused(id, false)
                                    on:click=move |_| {
                                        let _ = play_global_sound(&SoundCue::UiClick);
                                        session.dismiss_toast(id);
                                        session.open_advancement_insight(toast_clone.clone(), None);
                                    }
                                >
                                    <BlockIcon layer=icon size_px=32 />
                                    <div style="min-width:0;flex:1;">
                                        <div class="mc-toast__heading">"Advancement made!"</div>
                                        <div class="mc-toast__name">{name}</div>
                                        <div class="mc-toast__hint">{format!("+{xp} XP · Click for insight")}</div>
                                    </div>
                                </button>
                            }
                        }).collect::<Vec<_>>()
                    }}
                </div>
            </div>

            // Center: Crosshair (pulses gold when aiming at a breakable block or chest)
            <div class="mc-hud__center">
                <div
                    class=move || if session.target_callout.get().is_some() {
                        "mc-crosshair mc-crosshair--target"
                    } else {
                        "mc-crosshair"
                    }
                    aria-hidden="true"
                />
            </div>

            // First-Person Left-Side Hand holding active slot item (or bare hand when empty)
            {move || {
                (!session.any_modal_open()).then(|| {
                    let slot = session.active_hotbar_slot.get();
                    let swinging = session.hand_swinging.get();
                    let moving = session.hand_moving.get();
                    let crouching = session.is_crouching.get();
                    let active_stack = session.inventory.get().slot(slot).cloned();
                    let base_cls = if swinging {
                        "mc-fp-hand-left mc-fp-hand-left--swinging"
                    } else if moving {
                        "mc-fp-hand-left mc-fp-hand-left--walking"
                    } else {
                        "mc-fp-hand-left mc-fp-hand-left--idle"
                    };
                    let cls = if crouching {
                        format!("{base_cls} mc-fp-hand-left--crouching")
                    } else {
                        base_cls.to_string()
                    };
                    view! {
                        <div class=cls aria-hidden="true" data-testid="left-hand-viewmodel">
                            <div class="mc-fp-arm">
                                {active_stack.map(|st| {
                                    let vis = item_visual(&st.item_id);
                                    view! {
                                        <div class="mc-fp-held-item">
                                            {match vis {
                                                ItemVisual::Pickaxe(tier) => {
                                                    let tier_sig = Signal::derive(move || tier);
                                                    view! { <PickaxeIcon tier=tier_sig size_px=88 /> }.into_any()
                                                }
                                                ItemVisual::Block(layer) => {
                                                    view! { <BlockIcon layer=layer size_px=68 /> }.into_any()
                                                }
                                            }}
                                        </div>
                                    }
                                })}
                            </div>
                        </div>
                    }
                })
            }}

            // Bottom-Center: Crouch Indicator + Target Callout + XP Flash + Green XP Bar + Level + 9-Slot Hotbar
            <div class="mc-hud__bottom">
                {move || {
                    session.is_crouching.get().then(|| view! {
                        <div data-testid="crouch-indicator">
                            <McChip tone="amethyst">"CROUCHING (SHIFT)"</McChip>
                        </div>
                    })
                }}
                {move || {
                    session.target_callout.get().map(|txt| {
                        let rtl = crate::ui::primitives::is_rtl_text(&txt);
                        view! {
                            <div class=if rtl { "mc-pill-in mc-rtl" } else { "mc-pill-in" }>
                                <McChip tone="gold">{txt}</McChip>
                            </div>
                        }
                    })
                }}
                {move || {
                    session.xp_flash_text.get().map(|txt| {
                        view! {
                            <div class="mc-xp-flash">
                                <McChip tone="xp">{txt}</McChip>
                            </div>
                        }
                    })
                }}

                <div style="width:min(420px,92vw);">
                    <McProgressBar
                        pct=Signal::derive(move || {
                            session.progress.get().map(|p| {
                                if p.xp_for_next_level == 0 {
                                    0.0
                                } else {
                                    (p.xp_in_level as f32 / p.xp_for_next_level as f32) * 100.0
                                }
                            }).unwrap_or(0.0)
                        })
                        variant=McProgressVariant::Xp
                        label=Signal::derive(move || {
                            session.progress.get().map(|p| {
                                format!("Lv {} · {} / {} XP", p.level, p.xp_in_level, p.xp_for_next_level)
                            }).unwrap_or_else(|| "Lv 1 · 0 / 100 XP".to_string())
                        })
                    />
                </div>

                <div class="mc-hotbar" role="toolbar" aria-label="9-slot hotbar" data-testid="hud-hotbar">
                    {(0..HOTBAR_SLOTS).map(|idx| {
                        let slot_num = idx + 1;
                        view! {
                            <button
                                type="button"
                                class=move || if session.active_hotbar_slot.get() == idx {
                                    "mc-hotbar-slot mc-hotbar-slot--active"
                                } else {
                                    "mc-hotbar-slot"
                                }
                                data-testid=format!("hotbar-slot-{idx}")
                                title=move || {
                                    session.inventory.get().slot(idx)
                                        .map(|s| format!("{} (x{})", item_display_name(&s.item_id), s.count))
                                        .unwrap_or_else(|| format!("Slot {slot_num}: Empty (Press E for Inventory)"))
                                }
                                aria-label=move || {
                                    session.inventory.get().slot(idx)
                                        .map(|s| format!("Slot {slot_num}: {} x{}", item_display_name(&s.item_id), s.count))
                                        .unwrap_or_else(|| format!("Slot {slot_num}: Empty"))
                                }
                                on:click=move |_| {
                                    let _ = play_global_sound(&SoundCue::UiClick);
                                    on_select_hotbar.run(idx);
                                }
                            >
                                <span class="mc-hotbar-slot__num">{slot_num}</span>
                                {move || {
                                    session.inventory.get().slot(idx).cloned().map(|st| {
                                        let vis = item_visual(&st.item_id);
                                        let cnt = st.count;
                                        view! {
                                            <>
                                                {match vis {
                                                    ItemVisual::Pickaxe(tier) => {
                                                        let tier_sig = Signal::derive(move || tier);
                                                        view! { <PickaxeIcon tier=tier_sig size_px=30 /> }.into_any()
                                                    }
                                                    ItemVisual::Block(layer) => {
                                                        view! { <BlockIcon layer=layer size_px=28 /> }.into_any()
                                                    }
                                                }}
                                                {(cnt > 1).then(|| view! {
                                                    <span class="mc-slot-count">{cnt}</span>
                                                })}
                                            </>
                                        }
                                    })
                                }}
                            </button>
                        }
                    }).collect::<Vec<_>>()}
                </div>
            </div>

            // Captions Pulse Bar (FR-1102, DoD-16)
            <div class="mc-captions-bar" role="status" aria-live="polite" data-testid="captions-bar">
                {move || {
                    session.captions.get().into_iter().map(|c| {
                        view! { <div class="mc-caption-pill">{c.text}</div> }
                    }).collect::<Vec<_>>()
                }}
            </div>
        </div>
    }
}
