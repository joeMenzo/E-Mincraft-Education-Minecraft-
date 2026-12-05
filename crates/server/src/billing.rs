//! Stripe Hosted Checkout, Customer Billing Portal, and HMAC-SHA256 Verified Webhooks.
//!
//! Security & billing guarantees:
//! - Card details NEVER touch E-Minecraft; users complete payment on Stripe Hosted Checkout.
//! - Paid plans (`Plus`, `Pro`, `Ultra`) are ONLY activated by server-verified Stripe webhook events
//!   (never by client clicks or success-page query strings alone).
//! - Webhook payloads are verified with constant-time HMAC-SHA256 (`Stripe-Signature`) + 5-minute
//!   replay window and deduplicated idempotently by Stripe event ID.

use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::state::{AppState, SubscriptionRecord, UserRecord};
use chrono::{DateTime, TimeZone, Utc};
use emc_core::{
    BillingPortalResponse, CheckoutSessionResponse, ErrorCode, PlanTier, StripeWebhookAck,
    SubscriptionStatus,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;
use uuid::Uuid;

const STRIPE_WEBHOOK_TOLERANCE_SECS: i64 = 300;

/// Computes standard RFC 2104 HMAC-SHA256 using `sha2::Sha256` with zero extra crates.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK_LEN: usize = 64;
    let mut k_block = [0u8; BLOCK_LEN];
    if key.len() > BLOCK_LEN {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_LEN];
    let mut opad = [0x5cu8; BLOCK_LEN];
    for i in 0..BLOCK_LEN {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let out = outer.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes a valid `Stripe-Signature` header value (used by tests and verification).
pub fn sign_stripe_webhook_payload(payload: &[u8], timestamp: i64, secret: &str) -> String {
    let mut signed = Vec::with_capacity(payload.len() + 32);
    signed.extend_from_slice(timestamp.to_string().as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(payload);
    let sig = hex::encode(hmac_sha256(secret.as_bytes(), &signed));
    format!("t={timestamp},v1={sig}")
}

/// Verifies Stripe's `Stripe-Signature` header (`t=<ts>,v1=<hex>`) with replay protection.
pub fn verify_stripe_signature(
    payload: &[u8],
    sig_header: &str,
    webhook_secret: &str,
    now_unix: i64,
) -> Result<(), String> {
    let mut timestamp: Option<i64> = None;
    let mut v1_sigs: Vec<String> = Vec::new();

    for part in sig_header.split(',') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            match k.trim() {
                "t" => {
                    timestamp = v.trim().parse::<i64>().ok();
                }
                "v1" => {
                    let s = v.trim().to_ascii_lowercase();
                    if !s.is_empty() {
                        v1_sigs.push(s);
                    }
                }
                _ => {}
            }
        }
    }

    let ts = timestamp.ok_or_else(|| "Missing Stripe-Signature timestamp".to_string())?;
    if (now_unix - ts).abs() > STRIPE_WEBHOOK_TOLERANCE_SECS {
        return Err("Stripe webhook timestamp outside replay tolerance window".to_string());
    }
    if v1_sigs.is_empty() {
        return Err("Missing Stripe-Signature v1 digest".to_string());
    }

    let mut signed = Vec::with_capacity(payload.len() + 32);
    signed.extend_from_slice(ts.to_string().as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(payload);
    let expected_hex = hex::encode(hmac_sha256(webhook_secret.as_bytes(), &signed));

    if v1_sigs
        .iter()
        .any(|cand| constant_time_eq(cand.as_bytes(), expected_hex.as_bytes()))
    {
        Ok(())
    } else {
        Err("Invalid Stripe webhook signature".to_string())
    }
}

/// Creates a Stripe Hosted Checkout Session for a monthly subscription (`Plus`, `Pro`, or `Ultra`).
pub async fn create_stripe_checkout_session(
    cfg: &AppConfig,
    user: &UserRecord,
    existing_sub: Option<&SubscriptionRecord>,
    plan: PlanTier,
    success_url: &str,
    cancel_url: &str,
) -> AppResult<CheckoutSessionResponse> {
    if plan == PlanTier::Free {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Free plan does not require payment checkout.",
        ));
    }

    let secret_key = cfg.stripe_secret_key.as_deref().ok_or_else(|| {
        AppError::with_message(
            ErrorCode::PaymentRequired,
            "Stripe Checkout is not configured on this server yet. Set STRIPE_SECRET_KEY (test mode: sk_test_...) and STRIPE_WEBHOOK_SECRET to enable paid upgrades.",
        )
    })?;

    let test_mode = secret_key.starts_with("sk_test_") || secret_key.starts_with("rk_test_");
    let mut form: Vec<(String, String)> = vec![
        ("mode".to_string(), "subscription".to_string()),
        ("success_url".to_string(), success_url.to_string()),
        ("cancel_url".to_string(), cancel_url.to_string()),
        ("client_reference_id".to_string(), user.id.to_string()),
        ("metadata[user_id]".to_string(), user.id.to_string()),
        ("metadata[plan]".to_string(), plan.as_str().to_string()),
        (
            "subscription_data[metadata][user_id]".to_string(),
            user.id.to_string(),
        ),
        (
            "subscription_data[metadata][plan]".to_string(),
            plan.as_str().to_string(),
        ),
        ("line_items[0][quantity]".to_string(), "1".to_string()),
    ];

    if let Some(cust_id) = existing_sub.and_then(|s| s.stripe_customer_id.as_deref()) {
        form.push(("customer".to_string(), cust_id.to_string()));
    } else if let Some(email) = user.email.as_deref() {
        form.push(("customer_email".to_string(), email.to_string()));
    }

    if let Some(price_id) = cfg.stripe_price_id_for(plan) {
        form.push(("line_items[0][price]".to_string(), price_id.to_string()));
    } else {
        // Test-mode / zero-preconfig fallback using inline monthly Stripe price_data
        form.push((
            "line_items[0][price_data][currency]".to_string(),
            "usd".to_string(),
        ));
        form.push((
            "line_items[0][price_data][unit_amount]".to_string(),
            plan.monthly_price_cents().to_string(),
        ));
        form.push((
            "line_items[0][price_data][recurring][interval]".to_string(),
            "month".to_string(),
        ));
        form.push((
            "line_items[0][price_data][product_data][name]".to_string(),
            format!("E-Minecraft {} Plan", plan.display_name()),
        ));
        form.push((
            "line_items[0][price_data][product_data][description]".to_string(),
            format!("Up to {} PDF uploads per month", plan.monthly_pdf_limit()),
        ));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AppError::new(ErrorCode::Internal))?;

    let resp = client
        .post(format!("{}/checkout/sessions", cfg.stripe_api_base))
        .bearer_auth(secret_key)
        .form(&form)
        .send()
        .await
        .map_err(|_| {
            AppError::with_message(
                ErrorCode::Internal,
                "Could not reach Stripe Checkout API. Please try again shortly.",
            )
        })?;

    let status = resp.status();
    let payload: Value = resp.json().await.map_err(|_| {
        AppError::with_message(
            ErrorCode::Internal,
            "Unexpected response from Stripe Checkout API.",
        )
    })?;

    if !status.is_success() {
        let msg = payload["error"]["message"]
            .as_str()
            .unwrap_or("Stripe Checkout session creation failed.");
        return Err(AppError::with_message(ErrorCode::PaymentRequired, msg));
    }

    let session_id = payload["id"]
        .as_str()
        .ok_or_else(|| AppError::new(ErrorCode::Internal))?
        .to_string();
    let checkout_url = payload["url"]
        .as_str()
        .ok_or_else(|| AppError::new(ErrorCode::Internal))?
        .to_string();

    Ok(CheckoutSessionResponse {
        provider: "stripe".to_string(),
        checkout_url,
        session_id,
        plan,
        test_mode,
    })
}

