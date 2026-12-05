//! World Library Shelf (`/library`, `PRD §10.2`, `FR-1003`, `FR-107`).
//! Bookshelf of book-spine world cards with Reopen, Rebuild, Rename, Delete (+ Undo Toast!).

use crate::state::AuthStore;
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McPanel, McProgressBar, McProgressVariant, McSign,
};
use emc_core::{PatchWorldRequest, WorldCardDto};
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn WorldLibraryPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let navigate = use_navigate();

    let worlds = RwSignal::new(Vec::<WorldCardDto>::new());
    let loading = RwSignal::new(true);
    let rename_target = RwSignal::new(Option::<(String, String)>::None);
    let undo_doc = RwSignal::new(Option::<(String, String)>::None);
    let notice = RwSignal::new(Option::<String>::None);

    let fetch_list = move || {
        loading.set(true);
        spawn_local(async move {
            if let Ok(api) = auth.ensure_guest_token().await {
                if let Ok(list) = api.list_worlds().await {
                    worlds.set(list);
                }
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        fetch_list();
    });

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <A href="/pricing" attr:class="mc-btn mc-btn--gold">"💎 Plans"</A>
            <A href="/" attr:class="mc-btn mc-btn--xp">"⬆ Upload PDF"</A>
            <A href="/account" attr:class="mc-btn mc-btn--amethyst">
                {move || format!("👤 {}", auth.account_label())}
            </A>
        </header>

        <main style="max-width:1080px;margin:0 auto;padding:24px 16px 64px;display:flex;flex-direction:column;gap:18px;" data-testid="world-library-page">
            <div style="display:flex;flex-wrap:wrap;align-items:center;gap:12px;">
                <BlockIcon layer=TextureLayer::LoreBookshelf size_px=40 />
                <h1 class="mc-px" style="margin:0;font-size:calc(22px * var(--ui-scale));color:var(--gold);">
                    "WORLD LIBRARY SHELF"
                </h1>
            </div>

            // Undo Delete Toast Banner (FR-1003)
            {move || undo_doc.get().map(|(doc_id, title)| {
                let reload = fetch_list;
                view! {
                    <McSign title=format!("Deleted '{title}' (30-day undo window)")>
                        <div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap;">
                            <span>"Removed from your shelf. Changed your mind?"</span>
                            <McButton
                                variant=McButtonVariant::Gold
                                on_click=Callback::new(move |_| {
                                    let d = doc_id.clone();
                                    undo_doc.set(None);
                                    spawn_local(async move {
                                        let api = auth.api_client();
                                        if api.restore_document(&d).await.is_ok() {
                                            reload();
                                        }
                                    });
                                })
                            >"↺ Undo Delete"</McButton>
                        </div>
                    </McSign>
                }
            })}

            {move || notice.get().map(|n| view! { <McSign title="Library">{n}</McSign> })}

            {move || {
                if loading.get() {
                    return view! {
                        <div class="mc-glyph-skeleton">
                            <div class="mc-glyph-bar">"◈ ❖ ⟐ ⬡ ◈"</div>
                        </div>
                    }.into_any();
                }
                let list = worlds.get();
                if list.is_empty() {
                    return view! {
                        <McPanel style="padding:24px;text-align:center;">
                            <p style="margin-top:0;">"Your library shelf is empty. Upload any PDF to forge your first playable study world!"</p>
                            <A href="/" attr:class="mc-btn mc-btn--xp">"📄 Upload Your First PDF"</A>
                        </McPanel>
                    }.into_any();
                }

                view! {
                    <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(290px,1fr));gap:14px;">
                        {list.into_iter().map(|card| {
                            let wid = card.world_id.clone();
                            let did = card.document_id.clone();
                            let did_del = card.document_id.clone();
                            let title = card.title.clone();
                            let title_ren = card.title.clone();
                            let title_del = card.title.clone();
                            let nav_reopen = navigate.clone();
                            let nav_rebuild = navigate.clone();
                            let reload_del = fetch_list;
                            let wid_ren = card.world_id.clone();

                            view! {
                                <McPanel class="mc-fade-up mc-card-hover" style="padding:14px;display:flex;flex-direction:column;gap:10px;border-left:8px solid var(--dirt-brown);">
                                    <div style="display:flex;align-items:center;gap:10px;">
                                        <BlockIcon layer=TextureLayer::GrassSide size_px=34 />
                                        <div style="min-width:0;flex:1;">
                                            {
                                                let rtl_title = crate::ui::primitives::contains_arabic(&title);
                                                view! {
                                                    <div
                                                        class=if rtl_title { "mc-px mc-rtl" } else { "mc-px" }
                                                        dir=if rtl_title { "rtl" } else { "ltr" }
                                                        lang=if rtl_title { "ar" } else { "en" }
                                                        style="color:var(--gold);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;"
                                                    >
                                                        {title}
                                                    </div>
                                                }
                                            }
                                            <div style="font-size:13px;color:var(--text-muted-on-dark);">
                                                {format!("Seed {} · {}", card.seed_display, card.theme)}
                                            </div>
                                        </div>
                                    </div>

                                    <div style="display:flex;gap:6px;flex-wrap:wrap;">
                                        <McChip tone="xp">{format!("Coverage {}%", card.coverage_pct)}</McChip>
                                        <McChip tone="gold">{format!("Mastery {}%", card.mastery_pct)}</McChip>
                                    </div>

                                    <McProgressBar
                                        pct=Signal::derive(move || f32::from(card.mastery_pct))
                                        variant=McProgressVariant::Xp
                                    />

                                    <div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:auto;">
                                        <McButton
                                            variant=McButtonVariant::Xp
                                            on_click=Callback::new(move |_| {
                                                nav_reopen(&format!("/world/{wid}"), Default::default());
                                            })
                                        >"▶ Reopen"</McButton>
                                        {card.source_available.then(|| view! {
                                            <McButton
                                                variant=McButtonVariant::Gold
                                                on_click=Callback::new(move |_| {
                                                    let d = did.clone();
                                                    let nav = nav_rebuild.clone();
                                                    spawn_local(async move {
                                                        let api = auth.api_client();
                                                        if let Ok(acc) = api.retry_document(&d, false, true).await {
                                                            nav(&format!("/build/{}", acc.document_id), Default::default());
                                                        }
                                                    });
                                                })
                                            >"↺ Rebuild"</McButton>
                                        })}
                                        <McButton
                                            on_click=Callback::new(move |_| {
                                                rename_target.set(Some((wid_ren.clone(), title_ren.clone())));
                                            })
                                        >"✎ Rename"</McButton>
                                        <McButton
                                            variant=McButtonVariant::Danger
                                            on_click=Callback::new(move |_| {
                                                let d = did_del.clone();
                                                let t = title_del.clone();
                                                spawn_local(async move {
                                                    let api = auth.api_client();
                                                    if api.delete_document(&d, true).await.is_ok() {
                                                        undo_doc.set(Some((d, t)));
                                                        reload_del();
                                                    }
                                                });
                                            })
                                        >"🗑 Delete"</McButton>
                                    </div>
                                </McPanel>
                            }
                        }).collect::<Vec<_>>()}
                    </div>
                }.into_any()
            }}

            // Inline Rename Bar
            {move || rename_target.get().map(|(wid, cur_name)| {
                let draft = RwSignal::new(cur_name);
                let reload = fetch_list;
                view! {
                    <McPanel style="padding:14px;display:flex;gap:10px;align-items:center;flex-wrap:wrap;">
                        <strong>"Rename World:"</strong>
                        <input
                            type="text"
                            class="mc-input"
                            style="flex:1 1 220px;"
                            prop:value=move || draft.get()
                            on:input=move |ev| draft.set(event_target_value(&ev))
                        />
                        <McButton
                            variant=McButtonVariant::Xp
                            on_click=Callback::new(move |_| {
                                let w = wid.clone();
                                let new_title = draft.get_untracked();
                                rename_target.set(None);
                                spawn_local(async move {
                                    let api = auth.api_client();
                                    if api.patch_world(&w, &PatchWorldRequest {
                                        title: Some(new_title),
                                        theme: None,
                                        reroll_decoration: None,
                                    }).await.is_ok() {
                                        notice.set(Some("World renamed!".to_string()));
                                        reload();
                                    }
                                });
                            })
                        >"Save Name"</McButton>
                        <McButton on_click=Callback::new(move |_| rename_target.set(None))>"Cancel"</McButton>
                    </McPanel>
                }
            })}
        </main>
    }
}
