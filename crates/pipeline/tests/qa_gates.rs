//! QA Suite 2 — Gate Tests (`emc-pipeline` + `emc-core::gates`)
//! Covers PRD §7.2 (Coverage Gate), §7.4 (4 Paraphrase/Grounding Gates), §7.5 (Mind Map Skip),
//! §20.5 (BAD vs GOOD copy), FR-105, FR-202..205, FR-601..603.

use emc_core::{
    verify_lexical_gate, verify_style_gate, GateVerdict, MindMapPayload, ReadingLevel,
    VerifiedClaim, DEFAULT_GRADE_TOLERANCE,
};
use emc_pdf::{
    generate_golden_50p_42sec_pdf, generate_math_table_figure_pdf, generate_narrative_prose_pdf,
    generate_rich_science_pdf, generate_textbook_96p_42sec_pdf, IngestOptions,
};
use emc_pipeline::{
    build_verified_claims_template, cosine_similarity, verify_and_build_ku, verify_coverage_gate,
    ConceptNodeDraft, CostMeter, DeterministicEmbeddingProvider, EmbeddingProvider, LlmGateway,
    MockLlm, PipelineOrchestrator, StageArtifactCache, MIN_MEANING_SIMILARITY,
};
use std::sync::Arc;

#[test]
fn fr202_lexical_gate_20_5_bad_verbatim_must_fail() {
    let source = vec![
        "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy."
            .to_string(),
    ];
    let bad = "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy.";
    let res = verify_lexical_gate(bad, &source, &["thylakoid".to_string()]);
    assert_eq!(res.verdict, GateVerdict::Fail, "§20.5 BAD copy MUST fail");
    assert!(res.longest_common_run > 6);
    assert!(res.shared_8grams > 0);
}

#[test]
fn fr202_lexical_gate_20_5_good_paraphrase_must_pass() {
    let source = vec![
        "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy."
            .to_string(),
    ];
    let good = "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water apart — releasing the oxygen you're breathing right now — and charges two carrier molecules, ATP and NADPH. Think of it like solar panels charging batteries for a kitchen that cooks later. Those batteries power the next stage, where sugar actually gets built. Follow the batteries: the Calvin Cycle ore is deeper in this forest.";
    let res = verify_lexical_gate(
        good,
        &source,
        &[
            "thylakoid".to_string(),
            "ATP".to_string(),
            "NADPH".to_string(),
            "Calvin cycle".to_string(),
        ],
    );
    assert_eq!(res.verdict, GateVerdict::Pass);
    assert!(res.longest_common_run <= 6);
    assert_eq!(res.shared_8grams, 0);
}

#[test]
fn fr202_lexical_gate_whitelisted_formulas_must_pass() {
    // §13 Row 8: Math-heavy formulas preserved via lexical whitelist MUST pass
    let source = vec![
        "The balanced chemical reaction 6CO2 + 6H2O -> C6H12O6 + 6O2 drives carbohydrate synthesis in chloroplasts."
            .to_string(),
    ];
    let candidate = "You can read the formula 6CO2 + 6H2O -> C6H12O6 + 6O2 like a plant recipe that turns air and water into sweet fuel.";
    let whitelist = vec!["6CO2 + 6H2O -> C6H12O6 + 6O2".to_string()];
    let res = verify_lexical_gate(candidate, &source, &whitelist);
    assert_eq!(
        res.verdict,
        GateVerdict::Pass,
        "Whitelisted multi-token formula must collapse to atomic token and pass"
    );
    assert_eq!(res.shared_8grams, 0);
}

#[test]
fn fr202_lexical_gate_7_word_run_fails_6_word_run_passes() {
    let source = vec!["alpha beta gamma delta epsilon zeta eta theta iota kappa".to_string()];
    let six = "you see alpha beta gamma delta epsilon zeta here today";
    let seven = "you see alpha beta gamma delta epsilon zeta eta here";

    let r6 = verify_lexical_gate(six, &source, &[]);
    assert_eq!(r6.verdict, GateVerdict::Pass);
    assert_eq!(r6.longest_common_run, 6);

    let r7 = verify_lexical_gate(seven, &source, &[]);
    assert_eq!(r7.verdict, GateVerdict::Fail);
    assert_eq!(r7.longest_common_run, 7);
}

#[test]
fn fr202_meaning_gate_cosine_below_072_fails_above_passes() {
    let embedder = DeterministicEmbeddingProvider;
    let src = embedder.embed(
        "Thylakoid membranes absorb sunlight to split water and release oxygen while charging ATP and NADPH for the Calvin cycle.",
    );
    let good = embedder.embed(
        "Inside every leaf, tiny panels called thylakoids catch sunlight, split water to release oxygen, and charge ATP and NADPH batteries for the Calvin cycle.",
    );
    let unrelated = embedder.embed(
        "Medieval castle architects dug wide defensive moats around granite ramparts and iron drawbridges.",
    );

    let sim_good = cosine_similarity(&src, &good);
    let sim_bad = cosine_similarity(&src, &unrelated);
    assert!(
        sim_good >= MIN_MEANING_SIMILARITY,
        "Paraphrase cosine {sim_good:.3} must be >= 0.72"
    );
    assert!(
        sim_bad < MIN_MEANING_SIMILARITY,
        "Unrelated topic cosine {sim_bad:.3} must fail (< 0.72)"
    );
}