/// Creates a Stripe Customer Billing Portal session for managing renewals, payment methods, or cancellation.
pub async fn create_stripe_portal_session(
    cfg: &AppConfig,
    stripe_customer_id: &str,
    return_url: &str,
) -> AppResult<BillingPortalResponse> {
    let secret_key = cfg.stripe_secret_key.as_deref().ok_or_else(|| {
        AppError::with_message(
            ErrorCode::PaymentRequired,
            "Stripe Billing Portal is unavailable until STRIPE_SECRET_KEY is configured.",
        )
    })?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AppError::new(ErrorCode::Internal))?;

    let form = [("customer", stripe_customer_id), ("return_url", return_url)];

    let resp = client
        .post(format!("{}/billing_portal/sessions", cfg.stripe_api_base))
        .bearer_auth(secret_key)
        .form(&form)
        .send()
        .await
        .map_err(|_| {
            AppError::with_message(
                ErrorCode::Internal,
                "Could not reach Stripe Billing Portal API.",
            )
        })?;

    let status = resp.status();
    let payload: Value = resp
        .json()
        .await
        .map_err(|_| AppError::new(ErrorCode::Internal))?;

    if !status.is_success() {
        let msg = payload["error"]["message"]
            .as_str()
            .unwrap_or("Failed to create Stripe Billing Portal session.");
        return Err(AppError::with_message(ErrorCode::PaymentRequired, msg));
    }

    let portal_url = payload["url"]
        .as_str()
        .ok_or_else(|| AppError::new(ErrorCode::Internal))?
        .to_string();

    Ok(BillingPortalResponse {
        provider: "stripe".to_string(),
        portal_url,
    })
}

