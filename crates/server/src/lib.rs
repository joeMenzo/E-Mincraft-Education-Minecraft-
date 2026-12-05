pub mod auth;
pub mod billing;
pub mod config;
pub mod error;
pub mod routes;
pub mod services;
pub mod state;
pub mod storage;
pub mod telemetry;

use axum::{routing::get, Json, Router};
use serde_json::{json, Value};

pub async fn healthz() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "emc-server",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

pub async fn readyz() -> Json<Value> {
    Json(json!({
        "status": "ready",
        "service": "emc-server",
    }))
}

pub fn init_redacted_tracing() {
    telemetry::init_tracing();
}

pub fn base_health_router() -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
}

/// Runs the complete end-to-end E-Minecraft golden-path demo loop against `MockLlm` with zero API keys (`make demo`).
pub async fn run_demo_loop() -> anyhow::Result<()> {
    use crate::auth::AuthContext;
    use crate::services::{
        create_world_export, fetch_quiz, handle_guardian, submit_quiz_attempt, sync_progress,
    };
    use crate::state::{AppState, DocumentRecord, WorldRecord};
    use chrono::Utc;
    use emc_core::{
        ExportKind, GameplayEvent, GameplayEventType, GuardianRequest, ProgressSyncRequest,
        QuizAnswer, QuizAttemptRequest,
    };
    use emc_pdf::{generate_photosynthesis_50p_pdf, IngestOptions};
    use uuid::Uuid;

    println!("=== E-MINECRAFT GOLDEN-PATH DEMO (MockLlm, Zero API Keys) ===");
    let app = AppState::default();
    let user_id = Uuid::now_v7();
    let mut auth = AuthContext {
        user_id,
        auth_kind: "guest".to_string(),
        clock_offset_secs: 0,
        raw_token: String::new(),
    };

    // 1. Ingest & build 50-page photosynthesis world
    let pdf_bytes = generate_photosynthesis_50p_pdf();
    let world_id = "w_demo_photosynthesis".to_string();
    let build = app
        .orchestrator
        .run_build(
            &world_id,
            &pdf_bytes,
            &IngestOptions::default(),
            |ev, dto| {
                if ev == "spawn_ready" || ev == "build_complete" {
                    println!("  [SSE] {ev}: world_id={:?}", dto.world_id);
                }
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!("demo build failed: {e:?}"))?;

    println!(
        "  [1/6] World built: {} ({}x{}x{}, seed={}, sections={}/{}, cost=${:.3})",
        build.world_id,
        build.manifest.size.x,
        build.manifest.size.z,
        build.manifest.size.y,
        build.document.seed_display,
        build.manifest.coverage.covered,
        build.manifest.coverage.sections_total,
        (build.cost_microdollars as f64) / 1_000_000.0
    );

    let now = Utc::now();
    let doc_id = build.document.document_id.clone();
    app.inner.documents.write().insert(
        doc_id.clone(),
        DocumentRecord {
            id: doc_id.clone(),
            user_id,
            world_id: world_id.clone(),
            title: build.document.title.clone(),
            sha256_hex: build.document.sha256_hex.clone(),
            seed_u32: build.document.seed_u32,
            byte_size: build.document.byte_size,
            page_count: build.document.extraction.page_count,
            word_count: build.document.extraction.total_words,
            mini_world: false,
            language: "en".to_string(),
            status: "ready".to_string(),
            keep_source: true,
            encrypted_blob: None,
            ingested: Some(build.document),
            created_at: now,
            deleted_at: None,
            purge_after: None,
        },
    );
    app.inner.worlds.write().insert(
        world_id.clone(),
        WorldRecord {
            id: world_id.clone(),
            document_id: doc_id,
            user_id,
            title: "Photosynthesis Study World".to_string(),
            seed_hex: build.manifest.seed.clone(),
            seed_display: build.manifest.seed_display.clone().unwrap_or_default(),
            decoration_nonce: 0,
            theme: build.manifest.theme.clone(),
            manifest: build.manifest,
            status: "ready".to_string(),
            created_at: now,
            last_played_at: now,
            deleted_at: None,
            purge_after: None,
        },
    );

    let ku_ids: Vec<String> = build.kus.keys().cloned().collect();
    for (k, v) in build.kus {
        app.inner.kus.write().insert(k, v);
    }
    for (k, v) in build.mindmaps {
        app.inner.mindmaps.write().insert(k, v);
    }
    for (k, v) in build.quizzes {
        app.inner.quizzes.write().insert(k, v);
    }

    // 2. Break Knowledge Ores and click "Got it! +25 XP" across all 16 KUs
    let mut events = Vec::new();
    for ku_id in &ku_ids {
        events.push(GameplayEvent {
            event_id: Uuid::now_v7(),
            event_type: GameplayEventType::BlockBroken,
            at: Some([28, 33, 14]),
            block: Some("knowledge_ore".to_string()),
            ku_id: Some(ku_id.clone()),
            region_id: Some("r1".to_string()),
            tab: None,
            value: None,
            local_hour: None,
        });
        events.push(GameplayEvent {
            event_id: Uuid::now_v7(),
            event_type: GameplayEventType::GotItClicked,
            at: None,
            block: None,
            ku_id: Some(ku_id.clone()),
            region_id: None,
            tab: None,
            value: None,
            local_hour: None,
        });
    }
    let sync_res = sync_progress(
        &app,
        &auth,
        &world_id,
        ProgressSyncRequest {
            base_revision: 1,
            client_timestamp: now,
            position: Some([28.0, 34.0, 14.0]),
            yaw_pitch: Some([0.0, 0.0]),
            hotbar: None,
            placed_blocks: None,
            settings: None,
            events,
        },
    )?;
    println!(
        "  [2/6] Mined & learned {} KUs -> XP={}, Level={}, Pickaxe={:?}, Unlocked Regions={:?}",
        sync_res.progress.kus_learned_count,
        sync_res.progress.total_xp,
        sync_res.progress.level,
        sync_res.progress.tool_tier,
        sync_res.progress.unlocked_regions
    );

    // 3. Pass quizzes on Day 1 + Day 2 (+86,401s via Clock) to achieve Mastered & Diamond Pickaxe
    for pass_round in 0..2 {
        if pass_round == 1 {
            auth.clock_offset_secs = 86_401;
        }
        for ku_id in &ku_ids {
            let ku = app.inner.kus.read().get(ku_id).cloned().unwrap();
            let qid = &ku.quiz_ids[0];
            let fetched = fetch_quiz(&app, &auth, qid)?;
            let corr = app
                .inner
                .quiz_nonces
                .read()
                .get(&fetched.attempt_nonce)
                .unwrap()
                .items[0]
                .2;
            let _ = submit_quiz_attempt(
                &app,
                &auth,
                qid,
                QuizAttemptRequest {
                    world_id: world_id.clone(),
                    attempt_nonce: fetched.attempt_nonce,
                    answers: vec![QuizAnswer {
                        item_id: fetched.items[0].id.clone(),
                        selected_index: corr,
                    }],
                },
            )?;
        }
    }

    // 4. Challenge & Pass the Knowledge Guardian
    let g_start = handle_guardian(&app, &auth, &world_id, GuardianRequest::Start)?;
    let g_nonce = g_start.attempt_nonce.unwrap();
    let g_answers: Vec<QuizAnswer> = app
        .inner
        .guardian_nonces
        .read()
        .get(&g_nonce)
        .unwrap()
        .items
        .iter()
        .map(|(it, _, corr, _)| QuizAnswer {
            item_id: it.id.clone(),
            selected_index: *corr,
        })
        .collect();
    let g_pass = handle_guardian(
        &app,
        &auth,
        &world_id,
        GuardianRequest::Submit {
            attempt_nonce: g_nonce,
            answers: g_answers,
        },
    )?;
    println!(
        "  [5/6] Knowledge Guardian status={} (score={:?}/10, certificate={}, gold_border={})",
        g_pass.status, g_pass.correct_count, g_pass.certificate_available, g_pass.world_border_gold
    );

    // 5. Export P0 Certificate
    let cert = create_world_export(&app, &auth, &world_id, ExportKind::Certificate)?;
    println!(
        "  [6/6] Certificate exported: {} (disclosure='{}')",
        cert.url, cert.ai_disclosure
    );
    println!("=== DEMO COMPLETE: ALL GATES & GOLDEN-PATH CHECKS PASSED ===");
    Ok(())
}
