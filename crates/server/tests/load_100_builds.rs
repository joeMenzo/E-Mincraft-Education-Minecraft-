use emc_pdf::{generate_photosynthesis_50p_pdf, IngestOptions};
use emc_pipeline::PipelineOrchestrator;
use std::sync::Arc;
use std::time::Instant;

#[tokio::test]
async fn test_100_concurrent_builds_nfr13_without_p95_breach() {
    let orchestrator = Arc::new(PipelineOrchestrator::default());
    let pdf_bytes = Arc::new(generate_photosynthesis_50p_pdf());

    let started = Instant::now();
    let mut handles = Vec::with_capacity(100);

    for i in 0..100usize {
        let orch = orchestrator.clone();
        let bytes = pdf_bytes.clone();
        handles.push(tokio::spawn(async move {
            let wid = format!("w_load_{i}");
            let t0 = Instant::now();
            let res = orch
                .run_build(&wid, &bytes, &IngestOptions::default(), |_, _| {})
                .await
                .expect("concurrent build must succeed");
            assert!(res.manifest.validation.all_reachable);
            t0.elapsed().as_millis() as u64
        }));
    }

    let mut durations_ms = Vec::with_capacity(100);
    for h in handles {
        durations_ms.push(h.await.expect("worker task panicked"));
    }
    durations_ms.sort_unstable();

    let p50_ms = durations_ms[49];
    let p95_ms = durations_ms[94];
    let total_elapsed = started.elapsed();

    // NFR-01 / NFR-02 / NFR-13: p50 <= 60,000 ms, p95 <= 150,000 ms across 100 concurrent builds
    assert!(p50_ms <= 60_000, "p50_ms={p50_ms} exceeded 60s");
    assert!(p95_ms <= 150_000, "p95_ms={p95_ms} exceeded 150s");
    assert!(total_elapsed.as_secs() <= 150);
}
