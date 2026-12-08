//! Codex Modal (`C` key, `FR-901`, `FR-503`).
//! Inventory-style Silver book of all discovered KUs with search, state/region filters,
//! chapter mastery % headers, mastery bars, and click-to-reopen restoring `last_active_tab`.

use crate::state::WorldSessionStore;
use crate::ui::focus::{focus_first_in_container, trap_tab_in_container};
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McProgressBar, McProgressVariant,
    McSilverPanel,
};
use emc_core::{KnowledgeUnitDto, KuState};
use emc_engine::TextureLayer;
use leptos::prelude::*;

#[component]
pub fn CodexModal() -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let search = RwSignal::new(String::new());
    let state_filter = RwSignal::new("all".to_string());
    let region_filter = RwSignal::new("all".to_string());

    Effect::new(move |_| {
        if session.codex_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let close = Callback::new(move |()| {
        session.codex_open.set(false);
    });

    view! {
        {move || {
            if !session.codex_open.get() {
                return None;
            }
            let manifest = session.manifest.get();
            let prog = session.progress.get();
            let all_kus = session.kus.get();
            let q = search.get().trim().to_ascii_lowercase();
            let sf = state_filter.get();
            let rf = region_filter.get();

            let regions = manifest.as_ref().map(|m| m.regions.clone()).unwrap_or_default();

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-codex-title"
                    data-testid="codex-modal"
                    node_ref=modal_ref
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        } else if let Some(el) = modal_ref.get() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <McSilverPanel style="width:min(920px,94vw);max-height:88vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "Knowledge Codex".to_string())
                            title_id="emc-codex-title"
                            icon=TextureLayer::LoreBookshelf
                            bob_icon=false
                            on_close=close
                        />

                        // Search & Filter Bar
                        <div style="display:flex;flex-wrap:wrap;gap:8px;padding:12px 14px;background:#B4B4B4;border-bottom:2px solid #000;align-items:center;">
                            <input
                                type="search"
                                class="mc-input"
                                style="flex:1 1 220px;"
                                placeholder="Search discovered concepts…"
                                aria-label="Search Codex"
                                data-testid="codex-search"
                                prop:value=move || search.get()
                                on:input=move |ev| search.set(event_target_value(&ev))
                            />
                            <select
                                class="mc-select"
                                style="width:170px;"
                                aria-label="Filter by mastery state"
                                data-testid="codex-state-filter"
                                on:change=move |ev| state_filter.set(event_target_value(&ev))
                            >
                                <option value="all" selected=move || state_filter.get() == "all">"All States"</option>
                                <option value="discovered" selected=move || state_filter.get() == "discovered">"Discovered"</option>
                                <option value="learned" selected=move || state_filter.get() == "learned">"Learned"</option>
                                <option value="mastered" selected=move || state_filter.get() == "mastered">"Mastered"</option>
                            </select>
                            <select
                                class="mc-select"
                                style="width:190px;"
                                aria-label="Filter by region"
                                on:change=move |ev| region_filter.set(event_target_value(&ev))
                            >
                                <option value="all">"All Chapters"</option>
                                {regions.iter().map(|r| {
                                    let rid = r.id.clone();
                                    let rname = r.name.clone();
                                    view! { <option value=rid>{rname}</option> }
                                }).collect::<Vec<_>>()}
                            </select>
                        </div>

                        // Chapter Groups & Discovered Cards
                        <div style="flex:1;overflow-y:auto;padding:14px;display:flex;flex-direction:column;gap:16px;">
                            {regions.into_iter().filter(|r| rf == "all" || rf == r.id).map(|reg| {
                                let rid = reg.id.clone();
                                let reg_kus: Vec<&KnowledgeUnitDto> = all_kus
                                    .values()
                                    .filter(|k| k.region_id.as_deref().unwrap_or("r1") == rid.as_str())
                                    .collect();
                                let total_in_reg = reg_kus.len().max(1);
                                let learned_in_reg = reg_kus
                                    .iter()
                                    .filter(|k| {
                                        prog.as_ref()
                                            .and_then(|p| p.ku_states.get(&k.id))
                                            .map(|r| r.state.is_learned_or_mastered())
                                            .unwrap_or(false)
                                    })
                                    .count();
                                let pct = (learned_in_reg as f32 / total_in_reg as f32) * 100.0;

                                let matching_cards: Vec<(KnowledgeUnitDto, KuState)> = reg_kus
                                    .into_iter()
                                    .filter_map(|k| {
                                        let rec = prog.as_ref()?.ku_states.get(&k.id)?;
                                        let st = rec.state;
                                        let st_ok = match sf.as_str() {
                                            "discovered" => st == KuState::Discovered,
                                            "learned" => st == KuState::Learned,
                                            "mastered" => st == KuState::Mastered,
                                            _ => true,
                                        };
                                        let q_ok = q.is_empty()
                                            || k.title.to_ascii_lowercase().contains(&q)
                                            || k.analogy.to_ascii_lowercase().contains(&q)
                                            || k.example.to_ascii_lowercase().contains(&q);
                                        if st_ok && q_ok {
                                            Some((k.clone(), st))
                                        } else {
                                            None
                                        }
                                    })
                                    .collect();

                                view! {
                                    <section style="background:rgba(0,0,0,0.06);padding:12px;box-shadow:0 0 0 2px #000;">
                                        <div style="display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin-bottom:10px;">
                                            {
                                                let rtl_reg = crate::ui::primitives::contains_arabic(&reg.name);
                                                view! {
                                                    <h3
                                                        class=if rtl_reg { "mc-px mc-rtl" } else { "mc-px" }
                                                        dir=if rtl_reg { "rtl" } else { "ltr" }
                                                        lang=if rtl_reg { "ar" } else { "en" }
                                                        style="margin:0;color:#20202A;text-shadow:none;"
                                                    >
                                                        {format!("{} — {:.0}% ({}/{})", reg.name, pct, learned_in_reg, total_in_reg)}
                                                    </h3>
                                                }
                                            }
                                            <div style="width:180px;margin-left:auto;">
                                                <McProgressBar
                                                    pct=Signal::derive(move || pct)
                                                    variant=McProgressVariant::Xp
                                                />
                                            </div>
                                        </div>

                                        {if matching_cards.is_empty() {
                                            view! {
                                                <p style="margin:4px 0;color:var(--text-secondary-on-silver);">
                                                    "Break glowing Knowledge Ores in this chapter to fill your Codex."
                                                </p>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:10px;">
                                                    {matching_cards.into_iter().map(|(ku, st)| {
                                                        let kid = ku.id.clone();
                                                        let test_id = format!("codex-card-{kid}");
                                                        let icon = if ku.is_advanced {
                                                            TextureLayer::InsightCrystal
                                                        } else {
                                                            TextureLayer::KnowledgeOre
                                                        };
                                                        let (st_label, tone, bar_pct) = match st {
                                                            KuState::Discovered => ("DISCOVERED", "red", 33.0f32),
                                                            KuState::Learned => ("LEARNED", "xp", 66.0f32),
                                                            KuState::Mastered => ("MASTERED ★", "gold", 100.0f32),
                                                        };
                                                        view! {
                                                            <div
                                                                class="mc-panel--dark"
                                                                style="padding:10px;display:flex;flex-direction:column;gap:8px;"
                                                                data-testid=test_id
                                                            >
                                                                <div style="display:flex;align-items:center;gap:8px;">
                                                                    <BlockIcon layer=icon size_px=28 />
                                                                    {
                                                                        let rtl_ku = crate::ui::primitives::contains_arabic(&ku.title);
                                                                        view! {
                                                                            <div
                                                                                class=if rtl_ku { "mc-rtl" } else { "" }
                                                                                dir=if rtl_ku { "rtl" } else { "ltr" }
                                                                                lang=if rtl_ku { "ar" } else { "en" }
                                                                                style="font-weight:700;flex:1;"
                                                                            >
                                                                                {ku.title.clone()}
                                                                            </div>
                                                                        }
                                                                    }
                                                                </div>
                                                                <div style="display:flex;gap:6px;flex-wrap:wrap;">
                                                                    <McChip tone=tone>{st_label}</McChip>
                                                                    <McChip>{format!("pp. {}–{}", ku.page_span[0], ku.page_span[1])}</McChip>
                                                                </div>
                                                                <McProgressBar
                                                                    pct=Signal::derive(move || bar_pct)
                                                                    variant=McProgressVariant::Xp
                                                                />
                                                                <McButton
                                                                    variant=McButtonVariant::Stone
                                                                    wide=true
                                                                    on_click=Callback::new(move |_| {
                                                                        // FR-503: Reopen restores per-KU last_active_tab automatically!
                                                                        session.open_ku_popup(kid.clone(), icon, None, None);
                                                                    })
                                                                >
                                                                    "Open Concept"
                                                                </McButton>
                                                            </div>
                                                        }
                                                    }).collect::<Vec<_>>()}
                                                </div>
                                            }.into_any()
                                        }}
                                    </section>
                                }
                            }).collect::<Vec<_>>()}
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}
    }
}