#[tokio::test]
async fn fr203_faithfulness_gate_unsupported_claim_fails() {
    let llm = MockLlm::new();
    let meter = CostMeter::default();
    let verdict = llm
        .judge_faithfulness(
            "[TRIGGER_HALLUCINATION] Chloroplasts absorb light.",
            "Chloroplasts produce liquid mercury on Mars.",
            "Think of it like a factory.",
            &[VerifiedClaim {
                text: "Chloroplasts produce liquid mercury on Mars".to_string(),
                page_span: [1, 1],
            }],
            &meter,
        )
        .await
        .expect("judge returns verdict");
    assert!(!verdict.entailed, "Unsupported claim MUST fail entailment");
    assert!(!verdict.unsupported_claims.is_empty());
}

#[test]
fn fr204_style_gate_over_120_words_fails() {
    let too_long = std::iter::repeat_n("you learn simple plant words fast", 25)
        .collect::<Vec<_>>()
        .join(" ");
    let res = verify_style_gate(&too_long, ReadingLevel::Grade8, DEFAULT_GRADE_TOLERANCE);
    assert!(res.word_count > 120);
    assert_eq!(res.verdict, GateVerdict::Fail);
}

#[test]
fn fr204_style_gate_grade_over_8_must_fail() {
    // Dense graduate-level sentence (FK grade ~ 19-22) MUST fail the Grade-8 style gate!
    let academic_dense = "Phenomenological conceptualizations of epistemological thermodynamics necessitate hyperdimensional institutionalization of intercontinental electrophotochemical bioenergetics throughout contemporaneous macromolecular photosynthesis characterizations.";
    let res = verify_style_gate(academic_dense, ReadingLevel::Grade8, 0.4);
    assert!(
        res.reading_grade > 8.4,
        "FK grade for graduate prose must be > 8.4, got {}",
        res.reading_grade
    );
    assert_eq!(
        res.verdict,
        GateVerdict::Fail,
        "PRD §7.4 / FR-204: prose above Grade 8 MUST fail Style Gate"
    );
}

#[test]
fn fr205_style_gate_simpler_grade_over_5_must_fail() {
    // Grade ~9 text must FAIL ReadingLevel::Grade5!
    let grade_9_text = "Photosynthetic organisms convert electromagnetic radiation into biochemical energy through specialized membrane-bound protein complexes that regulate proton translocation across intracellular compartments.";
    let res = verify_style_gate(grade_9_text, ReadingLevel::Grade5, 0.4);
    assert!(
        res.reading_grade > 5.4,
        "FK grade for technical paragraph must exceed 5.4, got {}",
        res.reading_grade
    );
    assert_eq!(
        res.verdict,
        GateVerdict::Fail,
        "PRD FR-205 / §7.4: Simpler variant above Grade 5 MUST fail Style Gate"
    );
}

#[test]
fn fr204_style_gate_missing_second_person_fails() {
    // PRD §7.4: Style gate requires friendly second-person tone for Grade 8
    let third_person = "Plants absorb light. Leaves make food. Water splits inside cells. Oxygen leaves into the air.";
    let res = verify_style_gate(third_person, ReadingLevel::Grade8, 0.4);
    assert!(!res.has_second_person);
    assert_eq!(
        res.verdict,
        GateVerdict::Fail,
        "PRD §7.4: Grade-8 teaching text lacking second-person tone must fail Style Gate"
    );
}

#[tokio::test]
async fn fr202_regenerate_2x_then_template_fallback_sets_qa_flag_and_persists_audits() {
    let llm = MockLlm::new();
    let embedder = DeterministicEmbeddingProvider;
    let meter = CostMeter::default();
    let node = ConceptNodeDraft {
        id: "cn_regen_1".to_string(),
        label: "Chloroplast Light Capture".to_string(),
        node_type: "process".to_string(),
        page_span: [12, 14],
        confidence: 0.90,
    };
    let bad_source = "[TRIGGER_VERBATIM_BAD] The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy.";
    let (ku, audits) = verify_and_build_ku(
        "ku_regen_1",
        "doc_regen",
        "r1",
        false,
        &node,
        bad_source,
        &[],
        vec!["qz_1".to_string()],
        false,
        &llm,
        &embedder,
        &meter,
    )
    .await
    .expect("fallback must publish verified claims template");

    // 1 initial attempt + 2 regenerations (all fail) + 1 fallback audit record = 4 persisted records
    assert_eq!(audits.len(), 4);
    assert_eq!(audits[0].lexical_verdict, GateVerdict::Fail);
    assert_eq!(audits[1].lexical_verdict, GateVerdict::Fail);
    assert_eq!(audits[2].lexical_verdict, GateVerdict::Fail);
    assert!(audits[3].used_template_fallback);
    assert!(audits[3].qa_flagged);
    assert!(ku.gate_results.used_template_fallback);
    assert!(ku.gate_results.qa_flagged);
}

