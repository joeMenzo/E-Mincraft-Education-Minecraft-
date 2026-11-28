//! QA Suite 9 (Server Latency & 100-Concurrent-User Load Driver)
//! Covers NFR-01 (spawn <=60s p50 / <=150s p95), NFR-02 (full <=5m p95),
//! NFR-04 (cached KU <150ms), NFR-05 (Explain Simpler <4s p95), NFR-13 (100 concurrent builds).

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use emc_core::UploadAcceptedDto;
use emc_pdf::{generate_photosynthesis_50p_pdf, IngestOptions};
use emc_pipeline::PipelineOrchestrator;
use emc_server::routes::build_router;
use emc_server::state::AppState;
use std::sync::Arc;
use std::time::Instant;
use tower::ServiceExt;

#[tokio::test]
async fn nfr04_nfr05_cached_ku_and_explain_simpler_p95_latency_budgets() {
    let app = build_router(AppState::default());

    let guest = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/guest")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"device_fingerprint":"perf_fp"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let gv: serde_json::Value =
        serde_json::from_slice(&to_bytes(guest.into_body(), usize::MAX).await.unwrap()).unwrap();
    let tok = gv["access_token"].as_str().unwrap().to_string();

    let boundary = "----PerfUp";
    let mut mp = Vec::new();
    mp.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    mp.extend_from_slice(&generate_photosynthesis_50p_pdf());
    mp.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let up = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header(header::AUTHORIZATION, format!("Bearer {tok}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(mp))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(up.status(), StatusCode::ACCEPTED);
    let accepted: UploadAcceptedDto =
        serde_json::from_slice(&to_bytes(up.into_body(), usize::MAX).await.unwrap()).unwrap();

    // NFR-04: 50 cached KU fetches -> p95 must be < 150ms (server target < 15ms)
    let mut ku_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/kus/ku_photosynthesis_light_reactions")
                    .header(header::AUTHORIZATION, format!("Bearer {tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        ku_us.push(t0.elapsed().as_micros());
    }
    ku_us.sort_unstable();
    let ku_p95_ms = ku_us[47] as f64 / 1000.0;
    eprintln!("[PERF NFR-04] GET /api/kus/:id p95={ku_p95_ms:.3}ms (budget <150ms)");
    assert!(ku_p95_ms < 150.0);

    // NFR-05: 20 Explain Simpler calls -> p95 < 4000ms and cached thereafter
    let mut simp_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/kus/ku_photosynthesis_light_reactions/simplify")
                    .header(header::AUTHORIZATION, format!("Bearer {tok}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&serde_json::json!({
                            "world_id": accepted.world_id,
                            "from_level": "8"
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        simp_us.push(t0.elapsed().as_micros());
    }
    simp_us.sort_unstable();
    let simp_p95_ms = simp_us[18] as f64 / 1000.0;
    eprintln!("[PERF NFR-05] POST /api/kus/:id/simplify p95={simp_p95_ms:.3}ms (budget <4000ms)");
    assert!(simp_p95_ms < 4000.0);
}

#[tokio::test]
async fn nfr13_load_100_concurrent_builds_spawn_p50_le_60s_p95_le_150s_full_p95_le_300s() {
    let orch = Arc::new(PipelineOrchestrator::default());
    let pdf = Arc::new(generate_photosynthesis_50p_pdf());

    let mut handles = Vec::with_capacity(100);
    for i in 0..100usize {
        let o = orch.clone();
        let bytes = pdf.clone();
        handles.push(tokio::spawn(async move {
            let t0 = Instant::now();
            let mut spawn_ms: Option<u64> = None;
            let res = o
                .run_build(
                    &format!("w_nfr13_{i}"),
                    &bytes,
                    &IngestOptions::default(),
                    |ev_name, _| {
                        if ev_name == "spawn_ready" && spawn_ms.is_none() {
                            spawn_ms = Some(t0.elapsed().as_millis() as u64);
                        }
                    },
                )
                .await
                .expect("concurrent build must succeed");
            assert!(res.manifest.validation.all_reachable);
            let full_ms = t0.elapsed().as_millis() as u64;
            (spawn_ms.unwrap_or(full_ms), full_ms)
        }));
    }

    let mut spawns = Vec::with_capacity(100);
    let mut fulls = Vec::with_capacity(100);
    for h in handles {
        let (s, f) = h.await.expect("no worker panic");
        spawns.push(s);
        fulls.push(f);
    }
    spawns.sort_unstable();
    fulls.sort_unstable();
    eprintln!(
        "[LOAD NFR-13] 100 concurrent builds: spawn p50={}ms p95={}ms | full p95={}ms",
        spawns[49], spawns[94], fulls[94]
    );
    assert!(spawns[49] <= 60_000, "NFR-01 spawn p50 breach");
    assert!(spawns[94] <= 150_000, "NFR-01 spawn p95 breach");
    assert!(fulls[94] <= 300_000, "NFR-02 full build p95 breach");
}
