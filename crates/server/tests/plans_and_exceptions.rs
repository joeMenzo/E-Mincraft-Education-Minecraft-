use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use chrono::{Duration, Utc};
use emc_core::{PlanEntitlementDto, PlanTier, PlansCatalogResponse, SubscriptionStatus};
use emc_pdf::build_pdf_from_pages;
use emc_pipeline::PipelineOrchestrator;
use emc_server::billing::sign_stripe_webhook_payload;
use emc_server::config::AppConfig;
use emc_server::routes::build_router;
use emc_server::state::AppState;
use tower::ServiceExt;
use uuid::Uuid;

async fn req_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    admin_key: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if let Some(ak) = admin_key {
        b = b.header("x-admin-key", ak);
    }
    let body = if let Some(v) = body {
        b = b.header(header::CONTENT_TYPE, "application/json");
        Body::from(serde_json::to_vec(&v).unwrap())
    } else {
        Body::empty()
    };
    let resp = app.clone().oneshot(b.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, val)
}

async fn post_stripe_webhook(
    app: &axum::Router,
    secret: &str,
    event: serde_json::Value,
    override_sig: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let raw = serde_json::to_vec(&event).unwrap();
    let sig = override_sig
        .map(str::to_string)
        .unwrap_or_else(|| sign_stripe_webhook_payload(&raw, Utc::now().timestamp(), secret));
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/billing/webhooks/stripe")
                .header(header::CONTENT_TYPE, "application/json")
                .header("stripe-signature", sig)
                .body(Body::from(raw))
                .unwrap(),
        )
        .await
        .unwrap();
    let st = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (st, val)
}

