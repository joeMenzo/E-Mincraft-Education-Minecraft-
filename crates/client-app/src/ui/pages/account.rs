//! Account Authentication & Profile Screen (`/account`, `/signin`, `/signup`).
//! Provides Sign In, Sign Up, Sign Out, and 2-step Password Reset with client-side validation,
//! clear Minecraft sign errors, and account-scoped plan & library overview.

use crate::state::AuthStore;
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McPanel, McProgressBar, McProgressVariant, McSign,
};
use emc_core::{
    AuthPasswordResetConfirmRequest, AuthSignInRequest, AuthSignUpRequest, PlanEntitlementDto,
};
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_location;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthTab {
    SignIn,
    SignUp,
    ResetPassword,
}

fn validate_email_format(raw: &str) -> Result<String, String> {
    let email = raw.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(
            "Please enter a valid email address (for example: you@example.com).".to_string(),
        );
    };
    if local.is_empty()
        || domain.len() < 3
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || email.contains(' ')
    {
        return Err(
            "Please enter a valid email address (for example: you@example.com).".to_string(),
        );
    }
    Ok(email)
}

#[component]
pub fn AccountPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let location = use_location();

    let initial_tab = if location.pathname.get_untracked().contains("signup") {
        AuthTab::SignUp
    } else {
        AuthTab::SignIn
    };
    let active_tab = RwSignal::new(initial_tab);

    // Sign In fields
    let signin_email = RwSignal::new(String::new());
    let signin_password = RwSignal::new(String::new());

    // Sign Up fields
    let signup_name = RwSignal::new(String::new());
    let signup_email = RwSignal::new(String::new());
    let signup_password = RwSignal::new(String::new());
    let signup_confirm = RwSignal::new(String::new());
    let keep_guest_worlds = RwSignal::new(true);

    // Password Reset fields
    let reset_email = RwSignal::new(String::new());
    let reset_code = RwSignal::new(String::new());
    let reset_new_password = RwSignal::new(String::new());
    let reset_confirm_password = RwSignal::new(String::new());
    let reset_step_requested = RwSignal::new(false);
    let reset_preview_code = RwSignal::new(Option::<String>::None);

    // Feedback & account overview state
    let busy = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);
    let success_msg = RwSignal::new(Option::<String>::None);
    let entitlement = RwSignal::new(Option::<PlanEntitlementDto>::None);

    let refresh_entitlement = move || {
        spawn_local(async move {
            if let Ok(api) = auth.ensure_guest_token().await {
                if let Ok(ent) = api.get_billing_entitlement().await {
                    entitlement.set(Some(ent));
                }
            }
        });
    };

    Effect::new(move |_| {
        let _ = auth.token.get();
        refresh_entitlement();
    });

    let on_signin = move || {
        error_msg.set(None);
        success_msg.set(None);
        let email = match validate_email_format(&signin_email.get_untracked()) {
            Ok(e) => e,
            Err(err) => {
                error_msg.set(Some(err));
                return;
            }
        };
        let password = signin_password.get_untracked();
        if password.is_empty() {
            error_msg.set(Some("Please enter your password.".to_string()));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            auth.load_runtime_config().await;
            let api = auth.api_client();
            let req = AuthSignInRequest { email, password };
            match api.auth_signin(&req).await {
                Ok(tok) => {
                    auth.set_token(tok);
                    signin_password.set(String::new());
                    success_msg.set(Some(
                        "Signed in! Your worlds and plan are loaded.".to_string(),
                    ));
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            busy.set(false);
        });
    };

    let on_signup = move || {
        error_msg.set(None);
        success_msg.set(None);
        let email = match validate_email_format(&signup_email.get_untracked()) {
            Ok(e) => e,
            Err(err) => {
                error_msg.set(Some(err));
                return;
            }
        };
        let password = signup_password.get_untracked();
        let confirm = signup_confirm.get_untracked();
        if password.len() < 8 {
            error_msg.set(Some(
                "Password must be at least 8 characters long.".to_string(),
            ));
            return;
        }
        if password != confirm {
            error_msg.set(Some(
                "Passwords do not match. Please re-enter them.".to_string(),
            ));
            return;
        }
        let name_val = signup_name.get_untracked().trim().to_string();
        let display_name = if name_val.is_empty() {
            None
        } else {
            Some(name_val)
        };
        let migrate = keep_guest_worlds.get_untracked();

        busy.set(true);
        spawn_local(async move {
            auth.load_runtime_config().await;
            let api = auth.api_client();
            let req = AuthSignUpRequest {
                email,
                password,
                display_name,
                migrate_guest_data: Some(migrate),
            };
            match api.auth_signup(&req).await {
                Ok(tok) => {
                    auth.set_token(tok);
                    signup_password.set(String::new());
                    signup_confirm.set(String::new());
                    success_msg.set(Some(
                        "Account created! Your study worlds and monthly plan are now linked to your account."
                            .to_string(),
                    ));
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            busy.set(false);
        });
    };

    let on_request_reset = move || {
        error_msg.set(None);
        success_msg.set(None);
        let email = match validate_email_format(&reset_email.get_untracked()) {
            Ok(e) => e,
            Err(err) => {
                error_msg.set(Some(err));
                return;
            }
        };
        busy.set(true);
        spawn_local(async move {
            auth.load_runtime_config().await;
            let api = auth.api_client();
            match api.request_password_reset(email).await {
                Ok(resp) => {
                    reset_step_requested.set(true);
                    if let Some(code) = resp.reset_token_preview.clone() {
                        reset_preview_code.set(Some(code));
                    } else {
                        reset_preview_code.set(None);
                    }
                    success_msg.set(Some(resp.message));
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            busy.set(false);
        });
    };

    let on_confirm_reset = move || {
        error_msg.set(None);
        success_msg.set(None);
        let email = match validate_email_format(&reset_email.get_untracked()) {
            Ok(e) => e,
            Err(err) => {
                error_msg.set(Some(err));
                return;
            }
        };
        let code = reset_code.get_untracked().trim().to_string();
        if code.is_empty() {
            error_msg.set(Some("Please enter your password reset code.".to_string()));
            return;
        }
        let new_pw = reset_new_password.get_untracked();
        if new_pw.len() < 8 {
            error_msg.set(Some(
                "New password must be at least 8 characters long.".to_string(),
            ));
            return;
        }
        if new_pw != reset_confirm_password.get_untracked() {
            error_msg.set(Some("New passwords do not match.".to_string()));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            auth.load_runtime_config().await;
            let api = auth.api_client();
            let req = AuthPasswordResetConfirmRequest {
                email,
                reset_token: code,
                new_password: new_pw,
            };
            match api.confirm_password_reset(&req).await {
                Ok(tok) => {
                    auth.set_token(tok);
                    reset_code.set(String::new());
                    reset_new_password.set(String::new());
                    reset_confirm_password.set(String::new());
                    reset_preview_code.set(None);
                    reset_step_requested.set(false);
                    success_msg.set(Some(
                        "Password updated and signed in! Prior sessions have been invalidated."
                            .to_string(),
                    ));
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            busy.set(false);
        });
    };

    let on_signout = move || {
        error_msg.set(None);
        success_msg.set(None);
        busy.set(true);
        spawn_local(async move {
            let api = auth.api_client();
            let _ = api.auth_signout().await;
            auth.clear_token();
            let _ = auth.ensure_guest_token().await;
            success_msg.set(Some(
                "Signed out safely. You are now browsing in an isolated guest session.".to_string(),
            ));
            busy.set(false);
        });
    };

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <A href="/" attr:class="mc-btn mc-btn--xp">"⬆ Upload PDF"</A>
            <A href="/pricing" attr:class="mc-btn mc-btn--gold">"💎 Plans"</A>
            <A href="/library" attr:class="mc-btn">"📚 World Library"</A>
        </header>

        <main
            style="max-width:760px;margin:0 auto;padding:24px 16px 64px;display:flex;flex-direction:column;gap:20px;"
            data-testid="account-page"
        >
            <section
                class="mc-panel mc-fade-up"
                style="padding:22px;background:linear-gradient(180deg,var(--surface),var(--bg2));"
            >
                <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin-bottom:10px;">
                    <McChip tone="xp">"E-MINECRAFT ACCOUNTS"</McChip>
                    <McChip tone="gold">"PRIVATE STUDY WORLDS"</McChip>
                </div>
                <h1 class="mc-px" style="margin:0 0 8px;font-size:calc(22px * var(--ui-scale));color:#FFFFFF;">
                    {move || if auth.is_registered() { "YOUR ACCOUNT & SUBSCRIPTION" } else { "SIGN IN OR CREATE AN ACCOUNT" }}
                </h1>
                <p style="margin:0;color:var(--text-on-dark);">
                    "Keep your PDF study worlds, flash cards, quiz mastery, and monthly subscription tied securely to your own account."
                </p>
            </section>

            {move || success_msg.get().map(|m| view! { <McSign title="Account">{m}</McSign> })}
            {move || error_msg.get().map(|m| view! { <McSign title="Check Your Details" error=true role="alert">{m}</McSign> })}

            {move || {
                if let Some(tok) = auth.token.get().filter(|t| t.auth_kind != "guest" && t.email.is_some()) {
                    let email = tok.email.clone().unwrap_or_default();
                    let display = tok.display_name.clone().unwrap_or_else(|| email.clone());
                    let ent_opt = entitlement.get();
                    view! {
                        <McPanel style="padding:22px;display:flex;flex-direction:column;gap:16px;" class="mc-fade-up">
                            <div style="display:flex;flex-wrap:wrap;align-items:center;gap:14px;justify-content:space-between;">
                                <div style="display:flex;align-items:center;gap:12px;">
                                    <BlockIcon layer=TextureLayer::LoreBookshelf size_px=42 />
                                    <div>
                                        <div class="mc-px" style="color:var(--gold);font-size:18px;">
                                            {display}
                                        </div>
                                        <div style="font-size:14px;color:var(--text-muted-on-dark);">
                                            {email}
                                        </div>
                                    </div>
                                </div>
                                <McChip tone="xp">"SIGNED IN"</McChip>
                            </div>

                            {ent_opt.map(|ent| {
                                let pct = if ent.effective_monthly_pdf_limit == 0 {
                                    100.0
                                } else {
                                    ((ent.uploads_used_this_month as f32 / ent.effective_monthly_pdf_limit as f32) * 100.0).clamp(0.0, 100.0)
                                };
                                let lbl = format!(
                                    "{} / {} PDFs used this month ({} remaining)",
                                    ent.uploads_used_this_month,
                                    ent.effective_monthly_pdf_limit,
                                    ent.uploads_remaining
                                );
                                view! {
                                    <div class="mc-panel--dark" style="padding:14px;display:flex;flex-direction:column;gap:10px;">
                                        <div style="display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:8px;">
                                            <div class="mc-px" style="color:var(--diamond-cyan);">
                                                {format!("PLAN: {} ({})", ent.plan_name.to_uppercase(), ent.price_display)}
                                            </div>
                                            <McChip tone="gold">
                                                {format!("STATUS: {}", ent.subscription_status.display_label().to_uppercase())}
                                            </McChip>
                                        </div>
                                        <McProgressBar
                                            pct=Signal::derive(move || pct)
                                            variant=McProgressVariant::Xp
                                            label=Signal::derive(move || lbl.clone())
                                        />
                                    </div>
                                }
                            })}

                            <div style="display:flex;flex-wrap:wrap;gap:10px;">
                                <A href="/library" attr:class="mc-btn mc-btn--xp">"📚 My World Library"</A>
                                <A href="/pricing" attr:class="mc-btn mc-btn--gold">"💎 Manage Plan & Billing"</A>
                                <McButton
                                    variant=McButtonVariant::Danger
                                    disabled=Signal::derive(move || busy.get())
                                    on_click=Callback::new(move |_| on_signout())
                                >
                                    "Sign Out"
                                </McButton>
                            </div>
                        </McPanel>
                    }.into_any()
                } else {
                    view! {
                        <McPanel style="padding:0;overflow:hidden;" class="mc-fade-up">
                            <div class="mc-tabs" role="tablist" aria-label="Account authentication modes">
                                <button
                                    type="button"
                                    class="mc-tab"
                                    role="tab"
                                    data-testid="auth-tab-signin"
                                    aria-selected=move || if active_tab.get() == AuthTab::SignIn { "true" } else { "false" }
                                    on:click=move |_| {
                                        error_msg.set(None);
                                        active_tab.set(AuthTab::SignIn);
                                    }
                                >"🔑 Sign In"</button>
                                <button
                                    type="button"
                                    class="mc-tab"
                                    role="tab"
                                    data-testid="auth-tab-signup"
                                    aria-selected=move || if active_tab.get() == AuthTab::SignUp { "true" } else { "false" }
                                    on:click=move |_| {
                                        error_msg.set(None);
                                        active_tab.set(AuthTab::SignUp);
                                    }
                                >"✨ Create Account"</button>
                                <button
                                    type="button"
                                    class="mc-tab"
                                    role="tab"
                                    data-testid="auth-tab-reset"
                                    aria-selected=move || if active_tab.get() == AuthTab::ResetPassword { "true" } else { "false" }
                                    on:click=move |_| {
                                        error_msg.set(None);
                                        active_tab.set(AuthTab::ResetPassword);
                                    }
                                >"↺ Reset Password"</button>
                            </div>

                            <div style="padding:20px;display:flex;flex-direction:column;gap:14px;">
                                {move || match active_tab.get() {
                                    AuthTab::SignIn => view! {
                                        <form
                                            style="display:flex;flex-direction:column;gap:12px;"
                                            data-testid="signin-form"
                                            on:submit=move |ev: web_sys::SubmitEvent| {
                                                ev.prevent_default();
                                                on_signin();
                                            }
                                        >
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Email Address"</span>
                                                <input
                                                    type="email"
                                                    class="mc-input"
                                                    autocomplete="email"
                                                    required=true
                                                    placeholder="you@example.com"
                                                    data-testid="signin-email"
                                                    prop:value=move || signin_email.get()
                                                    on:input=move |ev| signin_email.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Password"</span>
                                                <input
                                                    type="password"
                                                    class="mc-input"
                                                    autocomplete="current-password"
                                                    required=true
                                                    placeholder="Enter your password"
                                                    data-testid="signin-password"
                                                    prop:value=move || signin_password.get()
                                                    on:input=move |ev| signin_password.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin-top:4px;">
                                                <button
                                                    type="submit"
                                                    class="mc-btn mc-btn--xp"
                                                    disabled=move || busy.get()
                                                    data-testid="signin-submit"
                                                >
                                                    {move || if busy.get() { "Signing In…" } else { "Sign In" }}
                                                </button>
                                                <McButton
                                                    variant=McButtonVariant::Stone
                                                    on_click=Callback::new(move |_| active_tab.set(AuthTab::ResetPassword))
                                                >
                                                    "Forgot Password?"
                                                </McButton>
                                            </div>
                                        </form>
                                    }.into_any(),
                                    AuthTab::SignUp => view! {
                                        <form
                                            style="display:flex;flex-direction:column;gap:12px;"
                                            data-testid="signup-form"
                                            on:submit=move |ev: web_sys::SubmitEvent| {
                                                ev.prevent_default();
                                                on_signup();
                                            }
                                        >
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Display Name (optional)"</span>
                                                <input
                                                    type="text"
                                                    class="mc-input"
                                                    autocomplete="name"
                                                    placeholder="e.g. Alex Explorer"
                                                    data-testid="signup-name"
                                                    prop:value=move || signup_name.get()
                                                    on:input=move |ev| signup_name.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Email Address"</span>
                                                <input
                                                    type="email"
                                                    class="mc-input"
                                                    autocomplete="email"
                                                    required=true
                                                    placeholder="you@example.com"
                                                    data-testid="signup-email"
                                                    prop:value=move || signup_email.get()
                                                    on:input=move |ev| signup_email.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Password (min. 8 characters)"</span>
                                                <input
                                                    type="password"
                                                    class="mc-input"
                                                    autocomplete="new-password"
                                                    required=true
                                                    minlength="8"
                                                    placeholder="At least 8 characters"
                                                    data-testid="signup-password"
                                                    prop:value=move || signup_password.get()
                                                    on:input=move |ev| signup_password.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Confirm Password"</span>
                                                <input
                                                    type="password"
                                                    class="mc-input"
                                                    autocomplete="new-password"
                                                    required=true
                                                    minlength="8"
                                                    placeholder="Re-enter your password"
                                                    data-testid="signup-confirm"
                                                    prop:value=move || signup_confirm.get()
                                                    on:input=move |ev| signup_confirm.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;font-size:14px;">
                                                <input
                                                    type="checkbox"
                                                    prop:checked=move || keep_guest_worlds.get()
                                                    on:change=move |ev| keep_guest_worlds.set(event_target_checked(&ev))
                                                />
                                                <span>"Move my current guest worlds into this account"</span>
                                            </label>
                                            <div style="margin-top:4px;">
                                                <button
                                                    type="submit"
                                                    class="mc-btn mc-btn--xp"
                                                    disabled=move || busy.get()
                                                    data-testid="signup-submit"
                                                >
                                                    {move || if busy.get() { "Creating Account…" } else { "✨ Create Account" }}
                                                </button>
                                            </div>
                                        </form>
                                    }.into_any(),
                                    AuthTab::ResetPassword => view! {
                                        <div style="display:flex;flex-direction:column;gap:14px;" data-testid="reset-form">
                                            <p style="margin:0;font-size:14px;color:var(--text-muted-on-dark);">
                                                "Step 1: Request a single-use password reset code (valid for 15 minutes). Step 2: Enter the code and choose a new password."
                                            </p>
                                            <label style="display:flex;flex-direction:column;gap:6px;">
                                                <span class="mc-px" style="font-size:14px;color:var(--gold);">"Account Email"</span>
                                                <input
                                                    type="email"
                                                    class="mc-input"
                                                    placeholder="you@example.com"
                                                    data-testid="reset-email"
                                                    prop:value=move || reset_email.get()
                                                    on:input=move |ev| reset_email.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <div>
                                                <McButton
                                                    variant=McButtonVariant::Gold
                                                    disabled=Signal::derive(move || busy.get())
                                                    on_click=Callback::new(move |_| on_request_reset())
                                                >
                                                    "Send Reset Code"
                                                </McButton>
                                            </div>

                                            {move || reset_preview_code.get().map(|code| view! {
                                                <McSign title="Development / Local Reset Code">
                                                    {format!("No external email server is configured in this environment. Use reset code: {code}")}
                                                </McSign>
                                            })}

                                            {move || reset_step_requested.get().then(|| view! {
                                                <div style="display:flex;flex-direction:column;gap:10px;padding-top:8px;border-top:2px solid #000;">
                                                    <label style="display:flex;flex-direction:column;gap:6px;">
                                                        <span class="mc-px" style="font-size:14px;color:var(--gold);">"Reset Code"</span>
                                                        <input
                                                            type="text"
                                                            class="mc-input"
                                                            placeholder="Paste your reset code"
                                                            data-testid="reset-code"
                                                            prop:value=move || reset_code.get()
                                                            on:input=move |ev| reset_code.set(event_target_value(&ev))
                                                        />
                                                    </label>
                                                    <label style="display:flex;flex-direction:column;gap:6px;">
                                                        <span class="mc-px" style="font-size:14px;color:var(--gold);">"New Password (min. 8 characters)"</span>
                                                        <input
                                                            type="password"
                                                            class="mc-input"
                                                            placeholder="Choose a new password"
                                                            data-testid="reset-new-password"
                                                            prop:value=move || reset_new_password.get()
                                                            on:input=move |ev| reset_new_password.set(event_target_value(&ev))
                                                        />
                                                    </label>
                                                    <label style="display:flex;flex-direction:column;gap:6px;">
                                                        <span class="mc-px" style="font-size:14px;color:var(--gold);">"Confirm New Password"</span>
                                                        <input
                                                            type="password"
                                                            class="mc-input"
                                                            placeholder="Re-enter new password"
                                                            data-testid="reset-confirm-password"
                                                            prop:value=move || reset_confirm_password.get()
                                                            on:input=move |ev| reset_confirm_password.set(event_target_value(&ev))
                                                        />
                                                    </label>
                                                    <div>
                                                        <McButton
                                                            variant=McButtonVariant::Xp
                                                            disabled=Signal::derive(move || busy.get())
                                                            on_click=Callback::new(move |_| on_confirm_reset())
                                                        >
                                                            "Confirm New Password"
                                                        </McButton>
                                                    </div>
                                                </div>
                                            })}
                                        </div>
                                    }.into_any(),
                                }}
                            </div>
                        </McPanel>
                    }.into_any()
                }
            }}
        </main>
    }
}
