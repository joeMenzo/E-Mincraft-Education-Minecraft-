use crate::auth::{
    hash_password_argon2, issue_jwt, issue_jwt_with_version, verify_jwt, verify_password_argon2,
    AuthContext, TOKEN_TTL_SECS,
};
use crate::billing::{
    create_stripe_checkout_session, create_stripe_portal_session, process_stripe_webhook_event,
    verify_stripe_signature,
};
use crate::error::{AppError, AppResult};
use crate::services::{
    create_world_export, fetch_quiz, handle_guardian, list_world_advancements,
    recompute_derived_progression, submit_quiz_attempt, sync_progress,
};
use crate::state::{AppState, DocumentRecord, PasswordResetRecord, UserRecord, WorldRecord};
use crate::storage::{decrypt_blob_aes256gcm, encrypt_blob_aes256gcm, verify_signed_export_url};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use chrono::Duration;
use emc_core::{
    plan_catalog, verify_style_gate, AnalyticsBatchDto, AskLibrarianRequest, AskLibrarianResponse,
    AuthGuestRequest, AuthMeDto, AuthMergeRequest, AuthPasswordResetConfirmRequest,
    AuthPasswordResetRequest, AuthPasswordResetRequestResponse, AuthSignInRequest,
    AuthSignUpRequest, AuthTokenDto, BillingPortalResponse, CheckoutSessionResponse,
    CreateBillingPortalRequest, CreateCheckoutSessionRequest, DuplicateUploadDto, ErrorCode,
    ExportRequest, GrantProExceptionRequest, GuardianRequest, MindMapPayload, PatchWorldRequest,
    PlanEntitlementDto, PlanTier, PlansCatalogResponse, ProExceptionListResponse,
    ProgressSyncRequest, QuizAttemptRequest, ReadingLevel, RegionDetailDto, ReviewsDueResponse,
    SimplifyRequest, SimplifyResponse, StripeWebhookAck, SubscriptionStatus, UpdatePlanRequest,
    UploadAcceptedDto, WorldCardDto, WorldTheme, AI_DISCLOSURE_TEXT, DEFAULT_GRADE_TOLERANCE,
    DEFAULT_PIPELINE_VERSION,
};
use emc_pdf::{IngestOptions, MAX_PDF_UPLOAD_BYTES};
use emc_pipeline::CostMeter;
use emc_worldgen::generate_region_chunks_for_manifest as generate_region_chunks;
use futures::stream;
use rand_core::{OsRng, RngCore};
use secrecy::SecretString;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

const OPENAPI_YAML: &str = include_str!("../../../docs/openapi.yaml");

pub fn build_router(state: AppState) -> Router {
    let static_dir = state.config.static_dir.clone();
    let mut router = Router::new()
        .route("/healthz", get(crate::healthz))
        .route("/readyz", get(crate::readyz))
        .route("/api/openapi.yaml", get(get_openapi_yaml))
        .route("/api/documents", post(upload_document))
        .route("/api/documents/:id", delete(delete_document))
        .route("/api/documents/:id/events", get(document_events_sse))
        .route("/api/documents/:id/restore", post(restore_document))
        .route("/api/documents/:id/retry", post(retry_document_build))
        .route("/api/worlds", get(list_worlds))
        .route("/api/worlds/:id", patch(patch_world))
        .route("/api/worlds/:id/manifest", get(get_world_manifest))
        .route("/api/worlds/:id/regions/:rid", get(get_world_region))
        .route(
            "/api/worlds/:id/progress",
            get(get_world_progress).put(put_world_progress),
        )
        .route("/api/worlds/:id/advancements", get(get_world_advancements))
        .route("/api/worlds/:id/guardian", post(post_world_guardian))
        .route("/api/worlds/:id/export", post(post_world_export))
        .route("/api/worlds/:id/reviews/due", get(get_world_reviews_due))
        .route("/api/exports/:id", get(download_signed_export))
        .route("/api/kus/:id", get(get_ku))
        .route("/api/kus/:id/simplify", post(post_ku_simplify))
        .route("/api/kus/:id/mindmap", get(get_ku_mindmap))
        .route("/api/kus/:id/ask", post(post_ku_ask))
        .route("/api/quizzes/:id", get(get_quiz_route))
        .route("/api/quizzes/:id/attempts", post(post_quiz_attempt_route))
        .route("/api/auth/guest", post(post_auth_guest))
        .route("/api/auth/merge", post(post_auth_merge))
        .route("/api/auth/signup", post(post_auth_signup))
        .route("/api/auth/signin", post(post_auth_signin))
        .route("/api/auth/signout", post(post_auth_signout))
        .route("/api/auth/me", get(get_auth_me))
        .route(
            "/api/auth/password-reset/request",
            post(post_password_reset_request),
        )
        .route(
            "/api/auth/password-reset/confirm",
            post(post_password_reset_confirm),
        )
        .route("/api/plans", get(get_plans_catalog))
        .route("/api/billing/me", get(get_my_billing))
        .route("/api/billing/plan", put(put_my_plan))
        .route(
            "/api/billing/checkout-session",
            post(post_billing_checkout_session),
        )
        .route(
            "/api/billing/portal-session",
            post(post_billing_portal_session),
        )
        .route("/api/billing/webhooks/stripe", post(post_stripe_webhook))
        .route("/api/admin/pro-exceptions", get(get_admin_pro_exceptions))
        .route(
            "/api/admin/users/:id/pro-exception",
            put(put_admin_pro_exception).delete(delete_admin_pro_exception),
        )
        .route("/api/users/me/data", delete(delete_my_data))
        .route("/api/events", post(post_analytics_events));

    if let Some(dir) = static_dir {
        let dir_path = std::path::PathBuf::from(dir);
        let index_file = dir_path.join("index.html");
        if index_file.exists() {
            let serve = ServeDir::new(dir_path).fallback(ServeFile::new(index_file));
            router = router.fallback_service(serve);
        }
    }

    let cors = if state.config.cors_origins.is_empty() && !state.config.is_production() {
        CorsLayer::permissive().expose_headers([header::ETAG, header::RETRY_AFTER])
    } else {
        let allowed = state.config.cors_origins.clone();
        CorsLayer::new()
            .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
                let Ok(origin_str) = origin.to_str() else {
                    return false;
                };
                allowed.iter().any(|pattern| {
                    if pattern == "*" {
                        return true;
                    }
                    if let Some((prefix, suffix)) = pattern.split_once('*') {
                        origin_str.starts_with(prefix) && origin_str.ends_with(suffix)
                    } else {
                        origin_str.eq_ignore_ascii_case(pattern)
                    }
                })
            }))
            .allow_methods(AllowMethods::mirror_request())
            .allow_headers(AllowHeaders::mirror_request())
            .allow_credentials(true)
            .expose_headers([header::ETAG, header::RETRY_AFTER])
    };

    router
        // Allow up to 64 MiB at HTTP frame level so our handler can return a friendly 413 SignErrorEnvelope for >50 MiB PDFs!
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state)
}