fn parse_unix_ts(v: &Value) -> Option<DateTime<Utc>> {
    v.as_i64().and_then(|s| Utc.timestamp_opt(s, 0).single())
}

fn resolve_user_from_stripe_object(app: &AppState, obj: &Value) -> Option<Uuid> {
    if let Some(uid) = obj["metadata"]["user_id"]
        .as_str()
        .or_else(|| obj["client_reference_id"].as_str())
        .or_else(|| obj["subscription_details"]["metadata"]["user_id"].as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        return Some(uid);
    }

    let customer_id = obj["customer"].as_str();
    let sub_id = obj["subscription"].as_str().or_else(|| obj["id"].as_str());

    let subs = app.inner.subscriptions.read();
    for (&uid, sub) in subs.iter() {
        if let Some(cid) = customer_id {
            if sub.stripe_customer_id.as_deref() == Some(cid) {
                return Some(uid);
            }
        }
        if let Some(sid) = sub_id {
            if sub.stripe_subscription_id.as_deref() == Some(sid) {
                return Some(uid);
            }
        }
    }
    None
}

fn resolve_plan_from_stripe_object(app: &AppState, obj: &Value) -> Option<PlanTier> {
    if let Some(raw_plan) = obj["metadata"]["plan"]
        .as_str()
        .or_else(|| obj["subscription_details"]["metadata"]["plan"].as_str())
    {
        if let Some(tier) = PlanTier::parse_str(raw_plan) {
            return Some(tier);
        }
    }
    if let Some(price_id) = obj["items"]["data"][0]["price"]["id"]
        .as_str()
        .or_else(|| obj["lines"]["data"][0]["price"]["id"].as_str())
    {
        if let Some(tier) = app.config.plan_for_stripe_price_id(price_id) {
            return Some(tier);
        }
    }
    None
}

