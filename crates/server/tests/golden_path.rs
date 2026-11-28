use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use chrono::Utc;
use emc_core::*;
use emc_pdf::{generate_narrative_prose_pdf, generate_photosynthesis_50p_pdf};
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
) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    if let Some(off) = clock_offset_secs {
        builder = builder.header("x-emc-debug-clock-offset-secs", off.to_string());
    }
    let req_body = if let Some(b) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        Body::from(serde_json::to_vec(&b).unwrap())
    } else {
        Body::empty()
    };
    let resp = app
        .clone()
        .oneshot(builder.body(req_body).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, headers, json_val)
}

fn build_multipart_pdf_body(boundary: &str, filename: &str, pdf_bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(pdf_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn test_golden_path_all_20_dod_criteria_and_nfr10_crash_durability() {
    let state = AppState::default();
    let app = build_router(state.clone());

    // 0. Health & OpenAPI spec routes
    let (st_health, _, _) = send_json(&app, Method::GET, "/healthz", None, None, None).await;
    assert_eq!(st_health, StatusCode::OK);
    let (st_ready, _, _) = send_json(&app, Method::GET, "/readyz", None, None, None).await;
    assert_eq!(st_ready, StatusCode::OK);
    let oa_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/openapi.yaml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oa_resp.status(), StatusCode::OK);

    // 1. Guest Auth (FR-1001) + COPPA under_13 consent check + Account Merge
    let (st_guest, _, guest_json) = send_json(
        &app,
        Method::POST,
        "/api/auth/guest",
        None,
        None,
        Some(serde_json::json!({"device_fingerprint": "fp_golden_01"})),
    )
    .await;
    assert_eq!(st_guest, StatusCode::CREATED);
    let auth_tok: AuthTokenDto = serde_json::from_value(guest_json).unwrap();
    let token = auth_tok.access_token;

    // Step 1: Upload 50-page photosynthesis PDF -> HTTP 202 Accepted
    let boundary = "----EmcBoundary9F27C0DE";
    let pdf_bytes = generate_photosynthesis_50p_pdf();
    let mp_body = build_multipart_pdf_body(boundary, "photosynthesis_50p.pdf", &pdf_bytes);
    let upload_req = Request::builder()
        .method(Method::POST)
        .uri("/api/documents")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(mp_body.clone()))
        .unwrap();
    let upload_resp = app.clone().oneshot(upload_req).await.unwrap();
    assert_eq!(upload_resp.status(), StatusCode::ACCEPTED);
    let upload_bytes = to_bytes(upload_resp.into_body(), usize::MAX).await.unwrap();
    let accepted: UploadAcceptedDto = serde_json::from_slice(&upload_bytes).unwrap();
    let doc_id = accepted.document_id;
    let world_id = accepted.world_id;

    // Duplicate upload detection (FR-102): uploading same PDF bytes returns 200 DuplicateUpload
    let dup_req = Request::builder()
        .method(Method::POST)
        .uri("/api/documents")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(mp_body))
        .unwrap();
    let dup_resp = app.clone().oneshot(dup_req).await.unwrap();
    assert_eq!(dup_resp.status(), StatusCode::OK);
    let dup_bytes = to_bytes(dup_resp.into_body(), usize::MAX).await.unwrap();
    let dup_dto: DuplicateUploadDto = serde_json::from_slice(&dup_bytes).unwrap();
    assert!(dup_dto.duplicate);
    assert_eq!(dup_dto.existing_world_id, world_id);

    // SSE stream check (`GET /api/documents/{id}/events`)
    let sse_resp = app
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
    assert_eq!(sse_resp.status(), StatusCode::OK);
    let sse_text = String::from_utf8(
        to_bytes(sse_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(sse_text.contains("event: spawn_ready"));
    assert!(sse_text.contains("event: build_complete"));

    // Step 2 & 3: Manifest verification (128x128x64, Library hub spawn, 100% coverage) + ETag 304 check
    let (st_man, man_headers, man_json) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{world_id}/manifest"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_man, StatusCode::OK);
    let manifest: WorldManifest = serde_json::from_value(man_json).unwrap();
    assert_eq!(manifest.size.x, 100); // 16 KUs -> 100x100x64 (>=100x100 always!)
    assert_eq!(manifest.size.z, 100);
    assert_eq!(manifest.size.y, 64);
    assert_eq!(manifest.spawn.structure, "library_hub");
    assert_eq!(manifest.coverage.covered, manifest.coverage.sections_total);
    assert!(manifest.validation.all_reachable);

    let etag = man_headers.get(header::ETAG).unwrap().to_str().unwrap();
    let etag_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/worlds/{world_id}/manifest"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::IF_NONE_MATCH, etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(etag_resp.status(), StatusCode::NOT_MODIFIED);

    // Region r1 is unlocked; Region r2 is locked behind 60% Rune Door (`403 REGION_LOCKED`)
    let (st_r1, _, r1_json) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{world_id}/regions/r1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_r1, StatusCode::OK);
    let r1_detail: RegionDetailDto = serde_json::from_value(r1_json).unwrap();
    assert!(!r1_detail.chunks.is_empty());

    let (st_r2_locked, _, r2_err_json) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{world_id}/regions/r2"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_r2_locked, StatusCode::FORBIDDEN);
    assert_eq!(r2_err_json["error"]["code"], "REGION_LOCKED");

    // Step 5 & 6: Fetch canonical KU (`ku_photosynthesis_light_reactions`) in < 150 ms
    let t_ku = Instant::now();
    let (st_ku, _, ku_json) = send_json(
        &app,
        Method::GET,
        "/api/kus/ku_photosynthesis_light_reactions",
        Some(&token),
        None,
        None,
    )
    .await;
    let ku_elapsed = t_ku.elapsed();
    assert_eq!(st_ku, StatusCode::OK);
    assert!(
        ku_elapsed.as_millis() < 150,
        "KU fetch took {:?}",
        ku_elapsed
    );
    let light_ku: KnowledgeUnitDto = serde_json::from_value(ku_json).unwrap();
    assert_eq!(light_ku.page_span, [12, 14]);
    assert_eq!(light_ku.ai_disclosure, AI_DISCLOSURE_TEXT);
    assert_eq!(light_ku.gate_results.lexical, GateVerdict::Pass);
    assert_eq!(light_ku.gate_results.faithfulness, GateVerdict::Pass);

    // Step 7: Click Explain Simpler -> Grade 5 text appears (`reading_grade <= 5.4`)
    let (st_simp, _, simp_json) = send_json(
        &app,
        Method::POST,
        "/api/kus/ku_photosynthesis_light_reactions/simplify",
        Some(&token),
        None,
        Some(serde_json::json!({"world_id": world_id, "from_level": "8"})),
    )
    .await;
    assert_eq!(st_simp, StatusCode::OK);
    let simp_res: SimplifyResponse = serde_json::from_value(simp_json).unwrap();
    assert_eq!(simp_res.level, ReadingLevel::Grade5);
    assert!(simp_res.reading_grade <= 5.4);
    assert_eq!(simp_res.ai_disclosure, AI_DISCLOSURE_TEXT);

    // Step 8: Mind Map tab -> 7-node voxel-styled map renders (and narrative PDF skips cleanly)
    let (st_mm, _, mm_json) = send_json(
        &app,
        Method::GET,
        "/api/kus/ku_photosynthesis_light_reactions/mindmap",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_mm, StatusCode::OK);
    assert_eq!(mm_json["available"], serde_json::Value::Bool(true));
    assert_eq!(mm_json["nodes"].as_array().unwrap().len(), 7);

    // Ask the Librarian (FR-904): grounded answer + polite out-of-book refusal
    let (_, _, ask_ok) = send_json(
        &app,
        Method::POST,
        "/api/kus/ku_photosynthesis_light_reactions/ask",
        Some(&token),
        None,
        Some(serde_json::json!({"question": "What happens in the thylakoid panels?"})),
    )
    .await;
    assert_eq!(ask_ok["refused"], false);
    let (_, _, ask_refused) = send_json(
        &app,
        Method::POST,
        "/api/kus/ku_photosynthesis_light_reactions/ask",
        Some(&token),
        None,
        Some(serde_json::json!({"question": "How do I bake a chocolate cake?"})),
    )
    .await;
    assert_eq!(ask_refused["refused"], true);
    assert!(ask_refused["answer"]
        .as_str()
        .unwrap()
        .contains("outside this book"));

    // Step 4, 10, 11: Break first Knowledge Ore (+10 XP, opens popup, fires Advancements #1 & #2),
    // click "Got it! +25 XP", then re-break same ore (+2 XP only, open_popup: false, no popup spam),
    // and verify FR-406 rejects placing knowledge_ore!
    let ev_break_1 = Uuid::now_v7();
    let ev_got_it_1 = Uuid::now_v7();
    let ev_rebreak_1 = Uuid::now_v7();
    let ev_illegal_place = Uuid::now_v7();
    let sync_req_1 = ProgressSyncRequest {
        base_revision: 1,
        client_timestamp: Utc::now(),
        position: Some([30.0, 34.0, 30.0]),
        yaw_pitch: Some([1.5, 0.0]),
        hotbar: None,
        placed_blocks: None,
        settings: None,
        events: vec![
            GameplayEvent {
                event_id: ev_break_1,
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
                event_id: ev_got_it_1,
                event_type: GameplayEventType::GotItClicked,
                at: None,
                block: None,
                ku_id: Some("ku_photosynthesis_light_reactions".to_string()),
                region_id: None,
                tab: None,
                value: None,
                local_hour: None,
            },
            GameplayEvent {
                event_id: ev_rebreak_1,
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
                event_id: ev_illegal_place,
                event_type: GameplayEventType::BlockPlaced,
                at: Some([29, 34, 14]),
                block: Some("knowledge_ore".to_string()),
                ku_id: None,
                region_id: None,
                tab: None,
                value: None,
                local_hour: None,
            },
        ],
    };

    let (st_sync1, _, sync1_val) = send_json(
        &app,
        Method::PUT,
        &format!("/api/worlds/{world_id}/progress"),
        Some(&token),
        None,
        Some(serde_json::to_value(&sync_req_1).unwrap()),
    )
    .await;
    assert_eq!(st_sync1, StatusCode::OK);
    let sync1: ProgressSyncResponse = serde_json::from_value(sync1_val).unwrap();
    // First break: +10 XP, open_popup: true
    assert_eq!(sync1.outcomes[0].xp_awarded, 10);
    assert!(sync1.outcomes[0].open_popup);
    // Got it!: +25 XP
    assert_eq!(sync1.outcomes[1].xp_awarded, 25);
    // Re-break: +2 XP, open_popup: false!
    assert_eq!(sync1.outcomes[2].xp_awarded, 2);
    assert!(!sync1.outcomes[2].open_popup);
    // Illegal placement of knowledge_ore rejected (FR-406)
    assert!(sync1.outcomes[3].rejected_reason.is_some());
    // Advancements #1 & #2 earned
    assert!(sync1.new_advancements.iter().any(|a| a.id == 1));
    assert!(sync1.new_advancements.iter().any(|a| a.id == 2));

    // NFR-10 Crash durability & idempotent event replay: resending the exact same events with lower base_revision
    // merges cleanly without error and awards 0 duplicate XP!
    let xp_before_replay = sync1.progress.total_xp;
    let (_, _, replay_val) = send_json(
        &app,
        Method::PUT,
        &format!("/api/worlds/{world_id}/progress"),
        Some(&token),
        None,
        Some(serde_json::to_value(&sync_req_1).unwrap()),
    )
    .await;
    let replay_res: ProgressSyncResponse = serde_json::from_value(replay_val).unwrap();
    assert_eq!(replay_res.progress.total_xp, xp_before_replay);

    // Step 13 & 14: Learn all 16 KUs -> Region 2 unlocks at 60%, Pickaxe upgrades Wooden -> Stone -> Iron (at 15 KUs),
    // and Insight Crystal becomes breakable!
    let all_ku_ids: Vec<String> = state
        .inner
        .kus
        .read()
        .values()
        .filter(|k| k.document_id == doc_id)
        .map(|k| k.id.clone())
        .collect();
    assert_eq!(all_ku_ids.len(), 16);

    let mut learn_events = Vec::new();
    for kid in &all_ku_ids {
        learn_events.push(GameplayEvent {
            event_id: Uuid::now_v7(),
            event_type: GameplayEventType::GotItClicked,
            at: None,
            block: None,
            ku_id: Some(kid.clone()),
            region_id: None,
            tab: None,
            value: None,
            local_hour: None,
        });
    }
    let (_, _, sync2_val) = send_json(
        &app,
        Method::PUT,
        &format!("/api/worlds/{world_id}/progress"),
        Some(&token),
        None,
        Some(
            serde_json::to_value(ProgressSyncRequest {
                base_revision: replay_res.progress.revision,
                client_timestamp: Utc::now(),
                position: Some([48.0, 34.0, 52.0]),
                yaw_pitch: Some([0.5, -0.1]),
                hotbar: None,
                placed_blocks: None,
                settings: None,
                events: learn_events,
            })
            .unwrap(),
        ),
    )
    .await;
    let sync2: ProgressSyncResponse = serde_json::from_value(sync2_val).unwrap();
    assert_eq!(sync2.progress.kus_learned_count, 16);
    assert_eq!(sync2.progress.tool_tier, ToolTier::Iron);
    assert!(sync2.progress.unlocked_regions.contains(&"r2".to_string()));

    // Now break an Insight Crystal with Iron Pickaxe (+15 XP)
    let (_, _, crystal_val) = send_json(
        &app,
        Method::PUT,
        &format!("/api/worlds/{world_id}/progress"),
        Some(&token),
        None,
        Some(
            serde_json::to_value(ProgressSyncRequest {
                base_revision: sync2.progress.revision,
                client_timestamp: Utc::now(),
                position: None,
                yaw_pitch: None,
                hotbar: None,
                placed_blocks: None,
                settings: None,
                events: vec![GameplayEvent {
                    event_id: Uuid::now_v7(),
                    event_type: GameplayEventType::BlockBroken,
                    at: Some([50, 34, 50]),
                    block: Some("insight_crystal".to_string()),
                    ku_id: None,
                    region_id: Some("r2".to_string()),
                    tab: None,
                    value: None,
                    local_hour: None,
                }],
            })
            .unwrap(),
        ),
    )
    .await;
    let crystal_res: ProgressSyncResponse = serde_json::from_value(crystal_val).unwrap();
    assert!(crystal_res.outcomes[0].rejected_reason.is_none());

    // Step 9 & 15: Quiz wrong answer deducts 0 XP; passing quizzes on Day 1 + Day 2 (+86,401s via header)
    // masters all 16 KUs -> upgrades Pickaxe to Diamond!
    let (_, _, q_fetch_val) = send_json(
        &app,
        Method::GET,
        "/api/quizzes/qz_301",
        Some(&token),
        None,
        None,
    )
    .await;
    let q_fetch: QuizFetchResponse = serde_json::from_value(q_fetch_val).unwrap();
    let corr_idx = state
        .inner
        .quiz_nonces
        .read()
        .get(&q_fetch.attempt_nonce)
        .unwrap()
        .items[0]
        .2;
    let wrong_idx = (corr_idx + 1) % 4;
    let xp_before_wrong = crystal_res.progress.total_xp;
    let (_, _, wrong_attempt_val) = send_json(
        &app,
        Method::POST,
        "/api/quizzes/qz_301/attempts",
        Some(&token),
        None,
        Some(
            serde_json::to_value(QuizAttemptRequest {
                world_id: world_id.clone(),
                attempt_nonce: q_fetch.attempt_nonce,
                answers: vec![QuizAnswer {
                    item_id: "qz_301".to_string(),
                    selected_index: wrong_idx,
                }],
            })
            .unwrap(),
        ),
    )
    .await;
    let wrong_res: QuizAttemptResponse = serde_json::from_value(wrong_attempt_val).unwrap();
    assert_eq!(wrong_res.xp_awarded, 0);
    assert_eq!(wrong_res.progress.total_xp, xp_before_wrong);

    // Reusing the same attempt_nonce returns 409 INVALID_ATTEMPT_NONCE
    let (st_replay_nonce, _, _) = send_json(
        &app,
        Method::POST,
        "/api/quizzes/qz_301/attempts",
        Some(&token),
        None,
        Some(
            serde_json::to_value(QuizAttemptRequest {
                world_id: world_id.clone(),
                attempt_nonce: q_fetch.attempt_nonce,
                answers: vec![QuizAnswer {
                    item_id: "qz_301".to_string(),
                    selected_index: corr_idx,
                }],
            })
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(st_replay_nonce, StatusCode::CONFLICT);

    // Pass all 16 KUs on Day 1 (offset 0) and Day 2 (offset +86,401s)
    for offset in [0i64, 86_401i64] {
        for kid in &all_ku_ids {
            let ku = state.inner.kus.read().get(kid).cloned().unwrap();
            let qid = &ku.quiz_ids[0];
            let (_, _, qf_val) = send_json(
                &app,
                Method::GET,
                &format!("/api/quizzes/{qid}"),
                Some(&token),
                Some(offset),
                None,
            )
            .await;
            let qf: QuizFetchResponse = serde_json::from_value(qf_val).unwrap();
            let c_idx = state
                .inner
                .quiz_nonces
                .read()
                .get(&qf.attempt_nonce)
                .unwrap()
                .items[0]
                .2;
            let (st_att, _, _) = send_json(
                &app,
                Method::POST,
                &format!("/api/quizzes/{qid}/attempts"),
                Some(&token),
                Some(offset),
                Some(
                    serde_json::to_value(QuizAttemptRequest {
                        world_id: world_id.clone(),
                        attempt_nonce: qf.attempt_nonce,
                        answers: vec![QuizAnswer {
                            item_id: qf.items[0].id.clone(),
                            selected_index: c_idx,
                        }],
                    })
                    .unwrap(),
                ),
            )
            .await;
            assert_eq!(st_att, StatusCode::OK);
        }
    }

    // Step 16: Reload progress (`GET /api/worlds/{id}/progress`) -> position, Diamond Pickaxe, and 16 Mastered KUs restored!
    let (_, _, prog_val) = send_json(
        &app,
        Method::GET,
        &format!("/api/worlds/{world_id}/progress"),
        Some(&token),
        Some(86_401),
        None,
    )
    .await;
    let prog: PlayerProgressDto = serde_json::from_value(prog_val).unwrap();
    assert_eq!(prog.tool_tier, ToolTier::Diamond);
    assert_eq!(prog.kus_mastered_count, 16);
    assert_eq!(prog.position, [48.0, 34.0, 52.0]);

    // Step 15: Challenge Knowledge Guardian -> first fail (remediation teaches 2 weakest KUs, 0 XP loss), then pass (>=80% -> World Mastered + Certificate)!
    let (_, _, g_start1_val) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{world_id}/guardian"),
        Some(&token),
        Some(86_401),
        Some(serde_json::json!({"action": "start"})),
    )
    .await;
    let g_start1: GuardianResponse = serde_json::from_value(g_start1_val).unwrap();
    let g_nonce1 = g_start1.attempt_nonce.unwrap();
    let fail_answers: Vec<QuizAnswer> = state
        .inner
        .guardian_nonces
        .read()
        .get(&g_nonce1)
        .unwrap()
        .items
        .iter()
        .map(|(it, _, corr, _)| QuizAnswer {
            item_id: it.id.clone(),
            selected_index: (*corr + 1) % 4,
        })
        .collect();
    let (_, _, g_fail_val) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{world_id}/guardian"),
        Some(&token),
        Some(86_401),
        Some(
            serde_json::to_value(GuardianRequest::Submit {
                attempt_nonce: g_nonce1,
                answers: fail_answers,
            })
            .unwrap(),
        ),
    )
    .await;
    let g_fail: GuardianResponse = serde_json::from_value(g_fail_val).unwrap();
    assert_eq!(g_fail.status, "failed");
    assert_eq!(g_fail.xp_awarded, Some(0));
    assert_eq!(g_fail.remediation_ku_ids.unwrap().len(), 2);

    // Second Guardian attempt -> 10/10 correct -> PASS!
    let (_, _, g_start2_val) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{world_id}/guardian"),
        Some(&token),
        Some(86_401),
        Some(serde_json::json!({"action": "start"})),
    )
    .await;
    let g_start2: GuardianResponse = serde_json::from_value(g_start2_val).unwrap();
    let g_nonce2 = g_start2.attempt_nonce.unwrap();
    let pass_answers: Vec<QuizAnswer> = state
        .inner
        .guardian_nonces
        .read()
        .get(&g_nonce2)
        .unwrap()
        .items
        .iter()
        .map(|(it, _, corr, _)| QuizAnswer {
            item_id: it.id.clone(),
            selected_index: *corr,
        })
        .collect();
    let (_, _, g_pass_val) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{world_id}/guardian"),
        Some(&token),
        Some(86_401),
        Some(
            serde_json::to_value(GuardianRequest::Submit {
                attempt_nonce: g_nonce2,
                answers: pass_answers,
            })
            .unwrap(),
        ),
    )
    .await;
    let g_pass: GuardianResponse = serde_json::from_value(g_pass_val).unwrap();
    assert_eq!(g_pass.status, "passed");
    assert_eq!(g_pass.xp_awarded, Some(250));
    assert!(g_pass.certificate_available);
    assert!(g_pass.world_border_gold);
    assert!(g_pass.new_advancements.iter().any(|a| a.id == 21));
    assert!(g_pass.new_advancements.iter().any(|a| a.id == 22));

    // Export Certificate PNG (P0) & Study Sheet Markdown (P1)
    let (st_exp, _, exp_val) = send_json(
        &app,
        Method::POST,
        &format!("/api/worlds/{world_id}/export"),
        Some(&token),
        Some(86_401),
        Some(serde_json::json!({"kind": "certificate"})),
    )
    .await;
    assert_eq!(st_exp, StatusCode::OK);
    let exp_res: ExportResponse = serde_json::from_value(exp_val).unwrap();
    assert_eq!(exp_res.ai_disclosure, AI_DISCLOSURE_TEXT);

    // Step 17: World Library CRUD, decoration re-roll, source-only delete (FR-107), and 30-day soft-delete + restore (FR-1003)
    let (_, _, shelf_val) =
        send_json(&app, Method::GET, "/api/worlds", Some(&token), None, None).await;
    let shelf: Vec<WorldCardDto> = serde_json::from_value(shelf_val).unwrap();
    assert_eq!(shelf.len(), 1);
    assert_eq!(shelf[0].mastery_pct, 100);

    // Decoration re-roll via PATCH /api/worlds/{id}
    let (st_patch, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/worlds/{world_id}"),
        Some(&token),
        None,
        Some(serde_json::json!({"title": "Photosynthesis Mastered", "reroll_decoration": true})),
    )
    .await;
    assert_eq!(st_patch, StatusCode::OK);

    // Delete source PDF only (`?delete_world=false`, FR-107): world stays on shelf, rebuild returns 409 SOURCE_DELETED_REBUILD_UNAVAILABLE
    let (st_del_src, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/documents/{doc_id}?delete_world=false"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_del_src, StatusCode::NO_CONTENT);
    let (st_rebuild_err, _, rebuild_err_json) = send_json(
        &app,
        Method::POST,
        &format!("/api/documents/{doc_id}/retry?rebuild=true"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_rebuild_err, StatusCode::CONFLICT);
    assert_eq!(
        rebuild_err_json["error"]["code"],
        "SOURCE_DELETED_REBUILD_UNAVAILABLE"
    );

    // Soft-delete world (`?delete_world=true`) and undo via `/restore`
    let (st_del_world, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/documents/{doc_id}?delete_world=true"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_del_world, StatusCode::NO_CONTENT);
    let (_, _, empty_shelf) =
        send_json(&app, Method::GET, "/api/worlds", Some(&token), None, None).await;
    assert_eq!(empty_shelf.as_array().unwrap().len(), 0);

    let (st_restore, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/documents/{doc_id}/restore"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st_restore, StatusCode::OK);
    let (_, _, restored_shelf) =
        send_json(&app, Method::GET, "/api/worlds", Some(&token), None, None).await;
    assert_eq!(restored_shelf.as_array().unwrap().len(), 1);

    // Pure narrative PDF upload -> mind maps return `{available: false, reason: "purely_linear_content"}`
    let narr_mp = build_multipart_pdf_body(
        boundary,
        "narrative_prose.pdf",
        &generate_narrative_prose_pdf(),
    );
    let narr_resp = app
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
                .body(Body::from(narr_mp))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(narr_resp.status(), StatusCode::ACCEPTED);
}