async fn get_openapi_yaml() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/yaml; charset=utf-8")],
        OPENAPI_YAML,
    )
}

async fn upload_document(
    State(app): State<AppState>,
    auth: AuthContext,
    mut multipart: Multipart,
) -> AppResult<Response> {
    // Rate limit: 5 uploads/hr in production (PRD §11.5), 20/hr in development/tests
    let max_uploads_per_hr = if app.config.is_production() { 5 } else { 20 };
    app.check_rate_limit(auth.user_id, "upload_document", max_uploads_per_hr, 3600)?;

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut file_name: Option<String> = None;
    let mut password: Option<SecretString> = None;
    let mut keep_source = true;
    let mut theme_override: Option<WorldTheme> = None;
    let mut force_english_teach = false;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::new(ErrorCode::ValidationFailed))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                file_name = field
                    .file_name()
                    .map(|s| s.trim_end_matches(".pdf").to_string());
                let data = field
                    .bytes()
                    .await
                    .map_err(|_| AppError::new(ErrorCode::DocumentTooLarge))?;
                if data.len() > MAX_PDF_UPLOAD_BYTES {
                    return Err(AppError::new(ErrorCode::DocumentTooLarge));
                }
                file_bytes = Some(data.to_vec());
            }
            "password" => {
                if let Ok(txt) = field.text().await {
                    if !txt.is_empty() {
                        password = Some(SecretString::new(txt));
                    }
                }
            }
            "keep_source" => {
                if let Ok(txt) = field.text().await {
                    keep_source = txt != "false" && txt != "0";
                }
            }
            "theme_override" => {
                if let Ok(txt) = field.text().await {
                    if let Ok(parsed) =
                        serde_json::from_value::<WorldTheme>(serde_json::Value::String(txt))
                    {
                        theme_override = Some(parsed);
                    }
                }
            }
            "force_english_teach" => {
                if let Ok(txt) = field.text().await {
                    force_english_teach = txt == "true" || txt == "1";
                }
            }
            _ => {}
        }
    }

    let raw_bytes = file_bytes.ok_or_else(|| AppError::new(ErrorCode::ValidationFailed))?;

    // FR-102: Check SHA-256 duplicate for this user
    let mut sha = Sha256::new();
    sha.update(&raw_bytes);
    let sha256_hex = hex::encode(sha.finalize());

    if let Some(existing_doc) = app
        .inner
        .documents
        .read()
        .values()
        .find(|d| d.user_id == auth.user_id && d.sha256_hex == sha256_hex && d.deleted_at.is_none())
        .cloned()
    {
        let dup = DuplicateUploadDto {
            duplicate: true,
            existing_document_id: existing_doc.id,
            existing_world_id: existing_doc.world_id,
            actions: vec!["reopen".to_string(), "rebuild".to_string()],
        };
        return Ok((StatusCode::OK, Json(dup)).into_response());
    }

    // Enforce monthly PDF upload limit for the user's active plan (plus any active Pro exception).
    let now_for_quota = auth.now_utc();
    let entitlement = app.resolve_user_entitlement(auth.user_id, now_for_quota);
    if entitlement.uploads_used_this_month >= entitlement.effective_monthly_pdf_limit {
        return Err(AppError::with_message(
            ErrorCode::PlanUploadLimitReached,
            format!(
                "You have used {}/{} PDF uploads this month on the {} plan ({}). Upgrade your plan to upload more PDFs.",
                entitlement.uploads_used_this_month,
                entitlement.effective_monthly_pdf_limit,
                entitlement.plan_name,
                entitlement.price_display
            ),
        ));
    }

    let opts = IngestOptions {
        title_hint: file_name,
        password,
        keep_source,
        theme_override,
        force_english_teach,
        enable_ocr: app.config.enable_ocr,
        pipeline_version: DEFAULT_PIPELINE_VERSION.to_string(),
    };

    let seed_u32 = emc_core::derive_seed_u32(&raw_bytes, &opts.pipeline_version);
    let seed_hex = emc_core::format_seed_lower(seed_u32);
    let world_id = format!("w_{}_{}", &seed_hex[0..4], Uuid::now_v7().simple());

    let build_res = app
        .orchestrator
        .run_build(&world_id, &raw_bytes, &opts, |_, _| {})
        .await
        .map_err(AppError::new)?;

    let doc_id = build_res.document.document_id.clone();
    let encrypted_blob = if keep_source {
        Some(encrypt_blob_aes256gcm(
            &app.config.master_kek,
            &doc_id,
            &raw_bytes,
        )?)
    } else {
        None
    };

    let now = auth.now_utc();
    app.inner.documents.write().insert(
        doc_id.clone(),
        DocumentRecord {
            id: doc_id.clone(),
            user_id: auth.user_id,
            world_id: world_id.clone(),
            title: build_res.document.title.clone(),
            sha256_hex: build_res.document.sha256_hex.clone(),
            seed_u32: build_res.document.seed_u32,
            byte_size: build_res.document.byte_size,
            page_count: build_res.document.extraction.page_count,
            word_count: build_res.document.extraction.total_words,
            mini_world: build_res.document.extraction.mini_world,
            language: build_res.document.language.language_code.clone(),
            status: "ready".to_string(),
            keep_source,
            encrypted_blob,
            ingested: Some(build_res.document.clone()),
            created_at: now,
            deleted_at: None,
            purge_after: None,
        },
    );

    app.inner.worlds.write().insert(
        world_id.clone(),
        WorldRecord {
            id: world_id.clone(),
            document_id: doc_id.clone(),
            user_id: auth.user_id,
            title: build_res.document.title.clone(),
            seed_hex: build_res.document.seed_lower.clone(),
            seed_display: build_res.document.seed_display.clone(),
            decoration_nonce: 0,
            theme: build_res.manifest.theme.clone(),
            manifest: build_res.manifest,
            status: "ready".to_string(),
            created_at: now,
            last_played_at: now,
            deleted_at: None,
            purge_after: None,
        },
    );

    {
        let mut kus_guard = app.inner.kus.write();
        for (k, v) in build_res.kus {
            kus_guard.insert(k, v);
        }
        let mut mm_guard = app.inner.mindmaps.write();
        for (k, v) in build_res.mindmaps {
            mm_guard.insert(k, v);
        }
        let mut qz_guard = app.inner.quizzes.write();
        for (k, v) in build_res.quizzes {
            qz_guard.insert(k, v);
        }
        app.inner
            .sse_events
            .write()
            .insert(doc_id.clone(), build_res.sse_frames);
    }

    let _ = app.ensure_player_state(auth.user_id, &world_id, now);
    app.record_monthly_upload(auth.user_id, now);

    let accepted = UploadAcceptedDto {
        document_id: doc_id.clone(),
        world_id,
        events_url: format!("/api/documents/{doc_id}/events"),
    };
    Ok((StatusCode::ACCEPTED, Json(accepted)).into_response())
}

