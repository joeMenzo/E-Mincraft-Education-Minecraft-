//! World Map Modal (`M` key, P0 overview + P1 Knowledge Atlas with fogged silhouettes `FR-604`)
//! and Library Coverage Report Board (`FR-105`, `FR-308`).

use crate::state::WorldSessionStore;
use crate::ui::focus::{focus_first_in_container, trap_tab_in_container};
use crate::ui::primitives::{
    McButton, McButtonVariant, McChip, McDirtHeader, McSign, McSilverPanel,
};
use emc_core::{Placement, AI_DISCLOSURE_TEXT};
use emc_engine::TextureLayer;
use leptos::prelude::*;

#[component]
pub fn WorldMapModal() -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    #[cfg(feature = "p1-atlas")]
    let show_atlas = RwSignal::new(false);

    Effect::new(move |_| {
        if session.map_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let close = Callback::new(move |()| session.map_open.set(false));

    view! {
        {move || {
            if !session.map_open.get() {
                return None;
            }
            let manifest = session.manifest.get()?;
            let prog = session.progress.get();
            let unlocked = prog
                .as_ref()
                .map(|p| p.unlocked_regions.clone())
                .unwrap_or_else(|| vec!["r1".to_string()]);
            let free_roam = prog.as_ref().map(|p| p.free_roam).unwrap_or(false);

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-map-title"
                    data-testid="world-map-modal"
                    node_ref=modal_ref
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Escape" || ev.key() == "m" || ev.key() == "M" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        } else if let Some(el) = modal_ref.get() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <div class="mc-panel--dark mc-modal-pop" style="width:min(860px,94vw);max-height:88vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(move || format!(
                                "World Expedition Map · {}×{} · Seed {}",
                                manifest.size.x,
                                manifest.size.z,
                                manifest.seed_display.clone().unwrap_or_else(|| manifest.seed.to_uppercase())
                            ))
                            title_id="emc-map-title"
                            icon=TextureLayer::ChapterStone
                            bob_icon=false
                            on_close=close
                        />

                        {#[cfg(feature = "p1-atlas")]
                        {
                            view! {
                                <div class="mc-tabs" role="tablist">
                                    <button
                                        type="button"
                                        class="mc-tab"
                                        role="tab"
                                        aria-selected=move || if !show_atlas.get() { "true" } else { "false" }
                                        on:click=move |_| show_atlas.set(false)
                                    >"🗺 Expedition Regions"</button>
                                    <button
                                        type="button"
                                        class="mc-tab"
                                        role="tab"
                                        aria-selected=move || if show_atlas.get() { "true" } else { "false" }
                                        on:click=move |_| show_atlas.set(true)
                                    >"🌌 Knowledge Atlas (P1)"</button>
                                </div>
                            }
                        }}

                        <div style="flex:1;overflow-y:auto;padding:16px;display:flex;flex-direction:column;gap:14px;">
                            {move || {
                                #[cfg(feature = "p1-atlas")]
                                if show_atlas.get() {
                                    let all_kus = session.kus.get();
                                    let p = session.progress.get();
                                    return view! {
                                        <div data-testid="knowledge-atlas-p1">
                                            <McSign title="Knowledge Atlas — Growing World of Concepts">
                                                "Learned concepts shine in full color; unlearned neighbors appear as fogged silhouettes until you mine them."
                                            </McSign>
                                            <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(170px,1fr));gap:10px;margin-top:12px;">
                                                {all_kus.into_values().map(|ku| {
                                                    let learned = p.as_ref().and_then(|pr| pr.ku_states.get(&ku.id)).is_some();
                                                    let kid = ku.id.clone();
                                                    let title = ku.title;
                                                    if learned {
                                                        view! {
                                                            <McButton
                                                                variant=McButtonVariant::Xp
                                                                on_click=Callback::new(move |_| {
                                                                    session.map_open.set(false);
                                                                    session.open_ku_popup(kid.clone(), TextureLayer::KnowledgeOre, None, None);
                                                                })
                                                            >
                                                                {title}
                                                            </McButton>
                                                        }.into_any()
                                                    } else {
                                                        view! {
                                                            <div style="padding:10px;background:#161420;color:#6E6A7C;box-shadow:0 0 0 2px #000;text-align:center;">
                                                                "? Fogged Concept"
                                                            </div>
                                                        }.into_any()
                                                    }
                                                }).collect::<Vec<_>>()}
                                            </div>
                                        </div>
                                    }.into_any();
                                }

                                let regions = manifest.regions.clone();
                                let placements = manifest.placements.clone();
                                view! {
                                    <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:12px;">
                                        {regions.into_iter().map(|reg| {
                                            let is_open = free_roam || reg.gate.requires_learned_pct == 0 || unlocked.contains(&reg.id);
                                            let rid = reg.id.clone();
                                            let first_ku = placements.iter().find_map(|p| match p {
                                                Placement::KuCluster { ku_id, .. } => {
                                                    session.kus.get_untracked().get(ku_id).and_then(|k| {
                                                        if k.region_id.as_deref() == Some(rid.as_str()) {
                                                            Some(ku_id.clone())
                                                        } else {
                                                            None
                                                        }
                                                    })
                                                }
                                                _ => None,
                                            });
                                            view! {
                                                <div class="mc-panel" style="padding:12px;display:flex;flex-direction:column;gap:8px;">
                                                    <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
                                                        <strong>{reg.name.clone()}</strong>
                                                        <McChip tone=if is_open { "xp" } else { "amethyst" }>
                                                            {if is_open { "UNLOCKED" } else { "RUNE DOOR (60%)" }}
                                                        </McChip>
                                                    </div>
                                                    <div style="font-size:13px;color:var(--text-muted-on-dark);">
                                                        {reg.signpost_line.unwrap_or_else(|| format!("Biome: {}", reg.biome))}
                                                    </div>
                                                    <div style="display:flex;gap:6px;flex-wrap:wrap;">
                                                        {first_ku.map(|kid| view! {
                                                            <McButton
                                                                variant=McButtonVariant::Amethyst
                                                                on_click=Callback::new(move |_| {
                                                                    let _ = session.set_waypoint_to_ku(&kid);
                                                                    session.map_open.set(false);
                                                                })
                                                            >"🧭 Set Waypoint"</McButton>
                                                        })}
                                                        {is_open.then(|| {
                                                            let rid2 = rid.clone();
                                                            view! {
                                                                <McButton
                                                                    variant=McButtonVariant::Gold
                                                                    on_click=Callback::new(move |_| {
                                                                        session.map_open.set(false);
                                                                        session.open_quiz_chest(rid2.clone());
                                                                    })
                                                                >"📦 Quiz Chest"</McButton>
                                                            }
                                                        })}
                                                    </div>
                                                </div>
                                            }
                                        }).collect::<Vec<_>>()}
                                    </div>
                                }.into_any()
                            }}

                            <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end;">
                                <McButton
                                    variant=McButtonVariant::Stone
                                    on_click=Callback::new(move |_| {
                                        session.map_open.set(false);
                                        session.coverage_board_open.set(true);
                                    })
                                >"📋 Library Coverage Report"</McButton>
                                <McButton
                                    variant=McButtonVariant::Gold
                                    on_click=Callback::new(move |_| {
                                        session.map_open.set(false);
                                        session.guardian_open.set(true);
                                    })
                                >"🗿 Visit Guardian Shrine"</McButton>
                            </div>
                        </div>
                    </div>
                </div>
            })
        }}
    }
}

