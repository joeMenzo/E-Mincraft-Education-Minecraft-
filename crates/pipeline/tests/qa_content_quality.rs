//! QA Suite 12 — Content Quality (M1 10-PDF Corpus in MockLlm + Opt-In Real LLM Suite)
//! Covers PRD §3.2 G3, §6.2 FR-202 AC, §15 Guardrails (0 verbatim, >=90% faithfulness,
//! hallucination flags <2%, Simpler measurably <= grade 5).

use emc_core::{verify_lexical_gate, verify_style_gate, GateVerdict, ReadingLevel};
use emc_pdf::{generate_m1_diverse_corpus, IngestOptions};
use emc_pipeline::PipelineOrchestrator;

#[tokio::test]
async fn m1_fr202_mock_corpus_10_diverse_pdfs_zero_verbatim_and_100pct_gates() {
    let orch = PipelineOrchestrator::default();
    let corpus = generate_m1_diverse_corpus();
    assert_eq!(corpus.len(), 10, "M1 corpus must contain 10 diverse PDFs");

    let mut total_kus = 0usize;
    let mut verbatim_incidents = 0usize;
    let mut faithfulness_passes = 0usize;

    for (idx, (name, pdf_bytes)) in corpus.into_iter().enumerate() {
        let res = orch
            .run_build(
                &format!("w_m1_{idx}"),
                &pdf_bytes,
                &IngestOptions::default(),
                |_, _| {},
            )
            .await
            .unwrap_or_else(|e| panic!("M1 PDF {name} failed build: {e:?}"));

        assert_eq!(
            res.manifest.coverage.covered, res.manifest.coverage.sections_total,
            "Coverage Gate failed on {name}"
        );
        let all_src: Vec<String> = res
            .document
            .extraction
            .sections
            .iter()
            .map(|s| s.cleaned_text.clone())
            .collect();

        for ku in res.kus.values() {
            total_kus += 1;
            let lex = verify_lexical_gate(&ku.levels.grade_8, &all_src, &[]);
            if lex.verdict != GateVerdict::Pass || ku.gate_results.lexical != GateVerdict::Pass {
                verbatim_incidents += 1;
            }
            if ku.gate_results.faithfulness == GateVerdict::Pass {
                faithfulness_passes += 1;
            }
            assert!(
                ku.gate_results.meaning_sim >= 0.72,
                "Meaning sim {} < 0.72 on {name}",
                ku.gate_results.meaning_sim
            );
            assert!(ku.levels.grade_8.split_whitespace().count() <= 120);
        }
    }

    assert!(total_kus >= 20);
    assert_eq!(
        verbatim_incidents, 0,
        "PRD §15 Guardrail: verbatim incidents MUST equal 0"
    );
    let faith_rate = (faithfulness_passes as f64) / (total_kus as f64);
    assert!(
        faith_rate >= 0.90,
        "PRD FR-202 AC: faithfulness pass rate {faith_rate:.2} < 0.90"
    );
}

#[tokio::test]
#[ignore = "BUG-018: No real LLM HTTP provider implemented in emc-pipeline (only MockLlm exists)"]
async fn m1_fr202_real_llm_10_pdfs_zero_verbatim_ge_90pct_faithfulness_and_simpler_le_grade5() {
    let provider = std::env::var("EMC_LLM_PROVIDER").unwrap_or_else(|_| "openai".to_string());
    let _api_key = std::env::var("EMC_LLM_API_KEY")
        .expect("Set EMC_LLM_API_KEY and EMC_LLM_PROVIDER=openai|anthropic|gemini");
    // Real LLM provider wiring check: emc-pipeline must instantiate a live HTTP LlmGateway
    // when EMC_LLM_PROVIDER != "mock" and run the 10-PDF M1 corpus (100 sampled KUs).
    assert_ne!(
        provider, "mock",
        "Real LLM suite requires a non-mock provider (BUG-018: only MockLlm is currently implemented)"
    );
    let _ = (verify_style_gate, ReadingLevel::Grade5);
    panic!(
        "BUG-018: Real LLM provider `{provider}` is not implemented in crates/pipeline/src/llm.rs (only MockLlm exists)"
    );
}