#[derive(Debug, Deserialize)]
struct DeleteDocQuery {
    #[serde(default)]
    delete_world: bool,
}

async fn delete_document(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(doc_id): Path<String>,
    Query(query): Query<DeleteDocQuery>,
) -> AppResult<StatusCode> {
    let now = auth.now_utc();
    let mut docs_guard = app.inner.documents.write();
    let doc = docs_guard
        .get_mut(&doc_id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    if doc.user_id != auth.user_id {
        return Err(AppError::new(ErrorCode::Forbidden));
    }

    if query.delete_world {
        // FR-1003: 30-day soft-delete of document and world
        let purge = now + Duration::days(30);
        doc.deleted_at = Some(now);
        doc.purge_after = Some(purge);
        doc.status = "deleted".to_string();
        let wid = doc.world_id.clone();
        drop(docs_guard);
        if let Some(w) = app.inner.worlds.write().get_mut(&wid) {
            w.deleted_at = Some(now);
            w.purge_after = Some(purge);
            w.status = "deleted".to_string();
        }
    } else {
        // FR-107: Delete source PDF bytes while keeping the generated world playable
        doc.keep_source = false;
        doc.encrypted_blob = None;
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn restore_document(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(doc_id): Path<String>,
) -> AppResult<StatusCode> {
    let mut docs_guard = app.inner.documents.write();
    let doc = docs_guard
        .get_mut(&doc_id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    if doc.user_id != auth.user_id {
        return Err(AppError::new(ErrorCode::Forbidden));
    }
    doc.deleted_at = None;
    doc.purge_after = None;
    doc.status = "ready".to_string();
    let wid = doc.world_id.clone();
    drop(docs_guard);

    if let Some(w) = app.inner.worlds.write().get_mut(&wid) {
        w.deleted_at = None;
        w.purge_after = None;
        w.status = "ready".to_string();
    }
    Ok(StatusCode::OK)
}

#[derive(Debug, Deserialize)]
struct RetryDocQuery {
    #[serde(default)]
    force_english_teach: Option<bool>,
    #[serde(default)]
    rebuild: bool,
}

async fn retry_document_build(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(doc_id): Path<String>,
    Query(query): Query<RetryDocQuery>,
) -> AppResult<Response> {
    let doc = app
        .inner
        .documents
        .read()
        .get(&doc_id)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    if doc.user_id != auth.user_id {
        return Err(AppError::new(ErrorCode::Forbidden));
    }

    // INC-31: If source PDF was deleted (FR-107), full rebuild is unavailable (`409 SOURCE_DELETED_REBUILD_UNAVAILABLE`)
    let Some((ciphertext, nonce)) = doc.encrypted_blob.as_ref() else {
        return Err(AppError::new(ErrorCode::SourceDeletedRebuildUnavailable));
    };

    let raw_bytes = decrypt_blob_aes256gcm(&app.config.master_kek, nonce, ciphertext)?;
    let opts = IngestOptions {
        title_hint: Some(doc.title.clone()),
        password: None,
        keep_source: doc.keep_source,
        theme_override: None,
        force_english_teach: query.force_english_teach.unwrap_or(true),
        enable_ocr: app.config.enable_ocr,
        pipeline_version: DEFAULT_PIPELINE_VERSION.to_string(),
    };

    let _ = query.rebuild;
    let build_res = app
        .orchestrator
        .run_build(&doc.world_id, &raw_bytes, &opts, |_, _| {})
        .await
        .map_err(AppError::new)?;

    if let Some(w) = app.inner.worlds.write().get_mut(&doc.world_id) {
        w.manifest = build_res.manifest;
        w.status = "ready".to_string();
    }
    app.inner
        .sse_events
        .write()
        .insert(doc_id.clone(), build_res.sse_frames);

    let accepted = UploadAcceptedDto {
        document_id: doc_id.clone(),
        world_id: doc.world_id,
        events_url: format!("/api/documents/{doc_id}/events"),
    };
    Ok((StatusCode::ACCEPTED, Json(accepted)).into_response())
}

async fn document_events_sse(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(doc_id): Path<String>,
    headers: HeaderMap,
) -> AppResult<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>> {
    let _ = app.require_document_owner(auth.user_id, &doc_id)?;
    let frames = app
        .inner
        .sse_events
        .read()
        .get(&doc_id)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;

    let last_event_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);

    let start_idx = if let Some(last_id) = &last_event_id {
        frames
            .iter()
            .position(|(_, ev)| &ev.event_id == last_id)
            .map(|p| p + 1)
            .unwrap_or(0)
    } else {
        0
    };

    let replay_events: Vec<Result<Event, Infallible>> = frames
        .into_iter()
        .skip(start_idx)
        .map(|(event_name, dto)| {
            let json_str = serde_json::to_string(&dto).unwrap_or_else(|_| "{}".to_string());
            Ok(Event::default()
                .id(dto.event_id)
                .event(event_name)
                .data(json_str))
        })
        .collect();

    Ok(Sse::new(stream::iter(replay_events)).keep_alive(KeepAlive::default()))
}

async fn list_worlds(
    State(app): State<AppState>,
    auth: AuthContext,
) -> AppResult<Json<Vec<WorldCardDto>>> {
    let worlds_guard = app.inner.worlds.read();
    let docs_guard = app.inner.documents.read();
    let kus_guard = app.inner.kus.read();
    let states_guard = app.inner.player_states.read();

    let mut cards = Vec::new();
    for w in worlds_guard.values() {
        if w.user_id != auth.user_id || w.deleted_at.is_some() {
            continue;
        }
        let doc_opt = docs_guard.get(&w.document_id);
        let source_available = doc_opt.map(|d| d.keep_source).unwrap_or(false);
        let total_kus = kus_guard
            .values()
            .filter(|k| k.document_id == w.document_id)
            .count()
            .max(1);
        let mastered = states_guard
            .get(&(auth.user_id, w.id.clone()))
            .map(|s| s.progress.kus_mastered_count)
            .unwrap_or(0);
        let mastery_pct = ((mastered * 100) / total_kus).min(100) as u8;

        cards.push(WorldCardDto {
            world_id: w.id.clone(),
            document_id: w.document_id.clone(),
            title: w.title.clone(),
            theme: w.theme.clone(),
            seed_display: w.seed_display.clone(),
            coverage_pct: 100,
            mastery_pct,
            last_played_at: w.last_played_at,
            status: w.status.clone(),
            source_available,
        });
    }
    Ok(Json(cards))
}

async fn patch_world(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
    Json(req): Json<PatchWorldRequest>,
) -> AppResult<Json<WorldCardDto>> {
    let mut worlds_guard = app.inner.worlds.write();
    let w = worlds_guard
        .get_mut(&world_id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    if w.user_id != auth.user_id || w.deleted_at.is_some() {
        return Err(AppError::new(ErrorCode::NotFound));
    }

    if let Some(title) = req.title {
        if !title.trim().is_empty() {
            w.title = title.trim().to_string();
        }
    }
    if let Some(theme) = req.theme {
        w.theme = theme.as_str().to_string();
        w.manifest.theme = w.theme.clone();
    }
    if req.reroll_decoration == Some(true) {
        // FR-303 / BUG-007: Re-roll decoration_nonce only; preserve curriculum placements & theme!
        w.decoration_nonce += 1;
        w.manifest.decoration_nonce = w.decoration_nonce;
    }

    let source_available = app
        .inner
        .documents
        .read()
        .get(&w.document_id)
        .map(|d| d.keep_source)
        .unwrap_or(false);

    Ok(Json(WorldCardDto {
        world_id: w.id.clone(),
        document_id: w.document_id.clone(),
        title: w.title.clone(),
        theme: w.theme.clone(),
        seed_display: w.seed_display.clone(),
        coverage_pct: 100,
        mastery_pct: 0,
        last_played_at: w.last_played_at,
        status: w.status.clone(),
        source_available,
    }))
}

async fn get_world_manifest(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let w = app.require_world_owner(auth.user_id, &world_id)?;

    let etag = format!("\"{}-{}\"", w.seed_hex, w.decoration_nonce);
    if let Some(if_none) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if if_none == etag {
            return Ok(StatusCode::NOT_MODIFIED.into_response());
        }
    }

    let mut resp = Json(w.manifest).into_response();
    if let Ok(val) = HeaderValue::from_str(&etag) {
        resp.headers_mut().insert(header::ETAG, val);
    }
    Ok(resp)
}

async fn get_world_region(
    State(app): State<AppState>,
    auth: AuthContext,
    Path((world_id, rid)): Path<(String, String)>,
) -> AppResult<Json<RegionDetailDto>> {
    let w = app.require_world_owner(auth.user_id, &world_id)?;

    let region = w
        .manifest
        .regions
        .iter()
        .find(|r| r.id == rid)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;

    let now = auth.now_utc();
    let pstate = app.ensure_player_state(auth.user_id, &world_id, now);
    if !pstate.progress.free_roam && !pstate.progress.unlocked_regions.contains(&rid) {
        return Err(AppError::new(ErrorCode::RegionLocked));
    }

    let kus: Vec<_> = app
        .inner
        .kus
        .read()
        .values()
        .filter(|k| k.document_id == w.document_id && k.region_id.as_deref() == Some(rid.as_str()))
        .cloned()
        .collect();
    let chunks = generate_region_chunks(&w.manifest, &rid);

    Ok(Json(RegionDetailDto {
        region,
        kus,
        chunks,
    }))
}

async fn get_world_progress(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
) -> AppResult<Json<emc_core::PlayerProgressDto>> {
    let _ = app.require_world_owner(auth.user_id, &world_id)?;
    let now = auth.now_utc();
    let pstate = app.ensure_player_state(auth.user_id, &world_id, now);
    Ok(Json(pstate.progress))
}

async fn put_world_progress(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
    Json(req): Json<ProgressSyncRequest>,
) -> AppResult<Json<emc_core::ProgressSyncResponse>> {
    let res = sync_progress(&app, &auth, &world_id, req)?;
    Ok(Json(res))
}

async fn get_world_advancements(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
) -> AppResult<Json<Vec<emc_core::AdvancementDto>>> {
    let list = list_world_advancements(&app, &auth, &world_id)?;
    Ok(Json(list))
}

async fn post_world_guardian(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
    Json(req): Json<GuardianRequest>,
) -> AppResult<Json<emc_core::GuardianResponse>> {
    let res = handle_guardian(&app, &auth, &world_id, req)?;
    Ok(Json(res))
}

async fn post_world_export(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
    Json(req): Json<ExportRequest>,
) -> AppResult<Json<emc_core::ExportResponse>> {
    let res = create_world_export(&app, &auth, &world_id, req.kind)?;
    Ok(Json(res))
}

#[derive(Debug, Deserialize)]
struct SignedExportQuery {
    expires: Option<i64>,
    sig: Option<String>,
}

async fn download_signed_export(
    State(app): State<AppState>,
    Path(export_id): Path<String>,
    Query(query): Query<SignedExportQuery>,
) -> AppResult<Response> {
    let (Some(expires), Some(sig)) = (query.expires, query.sig.as_deref()) else {
        return Err(AppError::new(ErrorCode::Forbidden));
    };
    if !verify_signed_export_url(
        &export_id,
        expires,
        sig,
        &app.config.jwt_secret,
        chrono::Utc::now(),
    ) {
        return Err(AppError::new(ErrorCode::Forbidden));
    }

    let (content_type, bytes) = app
        .inner
        .exports
        .read()
        .get(&export_id)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    Ok(([(header::CONTENT_TYPE, content_type)], bytes).into_response())
}

async fn get_world_reviews_due(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(world_id): Path<String>,
) -> AppResult<Json<ReviewsDueResponse>> {
    let _ = app.require_world_owner(auth.user_id, &world_id)?;
    let now = auth.now_utc();
    let pstate = app.ensure_player_state(auth.user_id, &world_id, now);
    let mut due_ids: Vec<String> = pstate
        .schedules
        .iter()
        .filter(|(_, s)| s.is_due(now))
        .map(|(k, _)| k.clone())
        .collect();
    due_ids.sort();

    Ok(Json(ReviewsDueResponse {
        due_count: due_ids.len(),
        ku_ids: due_ids,
    }))
}

#[derive(Debug, Deserialize)]
struct GetKuQuery {
    #[serde(default)]
    level: Option<ReadingLevel>,
}

async fn get_ku(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(ku_id): Path<String>,
    Query(query): Query<GetKuQuery>,
) -> AppResult<Json<emc_core::KnowledgeUnitDto>> {
    let _ = query.level;
    let ku = app.require_ku_owner(auth.user_id, &ku_id)?;
    Ok(Json(ku))
}

async fn post_ku_simplify(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(ku_id): Path<String>,
    Json(req): Json<SimplifyRequest>,
) -> AppResult<Json<SimplifyResponse>> {
    // Rate limit: 30/min
    app.check_rate_limit(auth.user_id, "simplify_ku", 30, 60)?;

    let from_level = req.from_level.unwrap_or(ReadingLevel::Grade8);
    let target_level = from_level.next_simpler();

    let mut ku = app.require_ku_owner(auth.user_id, &ku_id)?;

    let (text, cached) = if let Some(existing) = ku.levels.get(target_level) {
        (existing.to_string(), true)
    } else {
        let meter = CostMeter::default();
        let generated = app
            .orchestrator
            .llm
            .simplify_text(&ku.title, &ku.levels.grade_8, target_level, &meter)
            .await
            .map_err(AppError::new)?;
        ku.levels.set(target_level, generated.clone());
        app.inner.kus.write().insert(ku_id.clone(), ku.clone());
        (generated, false)
    };

    let style = verify_style_gate(&text, target_level, DEFAULT_GRADE_TOLERANCE);

    // Update simpler_used_count on world progress if world_id was provided or inferable
    let world_id_opt = req.world_id.or_else(|| {
        app.inner
            .worlds
            .read()
            .values()
            .find(|w| w.document_id == ku.document_id && w.user_id == auth.user_id)
            .map(|w| w.id.clone())
    });

    let mut new_advancements = Vec::new();
    if let Some(wid) = world_id_opt {
        let now = auth.now_utc();
        let mut pstate = app.ensure_player_state(auth.user_id, &wid, now);
        pstate.progress.simpler_used_count += 1;
        new_advancements = recompute_derived_progression(&app, &mut pstate, &wid, now);
        app.inner
            .player_states
            .write()
            .insert((auth.user_id, wid), pstate);
    }

    Ok(Json(SimplifyResponse {
        level: target_level,
        text,
        reading_grade: style.reading_grade,
        cached,
        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
        new_advancements,
    }))
}

async fn get_ku_mindmap(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(ku_id): Path<String>,
) -> AppResult<Json<MindMapPayload>> {
    let _ = app.require_ku_owner(auth.user_id, &ku_id)?;
    let mm = app
        .inner
        .mindmaps
        .read()
        .get(&ku_id)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    Ok(Json(mm))
}

async fn post_ku_ask(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(ku_id): Path<String>,
    Json(req): Json<AskLibrarianRequest>,
) -> AppResult<Json<AskLibrarianResponse>> {
    // FR-904: Ask the Librarian rate limit 10/min
    app.check_rate_limit(auth.user_id, "ask_librarian", 10, 60)?;

    let ku = app.require_ku_owner(auth.user_id, &ku_id)?;

    let relevant = vec![(ku.page_span, ku.levels.grade_8.clone())];
    let meter = CostMeter::default();
    let (answer, refused, page_refs) = app
        .orchestrator
        .llm
        .answer_librarian(&req.question, &relevant, &meter)
        .await
        .map_err(AppError::new)?;

    Ok(Json(AskLibrarianResponse {
        answer,
        refused,
        page_refs,
        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
    }))
}

async fn get_quiz_route(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(quiz_id): Path<String>,
) -> AppResult<Json<emc_core::QuizFetchResponse>> {
    let res = fetch_quiz(&app, &auth, &quiz_id)?;
    Ok(Json(res))
}

async fn post_quiz_attempt_route(
    State(app): State<AppState>,
    auth: AuthContext,
    Path(quiz_id): Path<String>,
    Json(req): Json<QuizAttemptRequest>,
) -> AppResult<Json<emc_core::QuizAttemptResponse>> {
    let res = submit_quiz_attempt(&app, &auth, &quiz_id, req)?;
    Ok(Json(res))
}

async fn post_auth_guest(
    State(app): State<AppState>,
    Json(req): Json<Option<AuthGuestRequest>>,
) -> AppResult<(StatusCode, Json<AuthTokenDto>)> {
    let max_guests_per_min = if app.config.is_production() { 60 } else { 500 };
    app.check_rate_limit(Uuid::nil(), "auth_guest", max_guests_per_min, 60)?;
    let user_id = Uuid::now_v7();
    let now = chrono::Utc::now();
    let fp = req.and_then(|r| r.device_fingerprint);

    app.inner.users.write().insert(
        user_id,
        UserRecord {
            id: user_id,
            auth_kind: "guest".to_string(),
            device_fingerprint: fp,
            email: None,
            display_name: None,
            password_argon2: None,
            plan: "free".to_string(),
            session_version: 0,
            age_bracket: None,
            guardian_consent_at: None,
            created_at: now,
            deleted_at: None,
            purge_after: None,
        },
    );

    let token = issue_jwt(user_id, "guest", &app.config.jwt_secret)?;
    Ok((
        StatusCode::CREATED,
        Json(AuthTokenDto {
            access_token: token,
            token_type: "Bearer".to_string(),
            expires_in: TOKEN_TTL_SECS,
            user_id,
            auth_kind: "guest".to_string(),
            email: None,
            display_name: None,
        }),
    ))
}

fn normalize_and_validate_email(raw: &str) -> AppResult<String> {
    let email = raw.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Please enter a valid email address.",
        ));
    };
    if local.is_empty()
        || domain.len() < 3
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || email.contains(' ')
        || email.len() > 254
    {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Please enter a valid email address.",
        ));
    }
    Ok(email)
}

