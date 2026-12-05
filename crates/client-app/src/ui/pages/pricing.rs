//! Monthly Plans & Stripe Hosted Checkout Screen (`/pricing`).
//! Displays monthly prices and PDF upload limits directly from the canonical `emc_core::plans`
//! catalog (matching actual server enforcement 1:1).
//!
//! Paid plans (`Plus`, `Pro`, `Ultra`) are NEVER activated on click — clicking starts a real
//! Stripe Hosted Checkout session and plan activation happens strictly via server-verified webhooks.

use crate::state::AuthStore;
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McPanel, McProgressBar, McProgressVariant, McSign,
};
use emc_core::{plan_catalog, PlanEntitlementDto, PlanSpec, PlanTier, SubscriptionStatus};
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::{use_location, use_navigate};
use wasm_bindgen_futures::spawn_local;

fn plan_icon(tier: PlanTier) -> TextureLayer {
    match tier {
        PlanTier::Free => TextureLayer::GrassSide,
        PlanTier::Plus => TextureLayer::KnowledgeOre,
        PlanTier::Pro => TextureLayer::InsightCrystal,
        PlanTier::Ultra => TextureLayer::GuardianShrine,
    }
}

fn plan_accent(tier: PlanTier) -> &'static str {
    match tier {
        PlanTier::Free => "var(--grass-green)",
        PlanTier::Plus => "var(--xp-green)",
        PlanTier::Pro => "var(--diamond-cyan)",
        PlanTier::Ultra => "var(--gold)",
    }
}

fn plan_button_variant(tier: PlanTier) -> McButtonVariant {
    match tier {
        PlanTier::Free => McButtonVariant::Stone,
        PlanTier::Plus => McButtonVariant::Xp,
        PlanTier::Pro => McButtonVariant::Gold,
        PlanTier::Ultra => McButtonVariant::Amethyst,
    }
}

fn status_chip_tone(status: SubscriptionStatus) -> &'static str {
    match status {
        SubscriptionStatus::Active => "xp",
        SubscriptionStatus::PendingCheckout | SubscriptionStatus::Canceling => "gold",
        SubscriptionStatus::PastDue
        | SubscriptionStatus::Canceled
        | SubscriptionStatus::Incomplete => "red",
        SubscriptionStatus::Free => "amethyst",
    }
}

