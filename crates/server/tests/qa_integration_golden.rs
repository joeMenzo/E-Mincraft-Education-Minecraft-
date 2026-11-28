//! QA Suite 5 — Integration Tests (Golden Path + Full §13 Edge Cases)
//! Covers PRD §17 DoD items 1–15, FR-101..107, FR-205, FR-301..306, FR-402, FR-601..603,
//! FR-701..705, FR-801..806, FR-901..904, FR-1001..1003.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use chrono::Utc;
use emc_core::*;
use emc_pdf::{
    generate_corrupt_pdf, generate_encrypted_test_pdf, generate_golden_50p_42sec_pdf,
    generate_mini_150w_pdf, generate_non_english_es_pdf, generate_non_pdf_bytes,
    generate_non_text_blueprint_pdf, generate_over_300_pages_pdf, generate_photosynthesis_50p_pdf,
    generate_scanned_image_only_pdf, generate_textbook_96p_42sec_pdf,
};
use emc_server::routes::build_router;
use emc_server::state::AppState;
use std::time::Instant;
use tower::ServiceExt;
use uuid::Uuid;

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    clock_offset_secs: Option<i64>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if let Some(off) = clock_offset_secs {
        b = b.header("x-emc-debug-clock-offset-secs", off.to_string());
    }
    let body = if let Some(v) = body {
        b = b.header(header::CONTENT_TYPE, "application/json");
        Body::from(serde_json::to_vec(&v).unwrap())
    } else {
        Body::empty()
    };
    let resp = app.clone().oneshot(b.body(body).unwrap()).await.unwrap();
    let st = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (st, val)
}

