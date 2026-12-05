//! Monthly Plans & Pricing Screen (`/pricing`).
//! Displays monthly prices and PDF upload limits directly from the canonical `emc_core::plans`
//! catalog (and `/api/plans` + `/api/billing/me`), matching actual backend enforcement 1:1.

use crate::state::AuthStore;
use crate::ui::brand::BrandLockup;
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McPanel, McProgressBar, McProgressVariant, McSign,
};
use emc_core::{plan_catalog, PlanEntitlementDto, PlanSpec, PlanTier};
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::components::A;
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

#[component]
pub fn PricingPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();

    let plans = RwSignal::new(plan_catalog().plans);
    let entitlement = RwSignal::new(Option::<PlanEntitlementDto>::None);
    let saving_plan = RwSignal::new(Option::<PlanTier>::None);
    let status_notice = RwSignal::new(Option::<String>::None);
    let error_notice = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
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
    });

    let select_plan = move |tier: PlanTier| {
        saving_plan.set(Some(tier));
        status_notice.set(None);
        error_notice.set(None);
        spawn_local(async move {
            match auth.ensure_guest_token().await {
                Ok(api) => match api.update_plan(tier).await {
                    Ok(updated) => {
                        let msg = format!(
                            "Active plan switched to {} ({}) — up to {} PDF uploads per month.",
                            updated.plan_name,
                            updated.price_display,
                            updated.effective_monthly_pdf_limit
                        );
                        entitlement.set(Some(updated));
                        status_notice.set(Some(msg));
                    }
                    Err(err) => {
                        error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                    }
                },
                Err(err) => {
                    error_notice.set(Some(err.to_sign_envelope().error.sign_body));
                }
            }
            saving_plan.set(None);
        });
    };

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <A href="/" attr:class="mc-btn mc-btn--xp">"⬆ Upload PDF"</A>
            <A href="/library" attr:class="mc-btn">"📚 World Library"</A>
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
                    <McChip tone="gold">"CLEAR PDF LIMITS"</McChip>
                    <McChip tone="amethyst">"INSTANT ENFORCEMENT"</McChip>
                </div>
                <h1 class="mc-px" style="margin:0 0 8px;font-size:calc(24px * var(--ui-scale));color:#FFFFFF;">
                    "CHOOSE YOUR STUDY WORLD PLAN"
                </h1>
                <p style="margin:0;max-width:780px;color:var(--text-on-dark);">
                    "Every price below is billed monthly with transparent PDF upload limits enforced directly on your account. Upgrade or switch plans anytime."
                </p>
            </section>

            // Current account usage & active Pro custom exception banner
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
                                            {format!("Published tier limit: {} PDF uploads/month", ent.published_monthly_pdf_limit)}
                                        </div>
                                    </div>
                                </div>
                                <McChip tone="xp">{format!("{} PDFs / month", ent.effective_monthly_pdf_limit)}</McChip>
                            </div>

                            <McProgressBar
                                pct=Signal::derive(move || pct)
                                variant=bar_variant
                                label=Signal::derive(move || usage_label.clone())
                            />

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

            {move || status_notice.get().map(|msg| view! { <McSign title="Plan Updated">{msg}</McSign> })}
            {move || error_notice.get().map(|msg| view! { <McSign title="Plan Update Error" error=true role="alert">{msg}</McSign> })}

            // Monthly Plan Cards Grid
            <section
                style="display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:16px;"
                data-testid="pricing-plan-grid"
            >
                {move || {
                    let active_tier = entitlement.get().map(|e| e.plan).unwrap_or(PlanTier::Free);
                    let busy_tier = saving_plan.get();
                    plans
                        .get()
                        .into_iter()
                        .map(|spec: PlanSpec| {
                            let tier = spec.id;
                            let is_current = tier == active_tier;
                            let is_saving = busy_tier == Some(tier);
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
                                            on_click=Callback::new(move |_| select_plan(tier))
                                        >
                                            {if is_current {
                                                "✓ Current Plan".to_string()
                                            } else if is_saving {
                                                "Updating…".to_string()
                                            } else {
                                                format!("Select {} ({})", spec.name, spec.price_display)
                                            }}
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
