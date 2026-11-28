//! Building World Screen (`/build/:doc_id`, `PRD §10.7`, `FR-105`, `FR-305`).
//! Streams authenticated SSE from `GET /api/documents/{id}/events`, displays stage role labels,
//! live Coverage ticker, rotating §10.7 tips, language confirmation sign, and auto-enters `/world/:id`.

use crate::net::sse::stream_authenticated_sse;
use crate::state::AuthStore;
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McPanel, McProgressBar, McProgressVariant, McSign,
};
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use wasm_bindgen_futures::spawn_local;

const LOADING_TIPS: [&str; 6] = [
    "Breaking a glowing ore reveals a concept from your PDF!",
    "Advancements aren't just badges — click them for big-picture insights.",
    "Stuck on hard words? Hit Explain Simpler. No judgment here.",
    "Beacons of Recall bring back concepts right before you'd forget them.",
    "Your pickaxe upgrades when you learn — not when you pay.",
    "The Guardian only asks what your PDF actually taught.",
];

#[component]
pub fn BuildingWorldPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let params = use_params_map();
    let navigate = use_navigate();

    let progress_pct = RwSignal::new(8.0f32);
    let role_label = RwSignal::new("The Reader is opening your parchment…".to_string());
    let coverage_ticker = RwSignal::new("Scanning all pages so nothing is skipped…".to_string());
    let tip_index = RwSignal::new(0usize);
    let ready_world_id = RwSignal::new(Option::<String>::None);
    let seed_display = RwSignal::new(Option::<String>::None);
    let lang_confirm = RwSignal::new(Option::<(String, String)>::None);
    let build_error = RwSignal::new(Option::<(String, String, bool)>::None);

    // Rotate §10.7 tips every 4 seconds (RAII timer dropped on cleanup)
    #[cfg(target_arch = "wasm32")]
    {
        let interval = StoredValue::new_local(Some(gloo_timers::callback::Interval::new(
            4000,
            move || {
                tip_index.update(|i| *i = (*i + 1) % LOADING_TIPS.len());
            },
        )));
        on_cleanup(move || {
            interval.update_value(|opt| {
                opt.take();
            });
        });
    }

    // Stream authenticated SSE events (`ADR-F05`)
    Effect::new(move |_| {
        let doc_id = params.read().get("doc_id").unwrap_or_default();
        if doc_id.is_empty() {
            return;
        }
        let abort_ctrl = web_sys::AbortController::new().ok();
        let signal = abort_ctrl.as_ref().map(|c| c.signal());
        let nav = navigate.clone();

        spawn_local(async move {
            auth.load_runtime_config().await;
            let client = auth.api_client();
            let token = client.token().map(ToString::to_string);
            let url = client.url(&format!("/api/documents/{doc_id}/events"));
            let mut navigated = false;
            let res = stream_authenticated_sse(&url, token.as_deref(), None, signal.as_ref(), |frame| {
                if navigated {
                    return;
                }
                if let Ok(dto) = frame.parse_dto() {
                    match frame.event.as_str() {
                        "stage_progress" => {
                            if let Some(pct) = dto.progress_pct {
                                let _ = progress_pct.try_set(f32::from(pct));
                            }
                            if let Some(lbl) = dto.role_label {
                                let _ = role_label.try_set(lbl);
                            }
                            if let Some(cov) = dto.coverage_ticker {
                                let _ = coverage_ticker.try_set(cov);
                            }
                        }
                        "language_confirmation_required" => {
                            let _ = lang_confirm.try_set(Some((
                                dto.detected_language.unwrap_or_else(|| "non-EN".to_string()),
                                dto.sign_message.unwrap_or_else(|| {
                                    "I can read this, but I currently teach in English — build anyway?".to_string()
                                }),
                            )));
                        }
                        "spawn_ready" => {
                            let _ = progress_pct.try_set(92.0);
                            if let Some(sd) = dto.seed_display {
                                let _ = seed_display.try_set(Some(sd));
                            }
                            if let Some(cb) = dto.coverage_banner {
                                let _ = coverage_ticker.try_set(cb);
                            }
                            if let Some(wid) = dto.world_id {
                                let _ = ready_world_id.try_set(Some(wid));
                            }
                        }
                        "build_complete" => {
                            let _ = progress_pct.try_set(100.0);
                            let _ = role_label.try_set("World forged! Entering The Library…".to_string());
                            if let Some(wid) = dto.world_id {
                                let _ = ready_world_id.try_set(Some(wid.clone()));
                                navigated = true;
                                nav(&format!("/world/{wid}"), Default::default());
                            }
                        }
                        "build_error" => {
                            let _ = build_error.try_set(Some((
                                dto.sign_title.unwrap_or_else(|| "Build Paused".to_string()),
                                dto.sign_body.unwrap_or_else(|| "A pipeline stage failed.".to_string()),
                                dto.retryable.unwrap_or(true),
                            )));
                        }
                        _ => {}
                    }
                }
            })
            .await;

            if !navigated && res.is_err() {
                if let Some(wid) = ready_world_id.try_get_untracked().flatten() {
                    nav(&format!("/world/{wid}"), Default::default());
                }
            }
        });

        on_cleanup(move || {
            if let Some(ctrl) = abort_ctrl {
                ctrl.abort();
            }
        });
    });

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            {move || seed_display.get().map(|s| view! { <McChip tone="gold">{format!("SEED {s}")}</McChip> })}
        </header>

        <main
            style="max-width:780px;margin:40px auto;padding:0 16px;display:flex;flex-direction:column;gap:18px;"
            data-testid="building-world-page"
        >
            <McPanel class="mc-fade-up" style="padding:24px;display:flex;flex-direction:column;gap:16px;">
                <div style="display:flex;align-items:center;gap:14px;">
                    <BlockIcon layer=TextureLayer::KnowledgeOre size_px=44 bob=true />
                    <div class="mc-voxel-loader" aria-hidden="true">
                        <span /><span /><span />
                    </div>
                    <div>
                        <h1 class="mc-px" style="margin:0;font-size:calc(20px * var(--ui-scale));color:var(--gold);">
                            "FORGING YOUR STUDY WORLD"
                        </h1>
                        <div style="color:var(--text-on-dark);margin-top:4px;" data-testid="build-role-label">
                            {move || role_label.get()}
                        </div>
                    </div>
                </div>

                <McProgressBar
                    pct=Signal::derive(move || progress_pct.get())
                    variant=McProgressVariant::Dirt
                    label=Signal::derive(move || format!("{:.0}%", progress_pct.get()))
                />

                <div data-testid="coverage-ticker">
                    <McChip tone="xp">{move || coverage_ticker.get()}</McChip>
                </div>

                <McSign title="💡 Study Tip">
                    {move || LOADING_TIPS[tip_index.get() % LOADING_TIPS.len()]}
                </McSign>

                {move || ready_world_id.get().map(|wid| {
                    let href = format!("/world/{wid}");
                    view! {
                        <a href=href class="mc-btn mc-btn--xp mc-btn--wide" data-testid="enter-world-btn">
                            "▶ Enter The Library Now"
                        </a>
                    }
                })}

                {move || lang_confirm.get().map(|(lang, msg)| {
                    let doc_id = params.read().get("doc_id").unwrap_or_default();
                    view! {
                        <McSign title=format!("Detected Language: {lang}")>
                            <p style="margin:0 0 10px;">{msg}</p>
                            <McButton
                                variant=McButtonVariant::Xp
                                on_click=Callback::new(move |_| {
                                    let d = doc_id.clone();
                                    lang_confirm.set(None);
                                    spawn_local(async move {
                                        let api = auth.api_client();
                                        let _ = api.retry_document(&d, true, false).await;
                                    });
                                })
                            >"Build in English"</McButton>
                        </McSign>
                    }
                })}

                {move || build_error.get().map(|(title, body, retryable)| {
                    let doc_id = params.read().get("doc_id").unwrap_or_default();
                    view! {
                        <McSign title=title error=true role="alert">
                            <p style="margin:0 0 10px;">{body}</p>
                            {retryable.then(|| view! {
                                <McButton
                                    variant=McButtonVariant::Gold
                                    on_click=Callback::new(move |_| {
                                        let d = doc_id.clone();
                                        build_error.set(None);
                                        spawn_local(async move {
                                            let api = auth.api_client();
                                            let _ = api.retry_document(&d, false, false).await;
                                        });
                                    })
                                >"↺ Retry Build"</McButton>
                            })}
                        </McSign>
                    }
                })}
            </McPanel>
        </main>
    }
}
