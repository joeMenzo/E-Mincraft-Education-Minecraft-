use emc_pdf::{generate_textbook_96p_42sec_pdf, IngestOptions};
use emc_pipeline::PipelineOrchestrator;

#[tokio::test]
async fn test_96p_42sec_coverage_gate_ac() {
    let orchestrator = PipelineOrchestrator::default();
    let pdf_bytes = generate_textbook_96p_42sec_pdf();
    let mut sse_names = Vec::new();
    let result = orchestrator
        .run_build("w_96p", &pdf_bytes, &IngestOptions::default(), |name, _| {
            sse_names.push(name.to_string());
        })
        .await
        .expect("96p 42-section textbook must pass 100% coverage gate");

    assert_eq!(result.manifest.coverage.sections_total, 42);
    assert_eq!(result.manifest.coverage.covered, 42);
    assert_eq!(result.kus.len(), 42);
    assert_eq!(result.manifest.coverage.exclusions.len(), 4);

    // Ordering guarantee (CONTRACTS.md §4): spawn_ready precedes region_ready, build_complete is last
    let spawn_pos = sse_names.iter().position(|n| n == "spawn_ready").unwrap();
    let first_region_pos = sse_names.iter().position(|n| n == "region_ready").unwrap();
    let complete_pos = sse_names
        .iter()
        .position(|n| n == "build_complete")
        .unwrap();
    assert!(spawn_pos < first_region_pos);
    assert_eq!(complete_pos, sse_names.len() - 1);
}