async fn upload_pdf(
    app: &axum::Router,
    token: &str,
    filename: &str,
    pdf_bytes: &[u8],
    extra_fields: &[(&str, &str)],
) -> (StatusCode, serde_json::Value) {
    let boundary = "----QaIntBound";
    let mut body = Vec::new();
    for (k, v) in extra_fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(pdf_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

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
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (st, val)
}

async fn new_guest(app: &axum::Router) -> String {
    let (st, v) = send_json(
        app,
        Method::POST,
        "/api/auth/guest",
        None,
        None,
        Some(serde_json::json!({"device_fingerprint": Uuid::new_v4().to_string()})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    v["access_token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn dod01_dod02_50p_42sec_and_96p_42sec_and_mini_150w_builds() {
    let app = build_router(AppState::default());
    let token = new_guest(&app).await;

    // 1. 50-page / 42-section PDF -> 100% coverage, 128x128 world, spawn <= 60s
    let t0 = Instant::now();
    let (st50, v50) = upload_pdf(
        &app,
        &token,
        "golden_50p_42sec.pdf",
        &generate_golden_50p_42sec_pdf(),
        &[],
    )
    .await;
    assert_eq!(st50, StatusCode::ACCEPTED);
    assert!(t0.elapsed().as_secs() <= 60, "NFR-01 spawn must be <= 60s");
    let wid50 = v50["world_id"].as_str().unwrap();
    let (stm, man50_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid50}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(stm, StatusCode::OK);
    let man50: WorldManifest = serde_json::from_value(man50_val).unwrap();
    assert_eq!(man50.coverage.sections_total, 42);
    assert_eq!(man50.coverage.covered, 42);
    assert_eq!((man50.size.x, man50.size.z, man50.size.y), (128, 128, 64));
    assert!(man50.validation.all_kus_placed && man50.validation.all_reachable);

    // 2. 96-page dense textbook PDF -> 42/42 coverage + exclusions
    let (st96, v96) = upload_pdf(
        &app,
        &token,
        "textbook_96p_42sec.pdf",
        &generate_textbook_96p_42sec_pdf(),
        &[],
    )
    .await;
    assert_eq!(st96, StatusCode::ACCEPTED);
    let wid96 = v96["world_id"].as_str().unwrap();
    let (_, man96_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid96}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    let man96: WorldManifest = serde_json::from_value(man96_val).unwrap();
    assert_eq!(man96.coverage.pages_total, Some(96));
    assert_eq!(man96.coverage.sections_total, 42);
    assert_eq!(man96.coverage.covered, 42);
    assert!(man96.coverage.exclusions.len() >= 3);

    // 3. 150-word Mini World -> >= 100x100 with friendly notice (FR-301 AC)
    let (stm_up, vm) = upload_pdf(
        &app,
        &token,
        "mini_150w.pdf",
        &generate_mini_150w_pdf(),
        &[],
    )
    .await;
    assert_eq!(stm_up, StatusCode::ACCEPTED);
    let wid_mini = vm["world_id"].as_str().unwrap();
    let (_, mini_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid_mini}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    let mini: WorldManifest = serde_json::from_value(mini_val).unwrap();
    assert_eq!((mini.size.x, mini.size.z, mini.size.y), (100, 100, 64));
    assert!(mini.mini_world);
    assert_eq!(mini.mini_world_notice.as_deref(), Some(MINI_WORLD_NOTICE));
}

#[tokio::test]
async fn fr101_fr103_fr104_s13_upload_edge_cases_all_handled_honestly() {
    let app = build_router(AppState::default());
    let token = new_guest(&app).await;

    // 1. Corrupt PDF -> 422 CORRUPT_OR_INVALID_PDF
    let (st_c, v_c) = upload_pdf(&app, &token, "corrupt.pdf", &generate_corrupt_pdf(), &[]).await;
    assert_eq!(st_c, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_c["error"]["code"], "CORRUPT_OR_INVALID_PDF");

    // 2. Non-PDF -> 422 CORRUPT_OR_INVALID_PDF
    let (st_np, v_np) = upload_pdf(
        &app,
        &token,
        "not_a_pdf.txt",
        &generate_non_pdf_bytes(),
        &[],
    )
    .await;
    assert_eq!(st_np, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_np["error"]["code"], "CORRUPT_OR_INVALID_PDF");

    // 3. >300 pages -> 422 PAGE_LIMIT_EXCEEDED (never silent truncation!)
    let (st_p, v_p) = upload_pdf(
        &app,
        &token,
        "over_300_pages.pdf",
        &generate_over_300_pages_pdf(),
        &[],
    )
    .await;
    assert_eq!(st_p, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_p["error"]["code"], "PAGE_LIMIT_EXCEEDED");

    // 4. Scanned image-only (OCR disabled by default) -> 422 SCANNED_PDF_OCR_UNAVAILABLE
    let (st_sc, v_sc) = upload_pdf(
        &app,
        &token,
        "scanned.pdf",
        &generate_scanned_image_only_pdf(),
        &[],
    )
    .await;
    assert_eq!(st_sc, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_sc["error"]["code"], "SCANNED_PDF_OCR_UNAVAILABLE");

    // 5. Non-text blueprint -> 422 NON_TEXT_DOCUMENT
    let (st_bp, v_bp) = upload_pdf(
        &app,
        &token,
        "blueprint.pdf",
        &generate_non_text_blueprint_pdf(),
        &[],
    )
    .await;
    assert_eq!(st_bp, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_bp["error"]["code"], "NON_TEXT_DOCUMENT");

    // 6. Password-protected PDF: missing password -> PASSWORD_REQUIRED; wrong -> INVALID_PDF_PASSWORD; right -> 202
    let enc = generate_encrypted_test_pdf("open-sesame");
    let (st_e0, v_e0) = upload_pdf(&app, &token, "enc.pdf", &enc, &[]).await;
    assert_eq!(st_e0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_e0["error"]["code"], "PASSWORD_REQUIRED");

    let (st_e1, v_e1) = upload_pdf(&app, &token, "enc.pdf", &enc, &[("password", "wrong")]).await;
    assert_eq!(st_e1, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v_e1["error"]["code"], "INVALID_PDF_PASSWORD");

    let (st_e2, _) = upload_pdf(
        &app,
        &token,
        "enc.pdf",
        &enc,
        &[("password", "open-sesame")],
    )
    .await;
    assert_eq!(st_e2, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn fr303_server_patch_reroll_decoration_must_preserve_ku_placements_and_theme() {
    let app = build_router(AppState::default());
    let token = new_guest(&app).await;

    let (st, up) = upload_pdf(
        &app,
        &token,
        "photo.pdf",
        &generate_photosynthesis_50p_pdf(),
        &[("theme_override", "crystal_caves_labs")],
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let wid = up["world_id"].as_str().unwrap();

    let (_, man_before_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    let man_before: WorldManifest = serde_json::from_value(man_before_val).unwrap();

    let (st_p, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/worlds/{wid}"),
        Some(&token),
        None,
        Some(serde_json::json!({"reroll_decoration": true})),
    )
    .await;
    assert_eq!(st_p, StatusCode::OK);

    let (_, man_after_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    let man_after: WorldManifest = serde_json::from_value(man_after_val).unwrap();

    assert_eq!(
        man_before.placements, man_after.placements,
        "FR-303: Decoration re-roll MUST NOT move or alter curriculum placements!"
    );
    assert_eq!(
        man_before.theme, man_after.theme,
        "FR-303: Decoration re-roll must preserve world theme"
    );
}

#[tokio::test]
#[ignore = "BUG-010: Non-English upload rejects with 400 immediately instead of confirmation + retry flow (crates/pipeline/src/orchestrator.rs:207)"]
async fn fr106_non_english_pdf_returns_confirmation_flow_and_retry_builds() {
    // PRD FR-106 / CONTRACTS §4: Non-English PDF pauses for confirmation, stores doc & SSE
    // `language_confirmation_required`, and `/retry?force_english_teach=true` proceeds!
    let app = build_router(AppState::default());
    let token = new_guest(&app).await;

    let (st, val) = upload_pdf(
        &app,
        &token,
        "spanish_bio.pdf",
        &generate_non_english_es_pdf(),
        &[],
    )
    .await;
    assert_eq!(
        st,
        StatusCode::ACCEPTED,
        "FR-106: Non-English PDF should accept and pause via SSE language_confirmation_required, got {st}: {val}"
    );
    let doc_id = val["document_id"].as_str().unwrap();
    let (st_retry, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/documents/{doc_id}/retry?force_english_teach=true"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_retry, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn dod04_dod15_free_roam_and_codex_tab_memory_and_guardian_gate() {
    let state = AppState::default();
    let app = build_router(state.clone());
    let token = new_guest(&app).await;

    let (st, up) = upload_pdf(
        &app,
        &token,
        "photo.pdf",
        &generate_photosynthesis_50p_pdf(),
        &[],
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let wid = up["world_id"].as_str().unwrap().to_string();

    // Guardian blocked below Diamond Pickaxe (403 GUARDIAN_REQUIRES_DIAMOND_PICKAXE)
    let (st_g, v_g) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{wid}/guardian"),
        Some(&token),
        None,
        Some(serde_json::json!({"action": "start"})),
    )
    .await;
    assert_eq!(st_g, StatusCode::FORBIDDEN);
    assert_eq!(v_g["error"]["code"], "GUARDIAN_REQUIRES_DIAMOND_PICKAXE");

    // Insight crystal blocked below Iron Pickaxe
    let (st_c, v_c) = send_json(
        &app,
        Method::PUT,
        &format!("/api/worlds/{wid}/progress"),
        Some(&token),
        None,
        Some(
            serde_json::to_value(ProgressSyncRequest {
                base_revision: 1,
                client_timestamp: Utc::now(),
                position: None,
                yaw_pitch: None,
                hotbar: None,
                placed_blocks: None,
                settings: None,
                events: vec![
                    GameplayEvent {
                        event_id: Uuid::now_v7(),
                        event_type: GameplayEventType::BlockBroken,
                        at: Some([10, 34, 10]),
                        block: Some("insight_crystal".to_string()),
                        ku_id: None,
                        region_id: Some("r1".to_string()),
                        tab: None,
                        value: None,
                        local_hour: None,
                    },
                    GameplayEvent {
                        event_id: Uuid::now_v7(),
                        event_type: GameplayEventType::BlockBroken,
                        at: Some([28, 33, 14]),
                        block: Some("knowledge_ore".to_string()),
                        ku_id: Some("ku_photosynthesis_light_reactions".to_string()),
                        region_id: Some("r1".to_string()),
                        tab: None,
                        value: None,
                        local_hour: None,
                    },
                    GameplayEvent {
                        event_id: Uuid::now_v7(),
                        event_type: GameplayEventType::PopupTabChanged,
                        at: None,
                        block: None,
                        ku_id: Some("ku_photosynthesis_light_reactions".to_string()),
                        region_id: None,
                        tab: Some(PopupTab::Quiz),
                        value: None,
                        local_hour: None,
                    },
                    GameplayEvent {
                        event_id: Uuid::now_v7(),
                        event_type: GameplayEventType::FreeRoamToggled,
                        at: None,
                        block: None,
                        ku_id: None,
                        region_id: None,
                        tab: None,
                        value: Some(true),
                        local_hour: None,
                    },
                ],
            })
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(st_c, StatusCode::OK);
    let sync: ProgressSyncResponse = serde_json::from_value(v_c).unwrap();
    assert_eq!(
        sync.outcomes[0].rejected_reason.as_deref(),
        Some("INSIGHT_CRYSTAL_REQUIRES_IRON")
    );
    // Codex tab memory persisted
    assert_eq!(
        sync.progress
            .ku_states
            .get("ku_photosynthesis_light_reactions")
            .unwrap()
            .last_active_tab,
        PopupTab::Quiz
    );
    // Free Roam unlocks r2 immediately (FR-306)
    let (st_r2, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid}/regions/r2"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_r2, StatusCode::OK);
}