fn validate_password(password: &str) -> AppResult<()> {
    if password.len() < 8 {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Password must be at least 8 characters long.",
        ));
    }
    if password.len() > 128 {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Password cannot exceed 128 characters.",
        ));
    }
    Ok(())
}

async fn post_auth_signup(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AuthSignUpRequest>,
) -> AppResult<(StatusCode, Json<AuthTokenDto>)> {
    let max_signups = if app.config.is_production() { 20 } else { 500 };
    app.check_rate_limit(Uuid::nil(), "auth_signup", max_signups, 300)?;

    let email = normalize_and_validate_email(&req.email)?;
    validate_password(&req.password)?;
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(64).collect::<String>());

    {
        let users = app.inner.users.read();
        let exists = users
            .values()
            .any(|u| u.deleted_at.is_none() && u.email.as_deref() == Some(email.as_str()));
        if exists {
            return Err(AppError::with_message(
                ErrorCode::ValidationFailed,
                "An account with that email already exists. Try signing in instead.",
            ));
        }
    }

    // If caller presented a valid guest token and wants to keep their guest worlds, upgrade that user in place
    let guest_upgrade_id = if req.migrate_guest_data.unwrap_or(true) {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| {
                s.strip_prefix("Bearer ")
                    .or_else(|| s.strip_prefix("bearer "))
            })
            .and_then(|tok| {
                if app.inner.revoked_tokens.read().contains(tok.trim()) {
                    return None;
                }
                verify_jwt(tok.trim(), &app.config.jwt_secret).ok()
            })
            .filter(|claims| claims.auth_kind == "guest")
            .map(|claims| claims.sub)
            .filter(|uid| {
                app.inner
                    .users
                    .read()
                    .get(uid)
                    .is_some_and(|u| u.auth_kind == "guest" && u.deleted_at.is_none())
            })
    } else {
        None
    };

    let pw_hash = hash_password_argon2(&req.password)?;
    let now = chrono::Utc::now();
    let user_id = guest_upgrade_id.unwrap_or_else(Uuid::now_v7);

    let session_version = {
        let mut users = app.inner.users.write();
        let entry = users.entry(user_id).or_insert_with(|| UserRecord {
            id: user_id,
            auth_kind: "email".to_string(),
            device_fingerprint: None,
            email: None,
            display_name: None,
            password_argon2: None,
            plan: PlanTier::Free.as_str().to_string(),
            session_version: 0,
            age_bracket: None,
            guardian_consent_at: None,
            created_at: now,
            deleted_at: None,
            purge_after: None,
        });
        entry.auth_kind = "email".to_string();
        entry.email = Some(email.clone());
        entry.display_name = display_name.clone();
        entry.password_argon2 = Some(pw_hash);
        entry.session_version
    };

    let token = issue_jwt_with_version(user_id, "email", session_version, &app.config.jwt_secret)?;
    Ok((
        StatusCode::CREATED,
        Json(AuthTokenDto {
            access_token: token,
            token_type: "Bearer".to_string(),
            expires_in: TOKEN_TTL_SECS,
            user_id,
            auth_kind: "email".to_string(),
            email: Some(email),
            display_name,
        }),
    ))
}