#[component]
pub fn PricingPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let location = use_location();
    let navigate = use_navigate();

    let plans = RwSignal::new(plan_catalog().plans);
    let entitlement = RwSignal::new(Option::<PlanEntitlementDto>::None);
    let busy_plan = RwSignal::new(Option::<PlanTier>::None);
    let opening_portal = RwSignal::new(false);
    let status_notice = RwSignal::new(Option::<String>::None);
    let error_notice = RwSignal::new(Option::<String>::None);

    let load_billing = move || {
        spawn_local(async move {
            if let Ok(api) = auth.ensure_guest_token().await {
                if let Ok(catalog) = api.get_plans().await {
                    plans.set(catalog.plans);
                }
                if let Ok(ent) = api.get_billing_entitlement().await {
                    entitlement.set(Some(ent));
                }
            }
        });
    };

    Effect::new(move |_| {
        let search = location.search.get();
        if search.contains("checkout=canceled") {
            status_notice.set(Some(
                "Checkout was canceled — no payment was charged and your current plan has not changed."
                    .to_string(),
            ));
        } else if search.contains("checkout=success") {
            status_notice.set(Some(
                "Checkout submitted! Waiting for server-verified Stripe webhook confirmation before activating your new plan. Click Refresh Status below if it does not update within a few seconds."
                    .to_string(),
            ));
        }
        load_billing();
    });

    let nav_for_checkout = navigate.clone();
    let start_plan_action = Callback::new(move |tier: PlanTier| {
        status_notice.set(None);
        error_notice.set(None);

        // Paid plans require a registered account + completed Stripe Hosted Checkout
        if tier != PlanTier::Free && !auth.is_registered() {
            error_notice.set(Some(
                "Please sign in or create an account first so your paid subscription and monthly PDF quota stay linked to your account."
                    .to_string(),
            ));
            nav_for_checkout("/account", Default::default());
            return;
        }

        busy_plan.set(Some(tier));
        spawn_local(async move {
            match auth.ensure_guest_token().await {
                Ok(api) => {
                    if tier == PlanTier::Free {
                        match api.update_plan(PlanTier::Free).await {
                            Ok(updated) => {
                                entitlement.set(Some(updated));
                                status_notice.set(Some(
                                    "Active plan is Free ($0/month) — up to 5 PDF uploads per month."
                                        .to_string(),
                                ));
                            }
                            Err(err) => {
                                error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                            }
                        }
                    } else {
                        let (success_url, cancel_url) = current_checkout_return_urls();
                        match api
                            .create_checkout_session(tier, success_url, cancel_url)
                            .await
                        {
                            Ok(session) => {
                                status_notice.set(Some(format!(
                                    "Redirecting to secure Stripe Hosted Checkout ({}) for {} (${}/month)…",
                                    if session.test_mode { "Test Mode" } else { "Live" },
                                    tier.display_name(),
                                    tier.monthly_price_usd()
                                )));
                                #[cfg(target_arch = "wasm32")]
                                {
                                    if let Some(win) = web_sys::window() {
                                        let _ = win.location().set_href(&session.checkout_url);
                                    }
                                }
                            }
                            Err(err) => {
                                error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                            }
                        }
                    }
                }
                Err(err) => {
                    error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            busy_plan.set(None);
        });
    });

    let open_billing_portal = move || {
        opening_portal.set(true);
        error_notice.set(None);
        spawn_local(async move {
            let return_url = current_pricing_url();
            match auth.ensure_guest_token().await {
                Ok(api) => match api.create_billing_portal_session(return_url).await {
                    Ok(portal) => {
                        let _ = &portal.portal_url;
                        #[cfg(target_arch = "wasm32")]
                        {
                            if let Some(win) = web_sys::window() {
                                let _ = win.location().set_href(&portal.portal_url);
                            }
                        }
                    }
                    Err(err) => {
                        error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                    }
                },
                Err(err) => {
                    error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            opening_portal.set(false);
        });
    };

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <A href="/" attr:class="mc-btn mc-btn--xp">"⬆ Upload PDF"</A>
            <A href="/library" attr:class="mc-btn">"📚 World Library"</A>
            <A href="/account" attr:class="mc-btn mc-btn--amethyst">
                {move || format!("👤 {}", auth.account_label())}
            </A>
        </header>

        <main
            style="max-width:1120px;margin:0 auto;padding:24px 16px 64px;display:flex;flex-direction:column;gap:22px;"
            data-testid="pricing-page"
        >
            <section
                class="mc-panel mc-fade-up"
                style="padding:24px;background:linear-gradient(180deg,var(--surface),var(--bg2));"
            >
                <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin-bottom:12px;">
                    <McChip tone="xp">"MONTHLY PLANS"</McChip>
                    <McChip tone="gold">"SECURE STRIPE CHECKOUT"</McChip>
                    <McChip tone="amethyst">"SERVER-VERIFIED LIMITS"</McChip>
                </div>
                <h1 class="mc-px" style="margin:0 0 8px;font-size:calc(24px * var(--ui-scale));color:#FFFFFF;">
                    "CHOOSE YOUR STUDY WORLD PLAN"
                </h1>
                <p style="margin:0;max-width:800px;color:var(--text-on-dark);">
                    "Every price below is billed monthly with transparent PDF upload limits. Paid plans activate only after completing Stripe Hosted Checkout and server-side webhook verification — no card details are ever stored in E-Minecraft."
                </p>
            </section>

            // Current account usage, subscription status & active Pro custom exception banner
            {move || {
                entitlement.get().map(|ent| {
                    let pct = if ent.effective_monthly_pdf_limit == 0 {
                        100.0
                    } else {
                        ((ent.uploads_used_this_month as f32 / ent.effective_monthly_pdf_limit as f32) * 100.0)
                            .clamp(0.0, 100.0)
                    };
                    let bar_variant = if pct >= 100.0 {
                        McProgressVariant::Dirt
                    } else {
                        McProgressVariant::Xp
                    };
                    let usage_label = format!(
                        "{} / {} PDF uploads used this month ({} remaining)",
                        ent.uploads_used_this_month,
                        ent.effective_monthly_pdf_limit,
                        ent.uploads_remaining
                    );
                    let status_tone = status_chip_tone(ent.subscription_status);
                    let status_text = format!("STATUS: {}", ent.subscription_status.display_label().to_uppercase());
                    let period_note = ent.current_period_end.map(|dt| {
                        if ent.cancel_at_period_end {
                            format!("Ends on {}", dt.format("%Y-%m-%d"))
                        } else {
                            format!("Renews {}", dt.format("%Y-%m-%d"))
                        }
                    });
                    let has_paid_sub = ent.plan != PlanTier::Free
                        || matches!(
                            ent.subscription_status,
                            SubscriptionStatus::Active
                                | SubscriptionStatus::PastDue
                                | SubscriptionStatus::Canceling
                        );

                    view! {
                        <McPanel style="padding:18px;display:flex;flex-direction:column;gap:12px;" class="mc-fade-up">
                            <div style="display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px;">
                                <div style="display:flex;align-items:center;gap:10px;">
                                    <BlockIcon layer=plan_icon(ent.plan) size_px=34 />
                                    <div>
                                        <div class="mc-px" style=format!("color:{};", plan_accent(ent.plan))>
                                            {format!("CURRENT PLAN: {} — {}", ent.plan_name.to_uppercase(), ent.price_display)}
                                        </div>
                                        <div style="font-size:14px;color:var(--text-muted-on-dark);">
                                            {match period_note {
                                                Some(p) => format!("Published tier limit: {} PDF uploads/month · {p}", ent.published_monthly_pdf_limit),
                                                None => format!("Published tier limit: {} PDF uploads/month", ent.published_monthly_pdf_limit),
                                            }}
                                        </div>
                                    </div>
                                </div>
                                <div style="display:flex;flex-wrap:wrap;gap:8px;align-items:center;">
                                    <McChip tone=status_tone>{status_text}</McChip>
                                    <McChip tone="xp">{format!("{} PDFs / month", ent.effective_monthly_pdf_limit)}</McChip>
                                </div>
                            </div>

                            <McProgressBar
                                pct=Signal::derive(move || pct)
                                variant=bar_variant
                                label=Signal::derive(move || usage_label.clone())
                            />

                            <div style="display:flex;flex-wrap:wrap;gap:8px;align-items:center;">
                                <McButton
                                    variant=McButtonVariant::Stone
                                    on_click=Callback::new(move |_| load_billing())
                                >
                                    "↺ Refresh Billing Status"
                                </McButton>
                                {has_paid_sub.then(|| view! {
                                    <McButton
                                        variant=McButtonVariant::Gold
                                        disabled=Signal::derive(move || opening_portal.get())
                                        on_click=Callback::new(move |_| open_billing_portal())
                                    >
                                        {move || if opening_portal.get() { "Opening Portal…" } else { "Manage / Cancel in Stripe Portal" }}
                                    </McButton>
                                })}
                                {(!auth.is_registered()).then(|| view! {
                                    <A href="/account" attr:class="mc-btn mc-btn--amethyst">
                                        "🔑 Sign In to Upgrade"
                                    </A>
                                })}
                            </div>

                            {ent.last_payment_error.clone().map(|err_txt| view! {
                                <McSign title="Payment Action Required" error=true role="alert">
                                    {err_txt}
                                </McSign>
                            })}

                            {ent.custom_exception.clone().map(|ex| {
                                let exp_line = ex
                                    .expires_at
                                    .map(|dt| format!(" · Expires {}", dt.format("%Y-%m-%d")))
                                    .unwrap_or_default();
                                view! {
                                    <McSign title="Active Pro Custom Exception">
                                        {format!(
                                            "Admin-managed override active: up to {} PDF files/month (published Pro limit remains {} PDFs/month). Reason: {} (granted by {}{}).",
                                            ex.custom_monthly_pdf_limit,
                                            ent.published_monthly_pdf_limit,
                                            ex.reason,
                                            ex.granted_by,
                                            exp_line
                                        )}
                                    </McSign>
                                }
                            })}
                        </McPanel>
                    }
                })
            }}

            {move || status_notice.get().map(|msg| view! { <McSign title="Billing Status">{msg}</McSign> })}
            {move || error_notice.get().map(|msg| view! { <McSign title="Checkout Notice" error=true role="alert">{msg}</McSign> })}

            // Monthly Plan Cards Grid
            <section
                style="display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:16px;"
                data-testid="pricing-plan-grid"
            >
                {move || {
                    let active_tier = entitlement.get().map(|e| e.plan).unwrap_or(PlanTier::Free);
                    let busy_tier = busy_plan.get();
                    let signed_in = auth.is_registered();
                    plans
                        .get()
                        .into_iter()
                        .map(|spec: PlanSpec| {
                            let tier = spec.id;
                            let is_current = tier == active_tier;
                            let is_busy = busy_tier == Some(tier);
                            let accent = plan_accent(tier);
                            let border_style = if is_current {
                                format!("padding:18px;display:flex;flex-direction:column;gap:12px;border-top:6px solid {accent};outline:2px solid {accent};")
                            } else {
                                format!("padding:18px;display:flex;flex-direction:column;gap:12px;border-top:6px solid {accent};")
                            };
                            let limit_badge = match tier {
                                PlanTier::Plus => format!("Up to {} PDF uploads / month", spec.monthly_pdf_limit),
                                PlanTier::Pro | PlanTier::Ultra => {
                                    format!("Up to {} PDF files / month", spec.monthly_pdf_limit)
                                }
                                PlanTier::Free => format!("Up to {} PDF uploads / month", spec.monthly_pdf_limit),
                            };
                            let cta_label = if is_current {
                                "✓ Current Plan".to_string()
                            } else if is_busy {
                                "Starting Checkout…".to_string()
                            } else if tier == PlanTier::Free {
                                "Use Free Plan ($0/month)".to_string()
                            } else if !signed_in {
                                format!("Sign In to Subscribe ({})", spec.price_display)
                            } else {
                                format!("Subscribe via Stripe ({})", spec.price_display)
                            };

                            view! {
                                <McPanel class="mc-fade-up mc-card-hover" style=border_style>
                                    <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
                                        <div style="display:flex;align-items:center;gap:10px;">
                                            <BlockIcon layer=plan_icon(tier) size_px=34 />
                                            <h2 class="mc-px" style=format!("margin:0;color:{accent};")>
                                                {spec.name.to_uppercase()}
                                            </h2>
                                        </div>
                                        {if is_current {
                                            Some(view! { <McChip tone="xp">"ACTIVE"</McChip> })
                                        } else if tier == PlanTier::Plus {
                                            Some(view! { <McChip tone="gold">"BEST VALUE"</McChip> })
                                        } else {
                                            None
                                        }}
                                    </div>

                                    <div>
                                        <div class="mc-px" style="font-size:calc(26px * var(--ui-scale));color:#FFFFFF;">
                                            {spec.price_display.clone()}
                                        </div>
                                        <div style="margin-top:4px;font-weight:700;color:var(--gold);">
                                            {limit_badge}
                                        </div>
                                    </div>

                                    <p style="margin:0;font-size:14px;color:var(--text-muted-on-dark);">
                                        {spec.tagline.clone()}
                                    </p>

                                    <ul style="margin:0;padding-left:18px;display:flex;flex-direction:column;gap:6px;font-size:14px;color:var(--text-on-dark);flex:1;">
                                        {spec.features.into_iter().map(|feat| view! { <li>{feat}</li> }).collect::<Vec<_>>()}
                                    </ul>

                                    {spec.supports_custom_exceptions.then(|| view! {
                                        <div style="padding:8px 10px;background:rgba(74,237,217,0.1);box-shadow:0 0 0 1px rgba(74,237,217,0.35);font-size:13px;color:var(--diamond-cyan);">
                                            "Need more than 50 PDFs on Pro? Selected Pro customers can receive an explicit admin-managed custom exception without changing standard Pro limits."
                                        </div>
                                    })}

                                    <div style="margin-top:auto;">
                                        <McButton
                                            variant=plan_button_variant(tier)
                                            wide=true
                                            disabled=Signal::derive(move || is_current || busy_tier.is_some())
                                            on_click=Callback::new(move |_| start_plan_action.run(tier))
                                        >
                                            {cta_label}
                                        </McButton>
                                    </div>
                                </McPanel>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </section>

            // Controlled Pro Custom Exceptions Policy Note
            <McSign title="Custom Exceptions for Selected Pro Customers">
                "Standard Pro includes up to 50 PDF files/month for everyone. For approved educators, researchers, or enterprise pilots on Pro, administrators can grant an explicit, audited per-account override via the admin exception API (`PUT /api/admin/users/:id/pro-exception`) with a required reason and optional expiration date."
            </McSign>
        </main>
    }
}

fn current_pricing_url() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .map(|origin| format!("{origin}/pricing"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

fn current_checkout_return_urls() -> (Option<String>, Option<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(origin) = web_sys::window().and_then(|w| w.location().origin().ok()) {
            return (
                Some(format!(
                    "{origin}/pricing?checkout=success&session_id={{CHECKOUT_SESSION_ID}}"
                )),
                Some(format!("{origin}/pricing?checkout=canceled")),
            );
        }
    }
    (None, None)
}
