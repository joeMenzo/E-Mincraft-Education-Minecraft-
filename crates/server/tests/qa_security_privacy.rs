//! QA Suite 11 — Security & Privacy Verification (`emc-server`, `emc-pdf`, PRD §11.5 & §14)
//! Tests: upload limits, password zeroization/non-persistence, AES-256-GCM encryption at rest,
//! signed URL expiry/signature verification, AuthZ/IDOR on every endpoint, guest scoping + merge,
//! COPPA under_13 consent, rate limits, delete-my-data 30-day purge, and zero doc content in logs.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use chrono::Utc;
use emc_core::*;
use emc_pdf::{generate_encrypted_test_pdf, generate_photosynthesis_50p_pdf};
use emc_server::routes::build_router;
use emc_server::state::AppState;
use emc_server::storage::{decrypt_blob_aes256gcm, encrypt_blob_aes256gcm};
use tower::ServiceExt;
use uuid::Uuid;

async fn req_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let body = if let Some(v) = body {
        b = b.header(header::CONTENT_TYPE, "application/json");
        Body::from(serde_json::to_vec(&v).unwrap())
    } else {
        Body::empty()
    };
    let resp = app.clone().oneshot(b.body(body).unwrap()).await.unwrap();
    let st = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (st, headers, val)
}