async fn post_auth_signin(
    State(app): State<AppState>,
    Json(req): Json<AuthSignInRequest>,
) -> AppResult<Json<AuthTokenDto>> {
    let max_attempts = if app.config.is_production() { 20 } else { 500 };
    app.check_rate_limit(Uuid::nil(), "auth_signin", max_attempts, 300)?;

    let email = normalize_and_validate_email(&req.email)?;
    if req.password.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Please enter your password.",
        ));
    }

    let user = {
        let users = app.inner.users.read();
        users
            .values()
            .find(|u| u.deleted_at.is_none() && u.email.as_deref() == Some(email.as_str()))
            .cloned()
    };

    let Some(u) = user else {
        return Err(AppError::with_message(
            ErrorCode::Unauthenticated,
            "Invalid email or password.",
        ));
    };

    let valid = u
        .password_argon2
        .as_deref()
        .is_some_and(|hash| verify_password_argon2(&req.password, hash));
    if !valid {
        return Err(AppError::with_message(
            ErrorCode::Unauthenticated,
            "Invalid email or password.",
        ));
    }

    let token = issue_jwt_with_version(
        u.id,
        &u.auth_kind,
        u.session_version,
        &app.config.jwt_secret,
    )?;
    Ok(Json(AuthTokenDto {
        access_token: token,
        token_type: "Bearer".to_string(),
        expires_in: TOKEN_TTL_SECS,
        user_id: u.id,
        auth_kind: u.auth_kind,
        email: u.email,
        display_name: u.display_name,
    }))
}