fn multipart_pdf(boundary: &str, filename: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

fn unique_study_pdf(tag: &str) -> Vec<u8> {
    let text = format!(
        "Study Module {tag}. Photosynthesis converts light energy into chemical energy inside chloroplasts. \
         Chlorophyll absorbs red and blue wavelengths to drive ATP synthesis and carbon fixation across multiple biological cycles. \
         Learners reviewing {tag} connect energy capture, electron transport, and glucose storage to ecosystem food webs."
    );
    build_pdf_from_pages(&[text], None)
}

async fn create_registered_user(app: &axum::Router, email: &str, pw: &str) -> (Uuid, String) {
    let (st, val) = req_json(
        app,
        Method::POST,
        "/api/auth/signup",
        None,
        None,
        Some(serde_json::json!({
            "email": email,
            "password": pw,
            "display_name": "Scholar Tester"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let uid = Uuid::parse_str(val["user_id"].as_str().unwrap()).unwrap();
    let tok = val["access_token"].as_str().unwrap().to_string();
    (uid, tok)
}

async fn upload_pdf(
    app: &axum::Router,
    token: &str,
    name: &str,
    bytes: &[u8],
) -> (StatusCode, serde_json::Value) {
    let boundary = "----PlansTestBoundary";
    let body = multipart_pdf(boundary, name, bytes);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let st = resp.status();
    let raw = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&raw).unwrap_or(serde_json::Value::Null);
    (st, val)
}

#[tokio::test]
async fn user_accounts_signup_signin_signout_password_reset_and_isolation() {
    let app = build_router(AppState::default());

    // 1. Guest uploads a world, then signs up and migrates guest data
    let (st_g, gv) = req_json(
        &app,
        Method::POST,
        "/api/auth/guest",
        None,
        None,
        Some(serde_json::json!({ "device_fingerprint": "fp_migrate" })),
    )
    .await;
    assert_eq!(st_g, StatusCode::CREATED);
    let guest_tok = gv["access_token"].as_str().unwrap().to_string();
    let pdf1 = unique_study_pdf("acct_migrate");
    let (st_up, _) = upload_pdf(&app, &guest_tok, "acct_migrate.pdf", &pdf1).await;
    assert_eq!(st_up, StatusCode::ACCEPTED);

    // Invalid email / short password rejected cleanly
    let (st_bad, _) = req_json(
        &app,
        Method::POST,
        "/api/auth/signup",
        None,
        None,
        Some(serde_json::json!({ "email": "not-an-email", "password": "short" })),
    )
    .await;
    assert_eq!(st_bad, StatusCode::BAD_REQUEST);

    // Valid signup with guest token preserves guest world
    let (st_su, su_val) = req_json(
        &app,
        Method::POST,
        "/api/auth/signup",
        Some(&guest_tok),
        None,
        Some(serde_json::json!({
            "email": "Alice@Example.com",
            "password": "StrongPassword123!",
            "display_name": "Alice",
            "migrate_guest_data": true
        })),
    )
    .await;
    assert_eq!(st_su, StatusCode::CREATED);
    assert_eq!(su_val["email"], "alice@example.com");
    let alice_tok = su_val["access_token"].as_str().unwrap().to_string();

    let (st_w, worlds_val) = req_json(
        &app,
        Method::GET,
        "/api/worlds",
        Some(&alice_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st_w, StatusCode::OK);
    assert_eq!(worlds_val.as_array().unwrap().len(), 1);

    // Duplicate signup blocked
    let (st_dup, _) = req_json(
        &app,
        Method::POST,
        "/api/auth/signup",
        None,
        None,
        Some(serde_json::json!({
            "email": "alice@example.com",
            "password": "AnotherPassword123!"
        })),
    )
    .await;
    assert_eq!(st_dup, StatusCode::BAD_REQUEST);

    // Second user Bob has isolated empty library
    let (_, bob_tok) = create_registered_user(&app, "bob@example.com", "BobSecret123!").await;
    let (st_bw, bob_worlds) =
        req_json(&app, Method::GET, "/api/worlds", Some(&bob_tok), None, None).await;
    assert_eq!(st_bw, StatusCode::OK);
    assert_eq!(bob_worlds.as_array().unwrap().len(), 0);

    // Sign out revokes Alice's token immediately
    let (st_out, _) = req_json(
        &app,
        Method::POST,
        "/api/auth/signout",
        Some(&alice_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st_out, StatusCode::NO_CONTENT);
    let (st_after_out, _) = req_json(
        &app,
        Method::GET,
        "/api/auth/me",
        Some(&alice_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st_after_out, StatusCode::UNAUTHORIZED);

    // Wrong password rejected; correct password signs back in
    let (st_wrong, _) = req_json(
        &app,
        Method::POST,
        "/api/auth/signin",
        None,
        None,
        Some(serde_json::json!({ "email": "alice@example.com", "password": "WrongPassword!" })),
    )
    .await;
    assert_eq!(st_wrong, StatusCode::UNAUTHORIZED);

    let (st_in, in_val) = req_json(
        &app,
        Method::POST,
        "/api/auth/signin",
        None,
        None,
        Some(serde_json::json!({ "email": "alice@example.com", "password": "StrongPassword123!" })),
    )
    .await;
    assert_eq!(st_in, StatusCode::OK);
    let old_alice_tok = in_val["access_token"].as_str().unwrap().to_string();

    // Password reset flow invalidates old tokens and updates password
    let (st_req, req_val) = req_json(
        &app,
        Method::POST,
        "/api/auth/password-reset/request",
        None,
        None,
        Some(serde_json::json!({ "email": "alice@example.com" })),
    )
    .await;
    assert_eq!(st_req, StatusCode::OK);
    let reset_code = req_val["reset_token_preview"].as_str().unwrap().to_string();

    let (st_conf, conf_val) = req_json(
        &app,
        Method::POST,
        "/api/auth/password-reset/confirm",
        None,
        None,
        Some(serde_json::json!({
            "email": "alice@example.com",
            "reset_token": reset_code,
            "new_password": "BrandNewPassword999!"
        })),
    )
    .await;
    assert_eq!(st_conf, StatusCode::OK);
    let new_alice_tok = conf_val["access_token"].as_str().unwrap().to_string();

    // Old token invalidated by session_version bump; new token works
    let (st_old_me, _) = req_json(
        &app,
        Method::GET,
        "/api/auth/me",
        Some(&old_alice_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st_old_me, StatusCode::UNAUTHORIZED);
    let (st_new_me, new_me_val) = req_json(
        &app,
        Method::GET,
        "/api/auth/me",
        Some(&new_alice_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st_new_me, StatusCode::OK);
    assert_eq!(new_me_val["email"], "alice@example.com");
}

#[tokio::test]
async fn stripe_verified_webhooks_gate_paid_plans_and_enforce_monthly_pdf_limits() {
    let webhook_secret = "whsec_test_verified_secret_12345";
    let mut cfg = AppConfig::from_env();
    cfg.admin_api_key = Some("test-admin-secret-key".to_string());
    cfg.stripe_webhook_secret = Some(webhook_secret.to_string());
    let state = AppState::new(cfg, PipelineOrchestrator::default());
    let app = build_router(state.clone());

    // 1. Public catalog matches published monthly prices & PDF limits
    let (st, cat_val) = req_json(&app, Method::GET, "/api/plans", None, None, None).await;
    assert_eq!(st, StatusCode::OK);
    let catalog: PlansCatalogResponse = serde_json::from_value(cat_val).unwrap();
    let plus = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Plus)
        .unwrap();
    assert_eq!((plus.monthly_price_usd, plus.monthly_pdf_limit), (3, 20));
    let pro = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Pro)
        .unwrap();
    assert_eq!((pro.monthly_price_usd, pro.monthly_pdf_limit), (10, 50));
    let ultra = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Ultra)
        .unwrap();
    assert_eq!(
        (ultra.monthly_price_usd, ultra.monthly_pdf_limit),
        (20, 100)
    );

    // 2. Registered user starts on Free (5 PDFs/month)
    let (user_id, token) = create_registered_user(&app, "buyer@example.com", "BuyerPass123!").await;

    // Clicking a paid plan directly via PUT /api/billing/plan MUST be rejected (402 PaymentRequired)
    let (st_pay, pay_err) = req_json(
        &app,
        Method::PUT,
        "/api/billing/plan",
        Some(&token),
        None,
        Some(serde_json::json!({ "plan": "plus" })),
    )
    .await;
    assert_eq!(st_pay, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(pay_err["error"]["code"], "PAYMENT_REQUIRED");

    // Upload 5 unique PDFs on Free -> 6th is blocked!
    for i in 1..=5 {
        let pdf = unique_study_pdf(&format!("free_{i}"));
        let (st_u, _) = upload_pdf(&app, &token, &format!("free_{i}.pdf"), &pdf).await;
        assert_eq!(st_u, StatusCode::ACCEPTED);
    }
    let pdf6 = unique_study_pdf("free_6");
    let (st_6, err_6) = upload_pdf(&app, &token, "free_6.pdf", &pdf6).await;
    assert_eq!(st_6, StatusCode::FORBIDDEN);
    assert_eq!(err_6["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");

    // 3. Tampered Stripe webhook signature is rejected (403)
    let checkout_evt = serde_json::json!({
        "id": "evt_checkout_plus_1",
        "type": "checkout.session.completed",
        "data": {
            "object": {
                "id": "cs_test_plus_1",
                "payment_status": "paid",
                "customer": "cus_test_buyer",
                "subscription": "sub_test_buyer",
                "client_reference_id": user_id.to_string(),
                "metadata": {
                    "user_id": user_id.to_string(),
                    "plan": "plus"
                }
            }
        }
    });
    let (st_bad_sig, _) = post_stripe_webhook(
        &app,
        webhook_secret,
        checkout_evt.clone(),
        Some("t=1700000000,v1=deadbeef"),
    )
    .await;
    assert_eq!(st_bad_sig, StatusCode::FORBIDDEN);

    // 4. Valid HMAC-signed Stripe checkout.session.completed activates Plus ($3/mo · 20 PDFs)!
    let (st_wh, wh_ack) =
        post_stripe_webhook(&app, webhook_secret, checkout_evt.clone(), None).await;
    assert_eq!(st_wh, StatusCode::OK);
    assert_eq!(wh_ack["applied"], true);

    // Replay of the exact same Stripe event is idempotently ignored
    let (st_wh2, wh_ack2) = post_stripe_webhook(&app, webhook_secret, checkout_evt, None).await;
    assert_eq!(st_wh2, StatusCode::OK);
    assert_eq!(wh_ack2["applied"], false);

    let (st_me, ent_val) = req_json(
        &app,
        Method::GET,
        "/api/billing/me",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_me, StatusCode::OK);
    let ent: PlanEntitlementDto = serde_json::from_value(ent_val).unwrap();
    assert_eq!(ent.plan, PlanTier::Plus);
    assert_eq!(ent.effective_monthly_pdf_limit, 20);
    assert_eq!(ent.subscription_status, SubscriptionStatus::Active);

    // 6th upload now succeeds!
    let (st_6_ok, _) = upload_pdf(&app, &token, "free_6.pdf", &pdf6).await;
    assert_eq!(st_6_ok, StatusCode::ACCEPTED);

    // 5. Failed renewal invoice marks subscription PastDue with error message
    let fail_evt = serde_json::json!({
        "id": "evt_inv_fail_1",
        "type": "invoice.payment_failed",
        "data": {
            "object": {
                "customer": "cus_test_buyer",
                "subscription": "sub_test_buyer",
                "last_finalization_error": { "message": "Card declined (insufficient funds)." }
            }
        }
    });
    let (st_fail, _) = post_stripe_webhook(&app, webhook_secret, fail_evt, None).await;
    assert_eq!(st_fail, StatusCode::OK);
    let (_, past_due_val) = req_json(
        &app,
        Method::GET,
        "/api/billing/me",
        Some(&token),
        None,
        None,
    )
    .await;
    let past_due: PlanEntitlementDto = serde_json::from_value(past_due_val).unwrap();
    assert_eq!(past_due.subscription_status, SubscriptionStatus::PastDue);
    assert!(past_due.last_payment_error.is_some());

    // 6. Successful renewal invoice restores Active and clears error
    let paid_evt = serde_json::json!({
        "id": "evt_inv_paid_1",
        "type": "invoice.paid",
        "data": {
            "object": {
                "customer": "cus_test_buyer",
                "subscription": "sub_test_buyer"
            }
        }
    });
    let (st_paid, _) = post_stripe_webhook(&app, webhook_secret, paid_evt, None).await;
    assert_eq!(st_paid, StatusCode::OK);
    let (_, renewed_val) = req_json(
        &app,
        Method::GET,
        "/api/billing/me",
        Some(&token),
        None,
        None,
    )
    .await;
    let renewed: PlanEntitlementDto = serde_json::from_value(renewed_val).unwrap();
    assert_eq!(renewed.subscription_status, SubscriptionStatus::Active);
    assert!(renewed.last_payment_error.is_none());

    // 7. Subscription deletion downgrades cleanly back to Free (5 PDFs/month)
    let del_evt = serde_json::json!({
        "id": "evt_sub_del_1",
        "type": "customer.subscription.deleted",
        "data": {
            "object": {
                "id": "sub_test_buyer",
                "customer": "cus_test_buyer"
            }
        }
    });
    let (st_del, _) = post_stripe_webhook(&app, webhook_secret, del_evt, None).await;
    assert_eq!(st_del, StatusCode::OK);
    let (_, canceled_val) = req_json(
        &app,
        Method::GET,
        "/api/billing/me",
        Some(&token),
        None,
        None,
    )
    .await;
    let canceled: PlanEntitlementDto = serde_json::from_value(canceled_val).unwrap();
    assert_eq!(canceled.plan, PlanTier::Free);
    assert_eq!(canceled.effective_monthly_pdf_limit, 5);
    assert_eq!(canceled.subscription_status, SubscriptionStatus::Canceled);

    // Already at 6 uploads this month -> 7th upload blocked under Free's 5-PDF limit
    let pdf7 = unique_study_pdf("after_cancel_7");
    let (st_7, err_7) = upload_pdf(&app, &token, "after_cancel_7.pdf", &pdf7).await;
    assert_eq!(st_7, StatusCode::FORBIDDEN);
    assert_eq!(err_7["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");
}

#[tokio::test]
async fn admin_managed_pro_custom_exceptions_are_explicit_controlled_and_scoped() {
    let webhook_secret = "whsec_test_pro_secret";
    let mut cfg = AppConfig::from_env();
    cfg.admin_api_key = Some("super-secret-admin-token".to_string());
    cfg.stripe_webhook_secret = Some(webhook_secret.to_string());
    let state = AppState::new(cfg, PipelineOrchestrator::default());
    let app = build_router(state.clone());

    let (pro_vip_id, pro_vip_tok) =
        create_registered_user(&app, "provip@example.com", "ProVipPass123!").await;
    let (pro_std_id, pro_std_tok) =
        create_registered_user(&app, "prostd@example.com", "ProStdPass123!").await;
    let (plus_id, _) = create_registered_user(&app, "plusonly@example.com", "PlusPass123!").await;

    // Activate plans ONLY via verified Stripe checkout webhooks
    for (idx, (uid, plan)) in [(pro_vip_id, "pro"), (pro_std_id, "pro"), (plus_id, "plus")]
        .into_iter()
        .enumerate()
    {
        let evt = serde_json::json!({
            "id": format!("evt_pro_setup_{idx}"),
            "type": "checkout.session.completed",
            "data": {
                "object": {
                    "id": format!("cs_setup_{idx}"),
                    "payment_status": "paid",
                    "customer": format!("cus_setup_{idx}"),
                    "subscription": format!("sub_setup_{idx}"),
                    "metadata": { "user_id": uid.to_string(), "plan": plan }
                }
            }
        });
        let (st, _) = post_stripe_webhook(&app, webhook_secret, evt, None).await;
        assert_eq!(st, StatusCode::OK);
    }

    // Non-Pro user cannot receive a Pro custom exception -> 400
    let (st_non_pro, _) = req_json(
        &app,
        Method::PUT,
        &format!("/api/admin/users/{plus_id}/pro-exception"),
        None,
        Some("super-secret-admin-token"),
        Some(serde_json::json!({
            "custom_monthly_pdf_limit": 80,
            "reason": "Should fail for Plus"
        })),
    )
    .await;
    assert_eq!(st_non_pro, StatusCode::BAD_REQUEST);

    // Grant explicit 75-PDF override to pro_vip_id ONLY
    let exp = Utc::now() + Duration::days(30);
    let (st_grant, granted_val) = req_json(
        &app,
        Method::PUT,
        &format!("/api/admin/users/{pro_vip_id}/pro-exception"),
        None,
        Some("super-secret-admin-token"),
        Some(serde_json::json!({
            "custom_monthly_pdf_limit": 75,
            "reason": "Faculty coursepack pilot",
            "granted_by": "billing-ops",
            "expires_at": exp
        })),
    )
    .await;
    assert_eq!(st_grant, StatusCode::OK);
    let granted: PlanEntitlementDto = serde_json::from_value(granted_val).unwrap();
    assert_eq!(granted.published_monthly_pdf_limit, 50);
    assert_eq!(granted.effective_monthly_pdf_limit, 75);

    // Record 50 uploads for BOTH Pro users
    let now = Utc::now();
    for _ in 0..50 {
        state.record_monthly_upload(pro_vip_id, now);
        state.record_monthly_upload(pro_std_id, now);
    }

    // Standard Pro customer blocked at 50; VIP Pro customer succeeds on 51st!
    let pdf_51 = unique_study_pdf("pro_51");
    let (st_std, err_std) = upload_pdf(&app, &pro_std_tok, "pro_51.pdf", &pdf_51).await;
    assert_eq!(st_std, StatusCode::FORBIDDEN);
    assert_eq!(err_std["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");

    let (st_vip, _) = upload_pdf(&app, &pro_vip_tok, "pro_51.pdf", &pdf_51).await;
    assert_eq!(st_vip, StatusCode::ACCEPTED);

    // Revoking exception restores 50-PDF limit immediately
    let (st_rev, rev_val) = req_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/users/{pro_vip_id}/pro-exception"),
        None,
        Some("super-secret-admin-token"),
        None,
    )
    .await;
    assert_eq!(st_rev, StatusCode::OK);
    let rev: PlanEntitlementDto = serde_json::from_value(rev_val).unwrap();
    assert_eq!(rev.effective_monthly_pdf_limit, 50);
    assert!(rev.custom_exception.is_none());
}
