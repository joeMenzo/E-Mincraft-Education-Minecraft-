use emc_pdf::{generate_photosynthesis_50p_pdf, IngestOptions};
use emc_pipeline::PipelineOrchestrator;

#[tokio::test]
async fn test_50p_build_cost_within_nfr11_budget() {
    let orchestrator = PipelineOrchestrator::default();
    let pdf_bytes = generate_photosynthesis_50p_pdf();
    let res = orchestrator
        .run_build("w_cost", &pdf_bytes, &IngestOptions::default(), |_, _| {})
        .await
        .expect("50p build");

    // NFR-11: Cost per 50-page world <= $0.35 (350_000 microdollars)
    assert!(
        res.cost_microdollars <= 350_000,
        "cost {} microdollars exceeded 350_000 ($0.35) target",
        res.cost_microdollars
    );
    assert!(res.cost_microdollars > 0);
}