/// Applies a verified Stripe webhook event idempotently to the user's server-authoritative plan & subscription.
pub fn process_stripe_webhook_event(
    app: &AppState,
    event: &Value,
    now: DateTime<Utc>,
) -> AppResult<StripeWebhookAck> {
    let event_id = event["id"]
        .as_str()
        .ok_or_else(|| AppError::with_message(ErrorCode::ValidationFailed, "Missing event id"))?
        .to_string();
    let event_type = event["type"]
        .as_str()
        .ok_or_else(|| AppError::with_message(ErrorCode::ValidationFailed, "Missing event type"))?
        .to_string();

    {
        let mut seen = app.inner.processed_stripe_events.write();
        if !seen.insert(event_id.clone()) {
            return Ok(StripeWebhookAck {
                received: true,
                event_id,
                event_type,
                applied: false,
            });
        }
    }

    let obj = &event["data"]["object"];
    let Some(user_id) = resolve_user_from_stripe_object(app, obj) else {
        return Ok(StripeWebhookAck {
            received: true,
            event_id,
            event_type,
            applied: false,
        });
    };

    let mut applied = false;
    match event_type.as_str() {
        "checkout.session.completed" => {
            let payment_status = obj["payment_status"].as_str().unwrap_or("");
            let paid = payment_status == "paid" || payment_status == "no_payment_required";
            if paid {
                if let Some(plan) = resolve_plan_from_stripe_object(app, obj) {
                    let customer_id = obj["customer"].as_str().map(str::to_string);
                    let sub_id = obj["subscription"].as_str().map(str::to_string);
                    let session_id = obj["id"].as_str().map(str::to_string);
                    app.apply_verified_subscription_update(
                        user_id,
                        plan,
                        SubscriptionStatus::Active,
                        customer_id,
                        sub_id,
                        session_id,
                        false,
                        parse_unix_ts(&obj["expires_at"])
                            .or(Some(now + chrono::Duration::days(30))),
                        None,
                        now,
                    );
                    applied = true;
                }
            }
        }
        "checkout.session.expired" => {
            let mut subs = app.inner.subscriptions.write();
            if let Some(sub) = subs.get_mut(&user_id) {
                if sub.status == SubscriptionStatus::PendingCheckout {
                    sub.status = SubscriptionStatus::Free;
                    sub.pending_checkout_plan = None;
                    sub.updated_at = now;
                    applied = true;
                }
            }
        }
        "invoice.paid" | "invoice.payment_succeeded" => {
            let current_plan = resolve_plan_from_stripe_object(app, obj)
                .or_else(|| {
                    let p = app.user_plan(user_id);
                    (p != PlanTier::Free).then_some(p)
                })
                .or_else(|| {
                    app.inner
                        .subscriptions
                        .read()
                        .get(&user_id)
                        .and_then(|s| s.pending_checkout_plan)
                });
            if let Some(plan) = current_plan {
                let period_end = parse_unix_ts(&obj["lines"]["data"][0]["period"]["end"])
                    .or_else(|| parse_unix_ts(&obj["period_end"]))
                    .or(Some(now + chrono::Duration::days(30)));
                app.apply_verified_subscription_update(
                    user_id,
                    plan,
                    SubscriptionStatus::Active,
                    obj["customer"].as_str().map(str::to_string),
                    obj["subscription"].as_str().map(str::to_string),
                    None,
                    false,
                    period_end,
                    None,
                    now,
                );
                applied = true;
            }
        }
        "invoice.payment_failed" => {
            let current_plan = app.user_plan(user_id);
            let reason = obj["last_finalization_error"]["message"]
                .as_str()
                .or_else(|| obj["charge_failure_message"].as_str())
                .unwrap_or(
                    "Your recent subscription payment failed. Please update your payment method in Stripe Billing Portal.",
                )
                .to_string();
            app.apply_verified_subscription_update(
                user_id,
                current_plan,
                SubscriptionStatus::PastDue,
                obj["customer"].as_str().map(str::to_string),
                obj["subscription"].as_str().map(str::to_string),
                None,
                false,
                None,
                Some(reason),
                now,
            );
            applied = true;
        }
        "customer.subscription.updated" => {
            let stripe_status = obj["status"].as_str().unwrap_or("");
            let cancel_at_end = obj["cancel_at_period_end"].as_bool().unwrap_or(false);
            let period_end = parse_unix_ts(&obj["current_period_end"]);
            let mapped_status = match stripe_status {
                "active" | "trialing" if cancel_at_end => SubscriptionStatus::Canceling,
                "active" | "trialing" => SubscriptionStatus::Active,
                "past_due" => SubscriptionStatus::PastDue,
                "canceled" | "unpaid" => SubscriptionStatus::Canceled,
                "incomplete" | "incomplete_expired" => SubscriptionStatus::Incomplete,
                _ => SubscriptionStatus::Active,
            };
            let target_plan = if matches!(
                mapped_status,
                SubscriptionStatus::Canceled | SubscriptionStatus::Incomplete
            ) {
                PlanTier::Free
            } else {
                resolve_plan_from_stripe_object(app, obj).unwrap_or_else(|| app.user_plan(user_id))
            };
            app.apply_verified_subscription_update(
                user_id,
                target_plan,
                mapped_status,
                obj["customer"].as_str().map(str::to_string),
                obj["id"].as_str().map(str::to_string),
                None,
                cancel_at_end,
                period_end,
                if mapped_status == SubscriptionStatus::PastDue {
                    Some("Subscription payment is past due.".to_string())
                } else {
                    None
                },
                now,
            );
            applied = true;
        }
        "customer.subscription.deleted" => {
            app.apply_verified_subscription_update(
                user_id,
                PlanTier::Free,
                SubscriptionStatus::Canceled,
                obj["customer"].as_str().map(str::to_string),
                obj["id"].as_str().map(str::to_string),
                None,
                false,
                parse_unix_ts(&obj["ended_at"]).or(Some(now)),
                None,
                now,
            );
            applied = true;
        }
        _ => {}
    }

    Ok(StripeWebhookAck {
        received: true,
        event_id,
        event_type,
        applied,
    })
}