/// In-world Library Coverage Report Board (`FR-105`, `FR-308`).
#[component]
pub fn CoverageBoardModal() -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let close = Callback::new(move |()| session.coverage_board_open.set(false));

    view! {
        {move || {
            if !session.coverage_board_open.get() {
                return None;
            }
            let manifest = session.manifest.get()?;
            let cov = manifest.coverage.clone();
            let pages = cov.pages_total.unwrap_or(1);
            let banner = cov.banner_text.clone().unwrap_or_else(|| {
                format!(
                    "Covered {}/{} substantive sections across {} pages — 100% full-document guarantee.",
                    cov.covered, cov.sections_total, pages
                )
            });

            Some(view! {
                <div class="mc-scrim" role="dialog" aria-modal="true" aria-labelledby="emc-cov-title">
                    <McSilverPanel style="width:min(620px,92vw);max-height:85vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "The Library · Coverage Report".to_string())
                            title_id="emc-cov-title"
                            icon=TextureLayer::LoreBookshelf
                            bob_icon=false
                            on_close=close
                        />
                        <div class="mc-popup__body">
                            <McSign title="100% Full-Document Guarantee (FR-105)">
                                {banner}
                            </McSign>
                            <div style="margin-top:12px;">
                                <strong>{format!("Excluded non-substantive matter ({}):", cov.exclusions.len())}</strong>
                                {if cov.exclusions.is_empty() {
                                    view! { <p>"None — every page contained substantive study material."</p> }.into_any()
                                } else {
                                    view! {
                                        <ul>
                                            {cov.exclusions.into_iter().map(|ex| view! {
                                                <li>{format!("Pages {}–{}: {:?}", ex.page_span[0], ex.page_span[1], ex.reason)}</li>
                                            }).collect::<Vec<_>>()}
                                        </ul>
                                    }.into_any()
                                }}
                            </div>
                            <div class="mc-popup__disclosure">{AI_DISCLOSURE_TEXT}</div>
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}
    }
}
