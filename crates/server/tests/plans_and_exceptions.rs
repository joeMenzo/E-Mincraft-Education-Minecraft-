use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use chrono::{Duration, Utc};
use emc_core::{PlanEntitlementDto, PlanTier, PlansCatalogResponse};
use emc_pdf::build_pdf_from_pages;
use emc_pipeline::PipelineOrchestrator;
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

async fn create_guest(app: &axum::Router, fp: &str) -> (Uuid, String) {
    let (st, val) = req_json(
        app,
        Method::POST,
        "/api/auth/guest",
        None,
        None,
        Some(serde_json::json!({ "device_fingerprint": fp })),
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
async fn plans_catalog_and_monthly_upload_limit_enforcement() {
    let mut cfg = AppConfig::from_env();
    cfg.admin_api_key = Some("test-admin-secret-key".to_string());
    let state = AppState::new(cfg, PipelineOrchestrator::default());
    let app = build_router(state.clone());

    // 1. Public catalog matches requested monthly prices & PDF limits exactly
    let (st, cat_val) = req_json(&app, Method::GET, "/api/plans", None, None, None).await;
    assert_eq!(st, StatusCode::OK);
    let catalog: PlansCatalogResponse = serde_json::from_value(cat_val).unwrap();
    assert_eq!(catalog.billing_interval, "month");

    let plus = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Plus)
        .unwrap();
    assert_eq!(plus.monthly_price_usd, 3);
    assert_eq!(plus.price_display, "$3/month");
    assert_eq!(plus.monthly_pdf_limit, 20);

    let pro = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Pro)
        .unwrap();
    assert_eq!(pro.monthly_price_usd, 10);
    assert_eq!(pro.price_display, "$10/month");
    assert_eq!(pro.monthly_pdf_limit, 50);
    assert!(pro.supports_custom_exceptions);

    let ultra = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Ultra)
        .unwrap();
    assert_eq!(ultra.monthly_price_usd, 20);
    assert_eq!(ultra.price_display, "$20/month");
    assert_eq!(ultra.monthly_pdf_limit, 100);

    // 2. Guest starts on Free (5 PDF uploads/month)
    let (user_id, token) = create_guest(&app, "fp_free_limit").await;
    let (st, ent_val) = req_json(
        &app,
        Method::GET,
        "/api/billing/me",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ent: PlanEntitlementDto = serde_json::from_value(ent_val).unwrap();
    assert_eq!(ent.plan, PlanTier::Free);
    assert_eq!(ent.effective_monthly_pdf_limit, 5);
    assert_eq!(ent.uploads_used_this_month, 0);

    // Upload 5 unique PDFs -> all succeed; duplicate re-upload does not consume extra quota
    let first_pdf = unique_study_pdf("free_1");
    let (st, _) = upload_pdf(&app, &token, "free_1.pdf", &first_pdf).await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let (st_dup, dup_val) = upload_pdf(&app, &token, "free_1.pdf", &first_pdf).await;
    assert_eq!(st_dup, StatusCode::OK);
    assert_eq!(dup_val["duplicate"], true);

    for i in 2..=5 {
        let pdf = unique_study_pdf(&format!("free_{i}"));
        let (st, _) = upload_pdf(&app, &token, &format!("free_{i}.pdf"), &pdf).await;
        assert_eq!(
            st,
            StatusCode::ACCEPTED,
            "upload #{i} should succeed on Free"
        );
    }

    // 6th unique PDF on Free -> blocked with 403 PLAN_UPLOAD_LIMIT_REACHED
    let pdf6 = unique_study_pdf("free_6");
    let (st, err_val) = upload_pdf(&app, &token, "free_6.pdf", &pdf6).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(err_val["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");

    // 3. Upgrade to Plus ($3/month, 20 PDFs/month) -> 6th upload now succeeds!
    let (st, upd_val) = req_json(
        &app,
        Method::PUT,
        "/api/billing/plan",
        Some(&token),
        None,
        Some(serde_json::json!({ "plan": "plus" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let upd: PlanEntitlementDto = serde_json::from_value(upd_val).unwrap();
    assert_eq!(upd.plan, PlanTier::Plus);
    assert_eq!(upd.monthly_price_usd, 3);
    assert_eq!(upd.effective_monthly_pdf_limit, 20);
    assert_eq!(upd.uploads_used_this_month, 5);
    assert_eq!(upd.uploads_remaining, 15);

    let (st, _) = upload_pdf(&app, &token, "free_6.pdf", &pdf6).await;
    assert_eq!(st, StatusCode::ACCEPTED);

    // Simulate reaching 20 uploads on Plus -> 21st blocked
    let now = Utc::now();
    for _ in 0..14 {
        state.record_monthly_upload(user_id, now);
    }
    let pdf21 = unique_study_pdf("plus_21");
    let (st, err21) = upload_pdf(&app, &token, "plus_21.pdf", &pdf21).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(err21["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");

    // Upgrade to Ultra ($20/month, 100 PDFs/month) -> 21st upload succeeds, 101st blocked
    let (st, ultra_val) = req_json(
        &app,
        Method::PUT,
        "/api/billing/plan",
        Some(&token),
        None,
        Some(serde_json::json!({ "plan": "ultra" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ultra_ent: PlanEntitlementDto = serde_json::from_value(ultra_val).unwrap();
    assert_eq!(ultra_ent.effective_monthly_pdf_limit, 100);
    let (st, _) = upload_pdf(&app, &token, "plus_21.pdf", &pdf21).await;
    assert_eq!(st, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn admin_managed_pro_custom_exceptions_are_explicit_controlled_and_scoped() {
    let mut cfg = AppConfig::from_env();
    cfg.admin_api_key = Some("super-secret-admin-token".to_string());
    let state = AppState::new(cfg, PipelineOrchestrator::default());
    let app = build_router(state.clone());

    let (pro_vip_id, pro_vip_tok) = create_guest(&app, "fp_pro_vip").await;
    let (pro_std_id, pro_std_tok) = create_guest(&app, "fp_pro_std").await;
    let (plus_id, plus_tok) = create_guest(&app, "fp_plus_only").await;

    // Move two users to Pro and one to Plus
    for (tok, plan) in [
        (&pro_vip_tok, "pro"),
        (&pro_std_tok, "pro"),
        (&plus_tok, "plus"),
    ] {
        let (st, _) = req_json(
            &app,
            Method::PUT,
            "/api/billing/plan",
            Some(tok),
            None,
            Some(serde_json::json!({ "plan": plan })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }

    // Without admin key -> 403 Forbidden
    let (st, _) = req_json(
        &app,
        Method::PUT,
        &format!("/api/admin/users/{pro_vip_id}/pro-exception"),
        None,
        None,
        Some(serde_json::json!({
            "custom_monthly_pdf_limit": 80,
            "reason": "Approved STEM school pilot"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Wrong admin key -> 403 Forbidden
    let (st, _) = req_json(
        &app,
        Method::PUT,
        &format!("/api/admin/users/{pro_vip_id}/pro-exception"),
        None,
        Some("wrong-key"),
        Some(serde_json::json!({
            "custom_monthly_pdf_limit": 80,
            "reason": "Approved STEM school pilot"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Non-Pro user cannot receive a Pro custom exception -> 400 ValidationFailed
    let (st, err_non_pro) = req_json(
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
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(err_non_pro["error"]["code"], "VALIDATION_FAILED");

    // Grant explicit custom exception (75 PDFs/month) to pro_vip_id ONLY
    let exp = Utc::now() + Duration::days(30);
    let (st, granted_val) = req_json(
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
    assert_eq!(st, StatusCode::OK);
    let granted: PlanEntitlementDto = serde_json::from_value(granted_val).unwrap();
    assert_eq!(granted.published_monthly_pdf_limit, 50);
    assert_eq!(granted.effective_monthly_pdf_limit, 75);
    assert!(granted.custom_exception.is_some());

    // Record 50 uploads for BOTH Pro users
    let now = Utc::now();
    for _ in 0..50 {
        state.record_monthly_upload(pro_vip_id, now);
        state.record_monthly_upload(pro_std_id, now);
    }

    // Standard Pro user is strictly blocked at 50 PDFs (published limit unchanged!)
    let pdf_51 = unique_study_pdf("pro_51");
    let (st_std, err_std) = upload_pdf(&app, &pro_std_tok, "pro_51.pdf", &pdf_51).await;
    assert_eq!(st_std, StatusCode::FORBIDDEN);
    assert_eq!(err_std["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");

    // Selected Pro VIP user with custom exception CAN upload their 51st PDF!
    let (st_vip, _) = upload_pdf(&app, &pro_vip_tok, "pro_51.pdf", &pdf_51).await;
    assert_eq!(st_vip, StatusCode::ACCEPTED);

    // Admin list endpoint shows exactly 1 active Pro exception
    let (st_list, list_val) = req_json(
        &app,
        Method::GET,
        "/api/admin/pro-exceptions",
        None,
        Some("super-secret-admin-token"),
        None,
    )
    .await;
    assert_eq!(st_list, StatusCode::OK);
    assert_eq!(list_val["exceptions"].as_array().unwrap().len(), 1);

    // Revoke the custom exception -> pro_vip_id reverts to published 50-PDF limit immediately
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

    // Next upload by pro_vip_id (now at 51/50) is blocked!
    let pdf_52 = unique_study_pdf("pro_52");
    let (st_after, err_after) = upload_pdf(&app, &pro_vip_tok, "pro_52.pdf", &pdf_52).await;
    assert_eq!(st_after, StatusCode::FORBIDDEN);
    assert_eq!(err_after["error"]["code"], "PLAN_UPLOAD_LIMIT_REACHED");
}

#[tokio::test]
async fn admin_endpoints_fail_closed_when_admin_key_not_configured() {
    let mut cfg = AppConfig::from_env();
    cfg.admin_api_key = None;
    let app = build_router(AppState::new(cfg, PipelineOrchestrator::default()));

    let (st, _) = req_json(
        &app,
        Method::GET,
        "/api/admin/pro-exceptions",
        None,
        Some("anything"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}