#[test]
fn fr202_template_fallback_must_not_leak_verbatim_source_sentence() {
    // Negative test for fallback template: if a claim contains >6 verbatim words from source,
    // verify_lexical_gate on the template MUST detect it rather than blindly hardcoding PASS!
    let source = vec![
        "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy."
            .to_string(),
    ];
    let verbatim_claim = vec![VerifiedClaim {
        text: "The light-dependent reactions occur in the thylakoid membranes of the chloroplast"
            .to_string(),
        page_span: [12, 12],
    }];
    let tpl = build_verified_claims_template("Light Reactions", &verbatim_claim);
    let lex = verify_lexical_gate(&tpl.grade_8, &source, &[]);
    assert_eq!(
        lex.verdict,
        GateVerdict::Pass,
        "PRD §7.4: Deterministic template fallback must NEVER emit >6 verbatim words from source (got run={}, 8grams={})",
        lex.longest_common_run,
        lex.shared_8grams
    );
}

#[tokio::test]
async fn fr105_coverage_gate_100pct_on_50p_42sec_and_96p_42sec() {
    let orch = PipelineOrchestrator::default();

    // 50-page / 42-section golden PDF
    let pdf_50p = generate_golden_50p_42sec_pdf();
    let res_50 = orch
        .run_build(
            "w_50p_42sec",
            &pdf_50p,
            &IngestOptions::default(),
            |_, _| {},
        )
        .await
        .expect("50p/42sec build");
    assert_eq!(res_50.manifest.coverage.pages_total, Some(50));
    assert_eq!(res_50.manifest.coverage.sections_total, 42);
    assert_eq!(res_50.manifest.coverage.covered, 42);
    assert_eq!(res_50.kus.len(), 42);
    assert!(
        !res_50.manifest.coverage.exclusions.is_empty(),
        "Exclusions (title, ToC, blank, bibliography) must be listed with reasons"
    );

    // 96-page / 42-section dense textbook PDF (FR-105 AC)
    let pdf_96p = generate_textbook_96p_42sec_pdf();
    let res_96 = orch
        .run_build(
            "w_96p_42sec",
            &pdf_96p,
            &IngestOptions::default(),
            |_, _| {},
        )
        .await
        .expect("96p/42sec build");
    assert_eq!(res_96.manifest.coverage.pages_total, Some(96));
    assert_eq!(res_96.manifest.coverage.sections_total, 42);
    assert_eq!(res_96.manifest.coverage.covered, 42);
    assert_eq!(res_96.kus.len(), 42);
}

#[test]
fn fr105_coverage_gate_rejects_missing_substantive_section() {
    let substantive = vec!["s1".to_string(), "s2".to_string(), "s3".to_string()];
    let partial = vec!["s1".to_string(), "s2".to_string()];
    assert!(!verify_coverage_gate(&substantive, &partial));
    assert!(!verify_coverage_gate(&[], &[]));
    assert!(verify_coverage_gate(&substantive, &substantive));
}

#[tokio::test]
async fn fr601_fr602_mindmap_rich_science_vs_pure_narrative_skip() {
    let orch = PipelineOrchestrator::new(
        Arc::new(MockLlm::new()),
        Arc::new(DeterministicEmbeddingProvider),
        StageArtifactCache::new(),
    );

    // Rich science PDF -> Mind Maps generated with 5-12 nodes, depth <= 3
    let rich = orch
        .run_build(
            "w_rich_sci",
            &generate_rich_science_pdf(),
            &IngestOptions::default(),
            |_, _| {},
        )
        .await
        .expect("rich science build");
    assert!(!rich.mindmaps.is_empty());
    let mut avail_count = 0usize;
    for mm in rich.mindmaps.values() {
        if let MindMapPayload::Available { nodes, depth, .. } = mm {
            avail_count += 1;
            assert!(
                (5..=12).contains(&nodes.len()),
                "FR-601: Mind map must have 5-12 nodes, got {}",
                nodes.len()
            );
            assert!(*depth <= 3, "FR-601: Mind map depth must be <= 3");
        }
    }
    assert!(avail_count >= 1, "Rich science PDF must generate mind maps");

    // Pure narrative PDF -> Mind Maps explicitly skipped with {available:false, reason}
    let narr = orch
        .run_build(
            "w_narr_skip",
            &generate_narrative_prose_pdf(),
            &IngestOptions::default(),
            |_, _| {},
        )
        .await
        .expect("narrative build");
    assert!(!narr.mindmaps.is_empty());
    for mm in narr.mindmaps.values() {
        assert!(
            !mm.is_available(),
            "FR-602 AC: Pure narrative must skip map"
        );
        let v = serde_json::to_value(mm).unwrap();
        assert_eq!(v["available"], serde_json::Value::Bool(false));
        assert!(v["reason"].is_string());
    }

    // Math/table/figure PDF builds cleanly with formula whitelist
    let math_res = orch
        .run_build(
            "w_math_tbl",
            &generate_math_table_figure_pdf(),
            &IngestOptions::default(),
            |_, _| {},
        )
        .await
        .expect("math/table/figure build");
    assert!(!math_res.kus.is_empty());
}