async fn upload_raw(
    app: &axum::Router,
    token: &str,
    filename: &str,
    pdf_bytes: &[u8],
    password: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let boundary = "----SecBound";
    let mut body = Vec::new();
    if let Some(pw) = password {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"password\"\r\n\r\n{pw}\r\n").as_bytes(),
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

async fn guest_user(app: &axum::Router, fp: &str) -> (Uuid, String) {
    let (st, _, v) = req_json(
        app,
        Method::POST,
        "/api/auth/guest",
        None,
        Some(serde_json::json!({"device_fingerprint": fp})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let uid = Uuid::parse_str(v["user_id"].as_str().unwrap()).unwrap();
    let tok = v["access_token"].as_str().unwrap().to_string();
    (uid, tok)
}

#[tokio::test]
async fn sec_fr101_upload_over_50mb_rejected_with_413_sign_envelope() {
    let app = build_router(AppState::default());
    let (_, token) = guest_user(&app, "fp_50mb").await;
    let oversized = vec![b'A'; 52_428_801]; // 50 MiB + 1 byte
    let (st, v) = upload_raw(&app, &token, "huge.pdf", &oversized, None).await;
    assert_eq!(st, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(v["error"]["code"], "DOCUMENT_TOO_LARGE");
}

#[tokio::test]
async fn sec_fr104_pdf_password_never_persisted_in_state_or_responses() {
    let state = AppState::default();
    let app = build_router(state.clone());
    let (_, token) = guest_user(&app, "fp_pw").await;
    let secret_pw = "SuperSecretPdfPassphrase_9981";
    let enc_pdf = generate_encrypted_test_pdf(secret_pw);
    let (st, v) = upload_raw(&app, &token, "secret.pdf", &enc_pdf, Some(secret_pw)).await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let doc_id = v["document_id"].as_str().unwrap();

    // Ensure password never appears in DocumentRecord debug dump, manifest, or SSE frames
    let doc_dbg = format!("{:?}", state.inner.documents.read().get(doc_id));
    assert!(
        !doc_dbg.contains(secret_pw),
        "PDF password leaked into DocumentRecord!"
    );
    let sse_dbg = format!("{:?}", state.inner.sse_events.read().get(doc_id));
    assert!(
        !sse_dbg.contains(secret_pw),
        "PDF password leaked into SSE frames!"
    );
}

#[test]
fn sec_s11_5_aes256gcm_encryption_at_rest_and_unique_random_nonces() {
    let kek = [0x42u8; 32];
    let pt = b"%PDF-1.5 confidential student textbook bytes";
    let (ct1, nonce1) = encrypt_blob_aes256gcm(&kek, "doc_same_id", pt).unwrap();
    let (_ct2, nonce2) = encrypt_blob_aes256gcm(&kek, "doc_same_id", pt).unwrap();
    assert_ne!(ct1, pt, "Ciphertext must not equal plaintext");
    assert_eq!(decrypt_blob_aes256gcm(&kek, &nonce1, &ct1).unwrap(), pt);
    // ADR-001: AES-256-GCM MUST use a random 96-bit nonce on each encryption (nonce reuse breaks GCM!)
    assert_ne!(
        nonce1, nonce2,
        "SEC / ADR-001: encrypt_blob_aes256gcm reused the exact same 96-bit nonce for the same document_id!"
    );
}

#[tokio::test]
async fn sec_s11_5_signed_export_url_must_enforce_signature_and_expiry() {
    let app = build_router(AppState::default());
    let (_, token) = guest_user(&app, "fp_exp").await;
    let (st, up) = upload_raw(
        &app,
        &token,
        "photo.pdf",
        &generate_photosynthesis_50p_pdf(),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let wid = up["world_id"].as_str().unwrap();

    let (st_e, _, ev) = req_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{wid}/export"),
        Some(&token),
        Some(serde_json::json!({"kind": "study_sheet_md"})),
    )
    .await;
    assert_eq!(st_e, StatusCode::OK);
    let url = ev["url"].as_str().unwrap();
    let path_only = url
        .find("/api/")
        .map(|i| &url[i..])
        .expect("export URL must contain /api/")
        .split('?')
        .next()
        .unwrap();

    // 1. Missing sig & expires MUST be rejected (403/401)
    let (st_nosig, _, _) = req_json(&app, Method::GET, path_only, None, None).await;
    assert!(
        st_nosig == StatusCode::FORBIDDEN || st_nosig == StatusCode::UNAUTHORIZED,
        "SEC §11.5: Unsigned export URL downloaded with HTTP {st_nosig}!"
    );

    // 2. Expired timestamp MUST be rejected
    let expired_uri = format!("{path_only}?expires=1&sig=00000000000000000000000000000000");
    let (st_exp, _, _) = req_json(&app, Method::GET, &expired_uri, None, None).await;
    assert!(
        st_exp == StatusCode::FORBIDDEN || st_exp == StatusCode::UNAUTHORIZED,
        "SEC §11.5: Expired/tampered signed export URL downloaded with HTTP {st_exp}!"
    );
}

#[tokio::test]
async fn sec_authz_idor_all_world_progress_ku_quiz_sse_endpoints_reject_other_user() {
    let state = AppState::default();
    let app = build_router(state.clone());

    let (_uid_a, token_a) = guest_user(&app, "fp_alice").await;
    let (_uid_b, token_b) = guest_user(&app, "fp_bob").await;

    let (st, up) = upload_raw(
        &app,
        &token_a,
        "alice_notes.pdf",
        &generate_photosynthesis_50p_pdf(),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let doc_a = up["document_id"].as_str().unwrap();
    let world_a = up["world_id"].as_str().unwrap();
    let ku_a = state
        .inner
        .kus
        .read()
        .values()
        .find(|k| k.document_id == doc_a)
        .unwrap()
        .id
        .clone();
    let qz_a = state.inner.kus.read().get(&ku_a).unwrap().quiz_ids[0].clone();

    // Bob MUST NOT be able to read or mutate Alice's private world, progress, SSE, KUs, or quizzes!
    let forbidden_checks = vec![
        (Method::GET, format!("/api/documents/{doc_a}/events"), None),
        (Method::GET, format!("/api/worlds/{world_a}/manifest"), None),
        (
            Method::GET,
            format!("/api/worlds/{world_a}/regions/r1"),
            None,
        ),
        (Method::GET, format!("/api/worlds/{world_a}/progress"), None),
        (
            Method::PUT,
            format!("/api/worlds/{world_a}/progress"),
            Some(
                serde_json::to_value(ProgressSyncRequest {
                    base_revision: 1,
                    client_timestamp: Utc::now(),
                    position: None,
                    yaw_pitch: None,
                    hotbar: None,
                    placed_blocks: None,
                    settings: None,
                    events: vec![],
                })
                .unwrap(),
            ),
        ),
        (
            Method::GET,
            format!("/api/worlds/{world_a}/advancements"),
            None,
        ),
        (
            Method::GET,
            format!("/api/worlds/{world_a}/reviews/due"),
            None,
        ),
        (Method::GET, format!("/api/kus/{ku_a}"), None),
        (Method::GET, format!("/api/kus/{ku_a}/mindmap"), None),
        (Method::GET, format!("/api/quizzes/{qz_a}"), None),
    ];

    let mut idor_leaks = Vec::new();
    for (method, uri, body) in forbidden_checks {
        let (status, _, _) = req_json(&app, method.clone(), &uri, Some(&token_b), body).await;
        if status != StatusCode::FORBIDDEN && status != StatusCode::NOT_FOUND {
            idor_leaks.push(format!("{method} {uri} -> HTTP {status}"));
        }
    }
    assert!(
        idor_leaks.is_empty(),
        "S0 IDOR / Broken AuthZ! User B accessed User A's private resources:\n{}",
        idor_leaks.join("\n")
    );
}

#[tokio::test]
async fn sec_fr1001_guest_token_scoping_merge_and_coppa_under13_gate() {
    let app = build_router(AppState::default());
    let (uid, token) = guest_user(&app, "fp_merge").await;

    // Upload a world as guest
    let (st, _) = upload_raw(
        &app,
        &token,
        "guest_world.pdf",
        &generate_photosynthesis_50p_pdf(),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);

    // under_13 without guardian_consent_token MUST be rejected (403)
    let (st_minor, _, _) = req_json(
        &app,
        Method::POST,
        "/api/auth/merge",
        Some(&token),
        Some(serde_json::json!({
            "method": "email",
            "email": "minor@example.com",
            "password": "LongEnoughPassword123!",
            "age_bracket": "under_13"
        })),
    )
    .await;
    assert_eq!(st_minor, StatusCode::FORBIDDEN);

    // Merge with guardian_consent_token succeeds and preserves user_id + worlds
    let (st_ok, _, merged) = req_json(
        &app,
        Method::POST,
        "/api/auth/merge",
        Some(&token),
        Some(serde_json::json!({
            "method": "email",
            "email": "learner@example.com",
            "password": "LongEnoughPassword123!",
            "age_bracket": "under_13",
            "guardian_consent_token": "consent_tok_verified"
        })),
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
    assert_eq!(merged["user_id"].as_str(), Some(uid.to_string().as_str()));
    let new_tok = merged["access_token"].as_str().unwrap();

    let (st_w, _, worlds) = req_json(&app, Method::GET, "/api/worlds", Some(new_tok), None).await;
    assert_eq!(st_w, StatusCode::OK);
    assert_eq!(worlds.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn sec_rate_limits_enforced_with_429_and_retry_after() {
    let app = build_router(AppState::default());
    let (_, token) = guest_user(&app, "fp_rl").await;
    let (st, _) = upload_raw(
        &app,
        &token,
        "rl.pdf",
        &generate_photosynthesis_50p_pdf(),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);

    // Ask the Librarian limit: 10/min -> 11th request MUST return 429 RATE_LIMITED + Retry-After
    for _ in 0..10 {
        let (s, _, _) = req_json(
            &app,
            Method::POST,
            "/api/kus/ku_photosynthesis_light_reactions/ask",
            Some(&token),
            Some(serde_json::json!({"question": "What are thylakoids?"})),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
    }
    let (s11, hdr11, v11) = req_json(
        &app,
        Method::POST,
        "/api/kus/ku_photosynthesis_light_reactions/ask",
        Some(&token),
        Some(serde_json::json!({"question": "Rate limit check"})),
    )
    .await;
    assert_eq!(s11, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(v11["error"]["code"], "RATE_LIMITED");
    assert!(hdr11.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn sec_s11_5_delete_my_data_schedules_30day_purge_and_blocks_deleted_world_access() {
    let state = AppState::default();
    let app = build_router(state.clone());
    let (uid, token) = guest_user(&app, "fp_del").await;
    let (st, up) = upload_raw(
        &app,
        &token,
        "del.pdf",
        &generate_photosynthesis_50p_pdf(),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let doc_id = up["document_id"].as_str().unwrap();
    let wid = up["world_id"].as_str().unwrap();

    let (st_del, _, _) = req_json(
        &app,
        Method::DELETE,
        "/api/users/me/data",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st_del, StatusCode::ACCEPTED);

    // Source blob immediately wiped, 30-day purge_after scheduled
    let d = state.inner.documents.read().get(doc_id).cloned().unwrap();
    assert!(d.encrypted_blob.is_none());
    assert!(d.deleted_at.is_some());
    assert!(d.purge_after.is_some());
    let u = state.inner.users.read().get(&uid).cloned().unwrap();
    assert!(u.deleted_at.is_some());
    assert!((u.purge_after.unwrap() - u.deleted_at.unwrap()).num_days() == 30);

    // Deleted world MUST NOT be accessible via /progress or /regions/r1!
    let (st_prog, _, _) = req_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{wid}/progress"),
        Some(&token),
        None,
    )
    .await;
    assert!(
        st_prog == StatusCode::NOT_FOUND || st_prog == StatusCode::UNAUTHORIZED,
        "SEC §11.5: Deleted user's world progress remained accessible with HTTP {st_prog}!"
    );
}

#[test]
fn sec_s11_5_redaction_helper_strips_document_content() {
    let raw_pdf_excerpt = "Confidential thesis paragraph on thylakoid proton pumps.";
    let redacted = emc_server::telemetry::redact_sensitive(raw_pdf_excerpt);
    assert!(!redacted.contains("thylakoid"));
    assert_eq!(redacted, "[REDACTED_CONTENT]");
}