async fn post_auth_signout(
    State(app): State<AppState>,
    auth: AuthContext,
) -> AppResult<StatusCode> {
    if !auth.raw_token.is_empty() {
        app.inner.revoked_tokens.write().insert(auth.raw_token);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get_auth_me(State(app): State<AppState>, auth: AuthContext) -> AppResult<Json<AuthMeDto>> {
    let user = app.inner.users.read().get(&auth.user_id).cloned();
    let (auth_kind, email, display_name) = match user {
        Some(u) => (u.auth_kind, u.email, u.display_name),
        None => (auth.auth_kind.clone(), None, None),
    };
    let is_guest = auth_kind == "guest";
    Ok(Json(AuthMeDto {
        user_id: auth.user_id,
        auth_kind,
        email,
        display_name,
        is_guest,
    }))
}

async fn post_password_reset_request(
    State(app): State<AppState>,
    Json(req): Json<AuthPasswordResetRequest>,
) -> AppResult<Json<AuthPasswordResetRequestResponse>> {
    let max_resets = if app.config.is_production() { 10 } else { 500 };
    app.check_rate_limit(Uuid::nil(), "password_reset", max_resets, 300)?;

    let email = normalize_and_validate_email(&req.email)?;
    let user = {
        let users = app.inner.users.read();
        users
            .values()
            .find(|u| u.deleted_at.is_none() && u.email.as_deref() == Some(email.as_str()))
            .cloned()
    };

    let mut preview_token: Option<String> = None;
    if let Some(u) = user {
        let mut raw_bytes = [0u8; 24];
        OsRng.fill_bytes(&mut raw_bytes);
        let raw_token = hex::encode(raw_bytes);
        let token_sha256 = hex::encode(Sha256::digest(raw_token.as_bytes()));
        let now = chrono::Utc::now();

        app.inner.password_resets.write().insert(
            token_sha256.clone(),
            PasswordResetRecord {
                token_sha256,
                user_id: u.id,
                email: email.clone(),
                expires_at: now + Duration::minutes(15),
                used_at: None,
            },
        );

        // Only expose reset token preview in non-production environments when no SMTP mailer is attached
        if !app.config.is_production() {
            preview_token = Some(raw_token);
        }
    }

    Ok(Json(AuthPasswordResetRequestResponse {
        ok: true,
        message: "If an account exists for that email, a password reset code has been generated and is valid for 15 minutes.".to_string(),
        expires_in_secs: 900,
        reset_token_preview: preview_token,
    }))
}

async fn post_password_reset_confirm(
    State(app): State<AppState>,
    Json(req): Json<AuthPasswordResetConfirmRequest>,
) -> AppResult<Json<AuthTokenDto>> {
    let email = normalize_and_validate_email(&req.email)?;
    validate_password(&req.new_password)?;
    let raw_token = req.reset_token.trim();
    if raw_token.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Please enter your password reset code.",
        ));
    }

    let token_sha256 = hex::encode(Sha256::digest(raw_token.as_bytes()));
    let now = chrono::Utc::now();

    let target_user_id = {
        let mut resets = app.inner.password_resets.write();
        let rec = resets.get_mut(&token_sha256).ok_or_else(|| {
            AppError::with_message(
                ErrorCode::ValidationFailed,
                "Invalid or expired password reset code.",
            )
        })?;
        if rec.email != email || rec.used_at.is_some() || rec.expires_at <= now {
            return Err(AppError::with_message(
                ErrorCode::ValidationFailed,
                "Invalid or expired password reset code.",
            ));
        }
        rec.used_at = Some(now);
        rec.user_id
    };

    let new_hash = hash_password_argon2(&req.new_password)?;
    let (auth_kind, display_name, new_version) = {
        let mut users = app.inner.users.write();
        let u = users
            .get_mut(&target_user_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        u.password_argon2 = Some(new_hash);
        u.session_version = u.session_version.saturating_add(1);
        (
            u.auth_kind.clone(),
            u.display_name.clone(),
            u.session_version,
        )
    };

    let token = issue_jwt_with_version(
        target_user_id,
        &auth_kind,
        new_version,
        &app.config.jwt_secret,
    )?;
    Ok(Json(AuthTokenDto {
        access_token: token,
        token_type: "Bearer".to_string(),
        expires_in: TOKEN_TTL_SECS,
        user_id: target_user_id,
        auth_kind,
        email: Some(email),
        display_name,
    }))
}

