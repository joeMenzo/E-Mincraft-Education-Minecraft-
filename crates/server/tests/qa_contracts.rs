//! QA Suite 4 — Contract & Wire Validation (`emc-server`, `docs/openapi.yaml`, `docs/CONTRACTS.md`)
//! Validates every endpoint against `docs/openapi.yaml`, SSE event taxonomy, sign error envelopes,
//! Mind Map `{available:false, reason}` contract, quiz answer stripping, AI disclosure, and export formats.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use emc_core::*;
use emc_pdf::{generate_narrative_prose_pdf, generate_photosynthesis_50p_pdf};
use emc_server::routes::build_router;
use emc_server::state::AppState;
use tower::ServiceExt;

const OPENAPI_YAML: &str = include_str!("../../../docs/openapi.yaml");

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
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, headers, val)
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

async fn guest_token(app: &axum::Router) -> String {
    let (st, _, v) = req_json(
        app,
        Method::POST,
        "/api/auth/guest",
        None,
        Some(serde_json::json!({"device_fingerprint": "qa_contract_fp"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    v["access_token"].as_str().unwrap().to_string()
}

fn assert_sign_error_envelope(val: &serde_json::Value, expected_http: u16, expected_code: &str) {
    let err = val
        .get("error")
        .expect("SignErrorEnvelope must wrap `error`");
    assert_eq!(err["code"].as_str(), Some(expected_code));
    assert_eq!(err["http_status"].as_u64(), Some(u64::from(expected_http)));
    assert!(
        !err["sign_title"].as_str().unwrap_or("").is_empty(),
        "sign_title must be non-empty"
    );
    assert!(
        !err["sign_body"].as_str().unwrap_or("").is_empty(),
        "sign_body must be non-empty"
    );
    assert!(err["retryable"].is_boolean());
    assert!(!err["trace_id"].as_str().unwrap_or("").is_empty());
}

#[tokio::test]
async fn contract_openapi_yaml_all_documented_paths_exist_and_serve_schema() {
    let state = AppState::default();
    let app = build_router(state);

    // 1. Verify /api/openapi.yaml matches committed docs/openapi.yaml byte-for-byte
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/openapi.yaml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let served = String::from_utf8(
        to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert_eq!(served, OPENAPI_YAML);

    // 2. Parse all paths declared in openapi.yaml and verify router never returns 405 Method Not Allowed
    let documented_ops: &[(&str, Method)] = &[
        ("/api/documents", Method::POST),
        ("/api/documents/doc_missing", Method::DELETE),
        ("/api/documents/doc_missing/events", Method::GET),
        ("/api/documents/doc_missing/restore", Method::POST),
        ("/api/documents/doc_missing/retry", Method::POST),
        ("/api/worlds", Method::GET),
        ("/api/worlds/w_missing", Method::PATCH),
        ("/api/worlds/w_missing/manifest", Method::GET),
        ("/api/worlds/w_missing/regions/r1", Method::GET),
        ("/api/worlds/w_missing/progress", Method::GET),
        ("/api/worlds/w_missing/progress", Method::PUT),
        ("/api/worlds/w_missing/advancements", Method::GET),
        ("/api/worlds/w_missing/guardian", Method::POST),
        ("/api/worlds/w_missing/export", Method::POST),
        ("/api/worlds/w_missing/reviews/due", Method::GET),
        ("/api/kus/ku_missing", Method::GET),
        ("/api/kus/ku_missing/simplify", Method::POST),
        ("/api/kus/ku_missing/mindmap", Method::GET),
        ("/api/kus/ku_missing/ask", Method::POST),
        ("/api/quizzes/qz_missing", Method::GET),
        ("/api/quizzes/qz_missing/attempts", Method::POST),
        ("/api/auth/guest", Method::POST),
        ("/api/auth/merge", Method::POST),
        ("/api/plans", Method::GET),
        ("/api/billing/me", Method::GET),
        ("/api/billing/plan", Method::PUT),
        ("/api/admin/pro-exceptions", Method::GET),
        ("/api/users/me/data", Method::DELETE),
        ("/api/events", Method::POST),
    ];

    for (path, _) in documented_ops {
        let openapi_key = path
            .replace("doc_missing", "{id}")
            .replace("w_missing", "{id}")
            .replace("ku_missing", "{id}")
            .replace("qz_missing", "{id}")
            .replace("/r1", "/{rid}");
        assert!(
            OPENAPI_YAML.contains(&format!("  {openapi_key}:")),
            "openapi.yaml missing expected path {openapi_key}"
        );
    }

    let token = guest_token(&app).await;
    for (path, method) in documented_ops {
        if *path == "/api/auth/guest" || *path == "/api/documents" || *path == "/api/users/me/data"
        {
            continue;
        }
        let body = if *method == Method::POST || *method == Method::PUT || *method == Method::PATCH
        {
            Some(serde_json::json!({}))
        } else {
            None
        };
        let (st, _, _) = req_json(&app, method.clone(), path, Some(&token), body).await;
        assert_ne!(
            st,
            StatusCode::METHOD_NOT_ALLOWED,
            "Route {method} {path} returned 405 Method Not Allowed"
        );
    }
}

#[tokio::test]
async fn contract_sse_event_taxonomy_ordering_and_last_event_id_replay() {
    let state = AppState::default();
    let app = build_router(state);
    let token = guest_token(&app).await;

    let boundary = "----SseContract";
    let body = multipart_pdf(boundary, "photo.pdf", &generate_photosynthesis_50p_pdf());
    let up = app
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
    assert_eq!(up.status(), StatusCode::ACCEPTED);
    let accepted: UploadAcceptedDto =
        serde_json::from_slice(&to_bytes(up.into_body(), usize::MAX).await.unwrap()).unwrap();

    let sse = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&accepted.events_url)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse.status(), StatusCode::OK);
    let ct = sse
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.contains("text/event-stream"));

    let raw = String::from_utf8(
        to_bytes(sse.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    let pos_spawn = raw.find("event: spawn_ready").expect("spawn_ready present");
    let pos_region = raw
        .find("event: region_ready")
        .expect("region_ready present");
    let pos_done = raw
        .find("event: build_complete")
        .expect("build_complete present");
    assert!(
        pos_spawn < pos_region && pos_region < pos_done,
        "CONTRACTS §4 ordering violated: spawn_ready < region_ready < build_complete"
    );

    // Extract first event id and verify Last-Event-ID replay skips it
    let first_id = raw
        .lines()
        .find_map(|l| l.strip_prefix("id:"))
        .map(str::trim)
        .expect("SSE frames must carry id:");
    let replay = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&accepted.events_url)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("last-event-id", first_id)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let replay_raw = String::from_utf8(
        to_bytes(replay.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !replay_raw.contains(&format!("id: {first_id}")),
        "Last-Event-ID replay must skip already-received event {first_id}"
    );
    assert!(replay_raw.contains("event: build_complete"));
}

#[tokio::test]
async fn contract_error_envelopes_401_403_404_409_422() {
    let state = AppState::default();
    let app = build_router(state);

    // 401 UNAUTHENTICATED
    let (st401, _, v401) = req_json(&app, Method::GET, "/api/worlds", None, None).await;
    assert_eq!(st401, StatusCode::UNAUTHORIZED);
    assert_sign_error_envelope(&v401, 401, "UNAUTHENTICATED");

    let token = guest_token(&app).await;

    // 404 NOT_FOUND
    let (st404, _, v404) = req_json(
        &app,
        Method::GET,
        "/api/worlds/w_does_not_exist/manifest",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st404, StatusCode::NOT_FOUND);
    assert_sign_error_envelope(&v404, 404, "NOT_FOUND");

    // 422 CORRUPT_OR_INVALID_PDF
    let boundary = "----Err422";
    let body = multipart_pdf(boundary, "bad.txt", b"not a pdf");
    let r422 = app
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
    assert_eq!(r422.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let v422: serde_json::Value =
        serde_json::from_slice(&to_bytes(r422.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_sign_error_envelope(&v422, 422, "CORRUPT_OR_INVALID_PDF");

    // 400 VALIDATION_FAILED on empty analytics batch
    let (st400, _, v400) = req_json(
        &app,
        Method::POST,
        "/api/events",
        Some(&token),
        Some(serde_json::json!({"events": []})),
    )
    .await;
    assert_eq!(st400, StatusCode::BAD_REQUEST);
    assert_sign_error_envelope(&v400, 400, "VALIDATION_FAILED");
}

#[tokio::test]
async fn contract_fr603_mindmap_skip_payload_and_quiz_answer_stripping_and_ai_disclosure() {
    let state = AppState::default();
    let app = build_router(state.clone());
    let token = guest_token(&app).await;

    // Upload narrative PDF -> verify exact `{available: false, reason}` wire payload (FR-603)
    let boundary = "----NarrContract";
    let up = app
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
                .body(Body::from(multipart_pdf(
                    boundary,
                    "narrative.pdf",
                    &generate_narrative_prose_pdf(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(up.status(), StatusCode::ACCEPTED);
    let accepted: UploadAcceptedDto =
        serde_json::from_slice(&to_bytes(up.into_body(), usize::MAX).await.unwrap()).unwrap();

    let ku_id = state
        .inner
        .kus
        .read()
        .values()
        .find(|k| k.document_id == accepted.document_id)
        .unwrap()
        .id
        .clone();

    let (st_mm, _, mm_val) = req_json(
        &app,
        Method::GET,
        &format!("/api/kus/{ku_id}/mindmap"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st_mm, StatusCode::OK);
    let obj = mm_val.as_object().expect("JSON object");
    assert_eq!(
        obj.len(),
        2,
        "Skipped mindmap must have NO extra properties"
    );
    assert_eq!(obj.get("available"), Some(&serde_json::Value::Bool(false)));
    assert!(obj.get("reason").and_then(|v| v.as_str()).is_some());

    // Verify GET /api/quizzes/{id} strips correct_index & explanations (CONTRACTS §3)
    let qid = state.inner.kus.read().get(&ku_id).unwrap().quiz_ids[0].clone();
    let (st_q, _, q_val) = req_json(
        &app,
        Method::GET,
        &format!("/api/quizzes/{qid}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st_q, StatusCode::OK);
    let item0 = &q_val["items"][0];
    assert!(
        item0.get("correct_index").is_none(),
        "GET /api/quizzes must omit correct_index"
    );
    assert!(
        item0.get("explanations").is_none(),
        "GET /api/quizzes must omit explanations"
    );

    // Verify AI disclosure present on KU, Advancements, Librarian, and Study Sheet export
    let (_, _, ku_val) = req_json(
        &app,
        Method::GET,
        &format!("/api/kus/{ku_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(ku_val["ai_disclosure"].as_str(), Some(AI_DISCLOSURE_TEXT));

    let (_, _, adv_val) = req_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{}/advancements", accepted.world_id),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(adv_val.as_array().unwrap().len(), 22);
    for adv in adv_val.as_array().unwrap() {
        assert_eq!(adv["ai_disclosure"].as_str(), Some(AI_DISCLOSURE_TEXT));
    }

    let (_, _, ask_val) = req_json(
        &app,
        Method::POST,
        &format!("/api/kus/{ku_id}/ask"),
        Some(&token),
        Some(serde_json::json!({"question": "What happened in the orchard?"})),
    )
    .await;
    assert_eq!(ask_val["ai_disclosure"].as_str(), Some(AI_DISCLOSURE_TEXT));
}

#[tokio::test]
#[ignore = "BUG-009: Server Certificate/MindmapPng exports lack IDAT/IEND and StudySheetPdf returns Markdown instead of PDF (crates/server/src/services.rs:969)"]
async fn contract_fr1201_fr1202_exports_must_produce_valid_png_and_pdf_bytes() {
    // Verifies exported MindmapPng has valid PNG IEND terminator and StudySheetPdf returns application/pdf (`%PDF-`)!
    let state = AppState::default();
    let app = build_router(state);
    let token = guest_token(&app).await;

    let boundary = "----ExpFmt";
    let up = app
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
                .body(Body::from(multipart_pdf(
                    boundary,
                    "photo.pdf",
                    &generate_photosynthesis_50p_pdf(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    let accepted: UploadAcceptedDto =
        serde_json::from_slice(&to_bytes(up.into_body(), usize::MAX).await.unwrap()).unwrap();

    // 1. MindmapPng must be a complete valid PNG (magic + IDAT + IEND)
    let (st_png, _, png_meta) = req_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{}/export", accepted.world_id),
        Some(&token),
        Some(serde_json::json!({"kind": "mindmap_png"})),
    )
    .await;
    assert_eq!(st_png, StatusCode::OK);
    let png_url = png_meta["url"].as_str().unwrap();
    let png_path = png_url
        .find("/api/")
        .map(|i| &png_url[i..])
        .expect("export URL must contain /api/ path");
    let png_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(png_path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let png_bytes = to_bytes(png_resp.into_body(), usize::MAX).await.unwrap();
    assert!(
        png_bytes.windows(4).any(|w| w == b"IDAT") && png_bytes.windows(4).any(|w| w == b"IEND"),
        "Exported MindmapPng is corrupt/truncated (missing IDAT and IEND chunks)"
    );

    // 2. StudySheetPdf must return application/pdf starting with %PDF-
    let (st_pdf, _, pdf_meta) = req_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{}/export", accepted.world_id),
        Some(&token),
        Some(serde_json::json!({"kind": "study_sheet_pdf"})),
    )
    .await;
    assert_eq!(st_pdf, StatusCode::OK);
    let pdf_url = pdf_meta["url"].as_str().unwrap();
    let pdf_path = pdf_url
        .find("/api/")
        .map(|i| &pdf_url[i..])
        .expect("export URL must contain /api/ path");
    let pdf_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(pdf_path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let ct = pdf_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let pdf_bytes = to_bytes(pdf_resp.into_body(), usize::MAX).await.unwrap();
    assert!(
        ct.contains("application/pdf") && pdf_bytes.starts_with(b"%PDF-"),
        "FR-1201: study_sheet_pdf returned Content-Type `{ct}` instead of valid %PDF-"
    );
}
