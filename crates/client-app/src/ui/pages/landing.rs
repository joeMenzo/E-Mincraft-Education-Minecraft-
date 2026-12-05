//! Landing / Upload Screen (`/`, `PRD §10.2`, `FR-101–104`, `FR-107`, `ERP AB-01`).
//! Big dirt-panel dropzone, seeded voxel panorama backdrop, 3-step strip, upload progress + cancel,
//! password prompt modal (never stored), duplicate reopen/rebuild modal, and Minecraft sign errors!

use crate::net::api::UploadParams;
use crate::net::UploadOutcome;
use crate::state::{AuthStore, ThemeStore};
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McIconButton, McProgressBar,
    McProgressVariant, McSign, McSilverPanel,
};
use emc_core::{DuplicateUploadDto, ErrorCode, PlanEntitlementDto, SignErrorEnvelope, WorldTheme};
use emc_engine::{
    global_audio_settings, play_global_sound, set_global_muted, SoundCue, TextureLayer,
    ThemePalette,
};
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;
use wasm_bindgen_futures::spawn_local;

const MAX_PDF_BYTES: f64 = 50.0 * 1024.0 * 1024.0;

#[component]
pub fn LandingPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let theme_store = expect_context::<ThemeStore>();
    let navigate = use_navigate();

    let file_input_ref = NodeRef::<leptos::html::Input>::new();
    let dragging_over = RwSignal::new(false);
    let keep_source = RwSignal::new(true); // FR-107 default ON
    let theme_override = RwSignal::new(Option::<WorldTheme>::None);
    let uploading = RwSignal::new(false);
    let upload_pct = RwSignal::new(0.0f32);
    let sign_error = RwSignal::new(Option::<SignErrorEnvelope>::None);
    let duplicate_info = RwSignal::new(Option::<DuplicateUploadDto>::None);
    let password_prompt_open = RwSignal::new(false);
    let password_input = RwSignal::new(String::new());
    let pending_file = StoredValue::new_local(Option::<web_sys::File>::None);
    let active_abort = StoredValue::new_local(Option::<web_sys::AbortController>::None);
    let muted = RwSignal::new(global_audio_settings().muted);
    let entitlement = RwSignal::new(Option::<PlanEntitlementDto>::None);

    // Ensure guest token and load monthly plan entitlement on landing mount (FR-1001)
    Effect::new(move |_| {
        spawn_local(async move {
            if let Ok(api) = auth.ensure_guest_token().await {
                if let Ok(ent) = api.get_billing_entitlement().await {
                    entitlement.set(Some(ent));
                }
            }
        });
    });

    let nav_upload = navigate.clone();
    let start_upload = move |file: web_sys::File, password: Option<String>| {
        let name = file.name();
        let size = file.size();

        // Client-side pre-flight validation styled as Minecraft signs (FR-101)
        if !name.to_ascii_lowercase().ends_with(".pdf") {
            sign_error.set(Some(SignErrorEnvelope::from_code(
                ErrorCode::CorruptOrInvalidPdf,
                Some(
                    "Only PDF documents (.pdf) can be forged into E-Minecraft study worlds."
                        .to_string(),
                ),
                "en",
                "client-ext",
            )));
            return;
        }
        if size > MAX_PDF_BYTES {
            sign_error.set(Some(SignErrorEnvelope::from_code(
                ErrorCode::DocumentTooLarge,
                None,
                "en",
                "client-size",
            )));
            return;
        }

        pending_file.set_value(Some(file.clone()));
        sign_error.set(None);
        duplicate_info.set(None);
        uploading.set(true);
        upload_pct.set(22.0);

        let abort_ctrl = web_sys::AbortController::new().ok();
        let signal = abort_ctrl.as_ref().map(|c| c.signal());
        active_abort.set_value(abort_ctrl);

        let params = UploadParams {
            password,
            keep_source: keep_source.get_untracked(),
            theme_override: theme_override.get_untracked(),
            force_english_teach: false,
        };
        let nav = nav_upload.clone();

        spawn_local(async move {
            let api = match auth.ensure_guest_token().await {
                Ok(c) => c,
                Err(err) => {
                    uploading.set(false);
                    sign_error.set(Some(err.to_sign_envelope()));
                    return;
                }
            };
            upload_pct.set(60.0);
            match api.upload_document(&file, &params, signal.as_ref()).await {
                Ok(UploadOutcome::Accepted(acc)) => {
                    upload_pct.set(100.0);
                    uploading.set(false);
                    password_prompt_open.set(false);
                    password_input.set(String::new()); // Never retain password in memory
                    let _ = play_global_sound(&SoundCue::OreReveal);
                    nav(&format!("/build/{}", acc.document_id), Default::default());
                }
                Ok(UploadOutcome::Duplicate(dup)) => {
                    uploading.set(false);
                    duplicate_info.set(Some(dup));
                }
                Err(err) => {
                    uploading.set(false);
                    let env = err.to_sign_envelope();
                    if env.error.code == "PASSWORD_REQUIRED"
                        || env.error.code == "INVALID_PDF_PASSWORD"
                    {
                        password_prompt_open.set(true);
                    }
                    sign_error.set(Some(env));
                }
            }
        });
    };

    let upload_for_change = start_upload.clone();
    let upload_for_drop = start_upload.clone();
    let upload_for_pw = start_upload.clone();
    let nav_dup = navigate.clone();

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <A href="/pricing" attr:class="mc-btn mc-btn--gold">"💎 Plans"</A>
            <A href="/library" attr:class="mc-btn">"📚 World Library"</A>
            <A href="/account" attr:class="mc-btn mc-btn--amethyst">
                {move || format!("👤 {}", auth.account_label())}
            </A>
            <A href="/dev/design-tokens" attr:class="mc-btn">"🎨 Gallery"</A>
            <McIconButton
                aria_label="Toggle master mute"
                pressed=Signal::derive(move || !muted.get())
                on_click=Callback::new(move |_| {
                    let next = !muted.get_untracked();
                    muted.set(next);
                    set_global_muted(next);
                })
            >
                {move || if muted.get() { "🔇" } else { "🔊" }}
            </McIconButton>
        </header>

        <main style="max-width:1040px;margin:0 auto;padding:24px 16px 64px;display:flex;flex-direction:column;gap:22px;">
            // Hero Banner with Voxel Horizon Backdrop (PRD §10.2)
            <section
                class="mc-panel mc-fade-up"
                style="padding:24px;background:linear-gradient(180deg,var(--surface),var(--bg2));position:relative;overflow:hidden;"
            >
                <div style="display:flex;flex-wrap:wrap;gap:12px;align-items:center;margin-bottom:14px;">
                    <McChip tone="xp">"100% FULL-DOCUMENT GUARANTEE"</McChip>
                    <McChip tone="gold">
                        <span>"ENGLISH & "</span>
                        <span dir="rtl" lang="ar" class="mc-ar-inline">"العربية"</span>
                        <span>" SUPPORTED"</span>
                    </McChip>
                    <McChip tone="amethyst">"AI SUMMARIES & QUIZZES"</McChip>
                </div>
                <div style="display:flex;flex-wrap:wrap;gap:16px;align-items:center;margin-bottom:14px;">
                    <img
                        src="/logo.svg"
                        alt="E-Minecraft Logo"
                        width="72"
                        height="72"
                        style="display:block;width:72px;height:72px;flex:0 0 72px;box-shadow:0 0 0 2px #000, 0 8px 24px rgba(127,239,63,0.18);"
                    />
                    <div style="flex:1 1 260px;">
                        <h1 class="mc-px" style="margin:0 0 8px;font-size:calc(24px * var(--ui-scale));color:#FFFFFF;">
                            "MINE KNOWLEDGE. CRAFT UNDERSTANDING."
                        </h1>
                        <p style="margin:0;max-width:760px;color:var(--text-on-dark);font-size:calc(17px * var(--ui-scale));">
                            "Upload any English or Arabic PDF — an AI reads every page, crafts clear explanations & smart quizzes in your document's language, and builds a playable 3D voxel world."
                        </p>
                    </div>
                </div>

                // 3-Step Strip (PRD §10.2)
                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:12px;">
                    <div class="mc-panel--dark mc-fade-up mc-stagger-1 mc-card-hover" style="padding:12px;display:flex;gap:10px;align-items:center;">
                        <BlockIcon layer=TextureLayer::LoreBookshelf size_px=36 bob=true />
                        <div>
                            <div class="mc-px" style="color:var(--gold);">"1. UPLOAD PDF"</div>
                            <div style="font-size:13px;color:var(--text-muted-on-dark);">"English or Arabic · ≤50 MB"</div>
                        </div>
                    </div>
                    <div class="mc-panel--dark mc-fade-up mc-stagger-2 mc-card-hover" style="padding:12px;display:flex;gap:10px;align-items:center;">
                        <BlockIcon layer=TextureLayer::InsightCrystal size_px=36 bob=true />
                        <div>
                            <div class="mc-px" style="color:var(--diamond-cyan);">"2. AI SUMMARIZES"</div>
                            <div style="font-size:13px;color:var(--text-muted-on-dark);">"Quiz every 1–3 pages"</div>
                        </div>
                    </div>
                    <div class="mc-panel--dark mc-fade-up mc-stagger-3 mc-card-hover" style="padding:12px;display:flex;gap:10px;align-items:center;">
                        <BlockIcon layer=TextureLayer::KnowledgeOre size_px=36 bob=true />
                        <div>
                            <div class="mc-px" style="color:var(--xp-green);">"3. MINE & LEARN"</div>
                            <div style="font-size:13px;color:var(--text-muted-on-dark);">"Explanations, flash cards & quizzes"</div>
                        </div>
                    </div>
                </div>
            </section>

            // Big Dirt-Panel Dropzone (PRD §10.2, FR-101, FR-102, FR-107)
            <section
                class="mc-sign mc-fade-up mc-stagger-2 mc-dropzone-pulse"
                data-testid="upload-dropzone"
                style=move || format!(
                    "padding:28px 20px;text-align:center;outline:{};",
                    if dragging_over.get() { "4px dashed #7FEF3F" } else { "none" }
                )
                on:dragover=move |ev: web_sys::DragEvent| {
                    ev.prevent_default();
                    dragging_over.set(true);
                }
                on:dragleave=move |_| dragging_over.set(false)
                on:drop=move |ev: web_sys::DragEvent| {
                    ev.prevent_default();
                    dragging_over.set(false);
                    if let Some(file) = ev.data_transfer().and_then(|dt| dt.files()).and_then(|fl| fl.get(0)) {
                        upload_for_drop(file, None);
                    }
                }
            >
                <div style="display:flex;justify-content:center;margin-bottom:10px;">
                    <BlockIcon layer=TextureLayer::GrassSide size_px=52 bob=true />
                </div>
                <h2 class="mc-px" style="margin:0 0 8px;font-size:calc(20px * var(--ui-scale));color:#FFFFFF;">
                    "DROP YOUR PDF PARCHMENT HERE"
                </h2>
                <p style="margin:0 0 16px;color:#FFF6E4;">
                    "Drag & drop any textbook, lecture slides, or study guide (.pdf, ≤50 MB, ≤300 pages)"
                </p>

                {move || {
                    entitlement.get().map(|ent| {
                        view! {
                            <div style="display:inline-flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:10px;margin:0 auto 14px;padding:8px 12px;background:rgba(0,0,0,0.35);box-shadow:0 0 0 2px #000;">
                                <span style="font-size:14px;color:#FFF6E4;">
                                    {format!(
                                        "{} Plan ({}) · {}/{} PDF uploads used this month",
                                        ent.plan_name,
                                        ent.price_display,
                                        ent.uploads_used_this_month,
                                        ent.effective_monthly_pdf_limit
                                    )}
                                </span>
                                <A href="/pricing" attr:class="mc-btn mc-btn--gold" attr:style="padding:4px 10px;font-size:13px;">
                                    "Manage Plan"
                                </A>
                            </div>
                        }
                    })
                }}

                <input
                    node_ref=file_input_ref
                    type="file"
                    accept=".pdf,application/pdf"
                    id="pdf-file-input"
                    data-testid="pdf-file-input"
                    style="position:absolute;width:1px;height:1px;opacity:0;pointer-events:none;"
                    on:change=move |_| {
                        if let Some(input) = file_input_ref.get() {
                            if let Some(file) = input.files().and_then(|fl| fl.get(0)) {
                                upload_for_change(file, None);
                            }
                        }
                    }
                />

                <div style="display:flex;flex-wrap:wrap;justify-content:center;gap:12px;align-items:center;">
                    <McButton
                        variant=McButtonVariant::Xp
                        id="choose-pdf-btn"
                        disabled=Signal::derive(move || uploading.get())
                        on_click=Callback::new(move |_| {
                            if let Some(input) = file_input_ref.get() {
                                input.click();
                            }
                        })
                    >
                        "📄 Choose PDF File"
                    </McButton>

                    <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;background:rgba(0,0,0,0.35);padding:8px 12px;box-shadow:0 0 0 2px #000;">
                        <input
                            type="checkbox"
                            prop:checked=move || keep_source.get()
                            on:change=move |ev| keep_source.set(event_target_checked(&ev))
                        />
                        <span>"Keep source for rebuilds (FR-107)"</span>
                    </label>

                    <select
                        class="mc-select"
                        style="width:220px;"
                        aria-label="Optional theme override"
                        on:change=move |ev| {
                            let val = event_target_value(&ev);
                            if val == "auto" {
                                theme_override.set(None);
                            } else {
                                let th = ThemePalette::parse_theme_str(&val);
                                theme_override.set(Some(th));
                                theme_store.theme.set(th);
                            }
                        }
                    >
                        <option value="auto">"Theme: Auto-detect from PDF"</option>
                        {ThemePalette::ALL.iter().map(|p| {
                            view! { <option value=p.data_theme_attr>{p.label}</option> }
                        }).collect::<Vec<_>>()}
                    </select>
                </div>

                // Upload Progress Bar + Animated Voxel Loader + Cancel (FR-102)
                {move || {
                    if uploading.get() {
                        Some(view! {
                            <div class="mc-fade-up" style="max-width:480px;margin:18px auto 0;display:flex;flex-direction:column;gap:10px;align-items:center;" data-testid="upload-progress">
                                <div class="mc-voxel-loader" aria-hidden="true">
                                    <span /><span /><span />
                                </div>
                                <div style="width:100%;">
                                    <McProgressBar
                                        pct=Signal::derive(move || upload_pct.get())
                                        variant=McProgressVariant::Xp
                                        label=Signal::derive(|| "AI is reading your PDF & building quizzes…".to_string())
                                    />
                                </div>
                                <McButton
                                    variant=McButtonVariant::Danger
                                    on_click=Callback::new(move |_| {
                                        active_abort.with_value(|opt| {
                                            if let Some(ctrl) = opt {
                                                ctrl.abort();
                                            }
                                        });
                                        uploading.set(false);
                                    })
                                >
                                    "Cancel Upload"
                                </McButton>
                            </div>
                        })
                    } else {
                        None
                    }
                }}
            </section>

            // Minecraft Sign Validation / Server Error Banner (FR-101, §13)
            {move || {
                sign_error.get().map(|env| {
                    let is_plan_limit = env.error.code == "PLAN_UPLOAD_LIMIT_REACHED";
                    view! {
                        <div data-testid="upload-error-sign">
                            <McSign title=env.error.sign_title error=true role="alert">
                                <p style="margin:0 0 8px;">{env.error.sign_body}</p>
                                <div style="display:flex;gap:8px;flex-wrap:wrap;">
                                    {is_plan_limit.then(|| view! {
                                        <A href="/pricing" attr:class="mc-btn mc-btn--gold">
                                            "💎 Upgrade Monthly Plan"
                                        </A>
                                    })}
                                    <McButton on_click=Callback::new(move |_| sign_error.set(None))>
                                        "Dismiss"
                                    </McButton>
                                </div>
                            </McSign>
                        </div>
                    }
                })
            }}
        </main>

        // Password-Protected PDF Modal (FR-104: never stored!)
        {move || {
            if !password_prompt_open.get() {
                return None;
            }
            let retry_pw = upload_for_pw.clone();
            Some(view! {
                <div class="mc-scrim" role="dialog" aria-modal="true" aria-labelledby="pw-title" data-testid="password-modal">
                    <McSilverPanel style="width:min(460px,92vw);">
                        <McDirtHeader
                            title=Signal::derive(|| "Locked Tome — Enter Password".to_string())
                            title_id="pw-title"
                            icon=TextureLayer::RuneDoor
                            on_close=Callback::new(move |()| {
                                password_prompt_open.set(false);
                                password_input.set(String::new());
                            })
                        />
                        <div class="mc-popup__body" style="display:flex;flex-direction:column;gap:12px;">
                            <p style="margin:0;">
                                "This PDF is password-protected. Your password is used in memory only and never stored."
                            </p>
                            <input
                                type="password"
                                class="mc-input"
                                placeholder="PDF password"
                                prop:value=move || password_input.get()
                                on:input=move |ev| password_input.set(event_target_value(&ev))
                            />
                            <McButton
                                variant=McButtonVariant::Xp
                                wide=true
                                on_click=Callback::new(move |_| {
                                    let pw = password_input.get_untracked();
                                    let file_opt = pending_file.with_value(|f| f.clone());
                                    if let Some(f) = file_opt {
                                        retry_pw(f, Some(pw));
                                    }
                                })
                            >
                                "Unlock & Build World"
                            </McButton>
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}

        // Duplicate PDF Choice Modal (FR-102: Reopen or Rebuild)
        {move || {
            let dup = duplicate_info.get()?;
            let existing_world = dup.existing_world_id.clone();
            let existing_doc = dup.existing_document_id.clone();
            let nav_reopen = nav_dup.clone();
            let nav_rebuild = nav_dup.clone();
            Some(view! {
                <div class="mc-scrim" role="dialog" aria-modal="true" aria-labelledby="dup-title" data-testid="duplicate-modal">
                    <McSilverPanel style="width:min(500px,92vw);">
                        <McDirtHeader
                            title=Signal::derive(|| "World Already Built!".to_string())
                            title_id="dup-title"
                            icon=TextureLayer::QuizChest
                            on_close=Callback::new(move |()| duplicate_info.set(None))
                        />
                        <div class="mc-popup__body" style="display:flex;flex-direction:column;gap:12px;">
                            <McSign title="Duplicate Parchment Detected (FR-102)">
                                "You already forged a study world from this exact PDF. Same seed = identical deterministic layout!"
                            </McSign>
                            <div style="display:flex;gap:8px;flex-wrap:wrap;">
                                <McButton
                                    variant=McButtonVariant::Xp
                                    on_click=Callback::new(move |_| {
                                        duplicate_info.set(None);
                                        nav_reopen(&format!("/world/{existing_world}"), Default::default());
                                    })
                                >
                                    "▶ Reopen Existing World"
                                </McButton>
                                <McButton
                                    variant=McButtonVariant::Gold
                                    on_click=Callback::new(move |_| {
                                        let did = existing_doc.clone();
                                        let nav = nav_rebuild.clone();
                                        duplicate_info.set(None);
                                        spawn_local(async move {
                                            let api = auth.api_client();
                                            if let Ok(acc) = api.retry_document(&did, false, true).await {
                                                nav(&format!("/build/{}", acc.document_id), Default::default());
                                            }
                                        });
                                    })
                                >
                                    "↺ Rebuild World"
                                </McButton>
                            </div>
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}
    }
}