async fn post_auth_merge(
    State(app): State<AppState>,
    auth: AuthContext,
    Json(req): Json<AuthMergeRequest>,
) -> AppResult<Json<AuthTokenDto>> {
    // COPPA / GDPR-K check (§11.5): under_13 requires guardian_consent_token
    if req.age_bracket.as_deref() == Some("under_13")
        && req
            .guardian_consent_token
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty()
    {
        return Err(AppError::new(ErrorCode::Forbidden));
    }

    let pw_hash = if let Some(pw) = &req.password {
        Some(hash_password_argon2(pw)?)
    } else {
        None
    };

    let now = auth.now_utc();
    let (merged_email, merged_display_name, session_ver) = {
        let mut users_guard = app.inner.users.write();
        let u = users_guard
            .entry(auth.user_id)
            .or_insert_with(|| UserRecord {
                id: auth.user_id,
                auth_kind: "guest".to_string(),
                device_fingerprint: None,
                email: None,
                display_name: None,
                password_argon2: None,
                plan: "free".to_string(),
                session_version: 0,
                age_bracket: None,
                guardian_consent_at: None,
                created_at: now,
                deleted_at: None,
                purge_after: None,
            });
        u.auth_kind = req.method.clone();
        u.email = req.email.map(|e| e.trim().to_ascii_lowercase());
        u.password_argon2 = pw_hash;
        u.age_bracket = req.age_bracket;
        if req.guardian_consent_token.is_some() {
            u.guardian_consent_at = Some(now);
        }
        (u.email.clone(), u.display_name.clone(), u.session_version)
    };

    let token = issue_jwt_with_version(
        auth.user_id,
        &req.method,
        session_ver,
        &app.config.jwt_secret,
    )?;
    Ok(Json(AuthTokenDto {
        access_token: token,
        token_type: "Bearer".to_string(),
        expires_in: TOKEN_TTL_SECS,
        user_id: auth.user_id,
        auth_kind: req.method,
        email: merged_email,
        display_name: merged_display_name,
    }))
}

async fn delete_my_data(State(app): State<AppState>, auth: AuthContext) -> AppResult<StatusCode> {
    let now = auth.now_utc();
    let purge = now + Duration::days(30);

    if let Some(u) = app.inner.users.write().get_mut(&auth.user_id) {
        u.deleted_at = Some(now);
        u.purge_after = Some(purge);
    }
    for d in app.inner.documents.write().values_mut() {
        if d.user_id == auth.user_id {
            d.deleted_at = Some(now);
            d.purge_after = Some(purge);
            d.encrypted_blob = None;
        }
    }
    for w in app.inner.worlds.write().values_mut() {
        if w.user_id == auth.user_id {
            w.deleted_at = Some(now);
            w.purge_after = Some(purge);
        }
    }
    Ok(StatusCode::ACCEPTED)
}

async fn post_analytics_events(
    State(app): State<AppState>,
    auth: AuthContext,
    Json(batch): Json<AnalyticsBatchDto>,
) -> AppResult<StatusCode> {
    if batch.events.is_empty() || batch.events.len() > 100 {
        return Err(AppError::new(ErrorCode::ValidationFailed));
    }
    let mut guard = app.inner.analytics.write();
    for ev in batch.events {
        guard.push((Some(auth.user_id), ev));
    }
    Ok(StatusCode::ACCEPTED)
}

async fn get_plans_catalog() -> Json<PlansCatalogResponse> {
    Json(plan_catalog())
}

