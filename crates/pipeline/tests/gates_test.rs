use emc_core::GateVerdict;
use emc_pdf::{build_pdf_from_pages, generate_narrative_prose_pdf, IngestOptions};
use emc_pipeline::{
    verify_and_build_ku, ConceptNodeDraft, CostMeter, DeterministicEmbeddingProvider, LlmGateway,
    MockLlm, PipelineOrchestrator, StageArtifactCache,
};
use std::sync::Arc;

#[tokio::test]
async fn test_gate_regen_and_template_fallback() {
    let llm = MockLlm::new();
    let embedder = DeterministicEmbeddingProvider;
    let meter = CostMeter::default();
    let node = ConceptNodeDraft {
        id: "cn_adv_1".to_string(),
        label: "Chloroplast Photochemistry".to_string(),
        node_type: "process".to_string(),
        page_span: [12, 14],
        confidence: 0.91,
    };

    // Source text with `[TRIGGER_VERBATIM_BAD]` forces MockLlm to emit verbatim copies on all 3 attempts,
    // which must fail Gate 1 (Lexical Gate) 3 times and fall back to the deterministic verified-claims template!
    let bad_source = "[TRIGGER_VERBATIM_BAD] The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy.";
    let (ku, audits) = verify_and_build_ku(
        "ku_adv_1",
        "doc_adv",
        "r1",
        false,
        &node,
        bad_source,
        &[],
        vec!["qz_1".to_string()],
        true,
        &llm,
        &embedder,
        &meter,
    )
    .await
    .expect("fallback must succeed safely");

    assert_eq!(audits.len(), 4);
    assert_eq!(audits[0].lexical_verdict, GateVerdict::Fail);
    assert_eq!(audits[1].lexical_verdict, GateVerdict::Fail);
    assert_eq!(audits[2].lexical_verdict, GateVerdict::Fail);
    assert!(audits[3].used_template_fallback);
    assert!(ku.gate_results.used_template_fallback);
    assert!(ku.gate_results.qa_flagged);
    assert_eq!(ku.gate_results.lexical, GateVerdict::Pass);
}

#[tokio::test]
async fn test_faithfulness_judge_blocks_hallucination() {
    let llm = MockLlm::new();
    let meter = CostMeter::default();
    let verdict = llm
        .judge_faithfulness(
            "[TRIGGER_HALLUCINATION] Source text about plants.",
            "Candidate text.",
            "Think of it like a battery.",
            &[],
            &meter,
        )
        .await
        .unwrap();
    assert!(!verdict.entailed);
    assert!(!verdict.unsupported_claims.is_empty());
}

#[tokio::test]
async fn test_narrative_pdf_skips_mindmaps_and_mid_build_retry_resumes_from_cache() {
    let mock_llm = Arc::new(MockLlm::new());
    let cache = StageArtifactCache::new();
    let orchestrator = PipelineOrchestrator::new(
        mock_llm.clone(),
        Arc::new(DeterministicEmbeddingProvider),
        cache.clone(),
    );

    // 1. Pure narrative PDF -> every mind map must be `{available: false, reason: "purely_linear_content"}`
    let narr_bytes = generate_narrative_prose_pdf();
    let narr_res = orchestrator
        .run_build("w_narr", &narr_bytes, &IngestOptions::default(), |_, _| {})
        .await
        .expect("narrative build");
    for mm in narr_res.mindmaps.values() {
        assert!(!mm.is_available());
        let val = serde_json::to_value(mm).unwrap();
        assert_eq!(val["available"], serde_json::Value::Bool(false));
        assert_eq!(val["reason"], "purely_linear_content");
    }

    // 2. Mid-build failure & resume from StageArtifactCache without redoing cached stages
    let pages = vec![
        "# Chapter 1: Cells\n## 1.1 Light Capture\nSunlight enters the thylakoid membrane to split water and release oxygen while charging ATP and NADPH batteries for the plant cell.".to_string(),
        "# Chapter 2: Sugar\n## 2.1 Calvin Cycle\nThe Calvin cycle uses ATP and NADPH energy carriers to fix carbon dioxide into glucose molecules inside the stroma.".to_string(),
    ];
    let pdf_bytes = build_pdf_from_pages(&pages, None);
    let doc_preview = emc_pdf::ingest_pdf_bytes(&pdf_bytes, &IngestOptions::default()).unwrap();
    let sec2_id = doc_preview.extraction.sections[1].id.clone();

    // Inject transient timeout on section 2
    mock_llm.fail_section_once(&sec2_id);
    let err = orchestrator
        .run_build("w_retry", &pdf_bytes, &IngestOptions::default(), |_, _| {})
        .await
        .unwrap_err();
    assert_eq!(err, emc_core::ErrorCode::LlmStageTimeout);
    // Section 1 was already cached before Section 2 failed!
    assert!(!cache.is_empty());

    // Retrying succeeds and reuses Section 1's cached ConceptGraph!
    let resumed = orchestrator
        .run_build("w_retry", &pdf_bytes, &IngestOptions::default(), |_, _| {})
        .await
        .expect("resume after transient failure");
    assert_eq!(resumed.kus.len(), 2);
}