async fn get_my_billing(
    State(app): State<AppState>,
    auth: AuthContext,
) -> AppResult<Json<PlanEntitlementDto>> {
    let now = auth.now_utc();
    Ok(Json(app.resolve_user_entitlement(auth.user_id, now)))
}

async fn put_my_plan(
    State(app): State<AppState>,
    auth: AuthContext,
    Json(req): Json<UpdatePlanRequest>,
) -> AppResult<Json<PlanEntitlementDto>> {
    // Paid plans CANNOT be activated directly without verified payment checkout.
    if req.plan != PlanTier::Free {
        return Err(AppError::with_message(
            ErrorCode::PaymentRequired,
            format!(
                "The {} plan (${}/month) requires completing secure Stripe Checkout before activation.",
                req.plan.display_name(),
                req.plan.monthly_price_usd()
            ),
        ));
    }
    let has_active_stripe_sub = app
        .inner
        .subscriptions
        .read()
        .get(&auth.user_id)
        .is_some_and(|s| {
            s.stripe_subscription_id.is_some()
                && matches!(
                    s.status,
                    SubscriptionStatus::Active
                        | SubscriptionStatus::PastDue
                        | SubscriptionStatus::Canceling
                )
        });
    if has_active_stripe_sub {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Please cancel your active subscription through Stripe Billing Portal so billing stops cleanly.",
        ));
    }
    let now = auth.now_utc();
    Ok(Json(app.set_user_plan(auth.user_id, PlanTier::Free, now)))
}

async fn post_billing_checkout_session(
    State(app): State<AppState>,
    auth: AuthContext,
    Json(req): Json<CreateCheckoutSessionRequest>,
) -> AppResult<Json<CheckoutSessionResponse>> {
    if req.plan == PlanTier::Free {
        return Err(AppError::with_message(
            ErrorCode::ValidationFailed,
            "Free plan does not require payment checkout.",
        ));
    }
    let user = app
        .inner
        .users
        .read()
        .get(&auth.user_id)
        .cloned()
        .ok_or_else(|| AppError::new(ErrorCode::Unauthenticated))?;
    if user.auth_kind == "guest" || user.email.is_none() {
        return Err(AppError::with_message(
            ErrorCode::Forbidden,
            "Please sign up or sign in to a registered account before purchasing a monthly plan.",
        ));
    }

    let base_app = app.config.public_app_url.trim_end_matches('/');
    let success_url = req
        .success_url
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_else(|| {
            format!("{base_app}/pricing?checkout=success&session_id={{CHECKOUT_SESSION_ID}}")
        });
    let cancel_url = req
        .cancel_url
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_else(|| format!("{base_app}/pricing?checkout=canceled"));

    let existing_sub = app.inner.subscriptions.read().get(&auth.user_id).cloned();
    let session = create_stripe_checkout_session(
        &app.config,
        &user,
        existing_sub.as_ref(),
        req.plan,
        &success_url,
        &cancel_url,
    )
    .await?;

    let now = auth.now_utc();
    app.record_pending_checkout(auth.user_id, req.plan, session.session_id.clone(), now);
    Ok(Json(session))
}

async fn post_billing_portal_session(
    State(app): State<AppState>,
    auth: AuthContext,
    Json(req): Json<Option<CreateBillingPortalRequest>>,
) -> AppResult<Json<BillingPortalResponse>> {
    let customer_id = app
        .inner
        .subscriptions
        .read()
        .get(&auth.user_id)
        .and_then(|s| s.stripe_customer_id.clone())
        .ok_or_else(|| {
            AppError::with_message(
                ErrorCode::NotFound,
                "No Stripe billing profile is attached to this account yet.",
            )
        })?;

    let base_app = app.config.public_app_url.trim_end_matches('/');
    let return_url = req
        .and_then(|r| r.return_url)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_else(|| format!("{base_app}/pricing"));

    let portal = create_stripe_portal_session(&app.config, &customer_id, &return_url).await?;
    Ok(Json(portal))
}

async fn post_stripe_webhook(
    State(app): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<StripeWebhookAck>> {
    let webhook_secret = app
        .config
        .stripe_webhook_secret
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::with_message(
                ErrorCode::Forbidden,
                "Stripe webhook verification is disabled until STRIPE_WEBHOOK_SECRET is configured.",
            )
        })?;

    let sig_header = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| {
            AppError::with_message(ErrorCode::Forbidden, "Missing Stripe-Signature header.")
        })?;

    let now = chrono::Utc::now();
    verify_stripe_signature(&body, sig_header, webhook_secret, now.timestamp())
        .map_err(|msg| AppError::with_message(ErrorCode::Forbidden, msg))?;

    let event: serde_json::Value = serde_json::from_slice(&body).map_err(|_| {
        AppError::with_message(
            ErrorCode::ValidationFailed,
            "Malformed Stripe webhook JSON.",
        )
    })?;

    let ack = process_stripe_webhook_event(&app, &event, now)?;
    Ok(Json(ack))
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

fn require_admin_key(app: &AppState, headers: &HeaderMap) -> AppResult<()> {
    let expected = app
        .config
        .admin_api_key
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::with_message(
                ErrorCode::Forbidden,
                "Admin exception management is disabled until EMC_ADMIN_API_KEY is configured.",
            )
        })?;
    let provided = headers
        .get("x-admin-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
        return Err(AppError::new(ErrorCode::Forbidden));
    }
    Ok(())
}

async fn get_admin_pro_exceptions(
    State(app): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<ProExceptionListResponse>> {
    require_admin_key(&app, &headers)?;
    let now = chrono::Utc::now();
    Ok(Json(ProExceptionListResponse {
        exceptions: app.list_pro_exceptions(now),
    }))
}

async fn put_admin_pro_exception(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(target_user_id): Path<Uuid>,
    Json(req): Json<GrantProExceptionRequest>,
) -> AppResult<Json<PlanEntitlementDto>> {
    require_admin_key(&app, &headers)?;
    let now = chrono::Utc::now();
    let entitlement = app.grant_pro_exception(target_user_id, req, now)?;
    Ok(Json(entitlement))
}

async fn delete_admin_pro_exception(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(target_user_id): Path<Uuid>,
) -> AppResult<Json<PlanEntitlementDto>> {
    require_admin_key(&app, &headers)?;
    let now = chrono::Utc::now();
    let entitlement = app.revoke_pro_exception(target_user_id, now)?;
    Ok(Json(entitlement))
}
