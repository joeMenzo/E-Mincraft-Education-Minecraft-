use emc_core::GateVerdict;
use emc_pdf::{
    build_pdf_from_pages, generate_mini_150w_pdf, generate_narrative_prose_pdf,
    generate_photosynthesis_50p_pdf, generate_textbook_96p_42sec_pdf, IngestOptions,
};
use emc_pipeline::PipelineOrchestrator;

#[tokio::test]
async fn test_10_diverse_pdfs_pass_all_4_gates_100pct() {
    let orchestrator = PipelineOrchestrator::default();

    let mut corpus: Vec<(&str, Vec<u8>)> = vec![
        ("photosynthesis_50p", generate_photosynthesis_50p_pdf()),
        ("textbook_96p_42sec", generate_textbook_96p_42sec_pdf()),
        ("mini_150w", generate_mini_150w_pdf()),
        ("narrative_prose", generate_narrative_prose_pdf()),
    ];

    let topics = [
        ("quantum_optics", "Photons and wave-particle duality govern laser interference inside optical resonators and cavities."),
        ("roman_republic", "The Roman Senate balanced consular authority and tribune assemblies across Mediterranean provinces."),
        ("calculus_limits", "Continuous functions approach well-defined limits and derivatives along smooth tangent curves."),
        ("organic_chemistry", "Covalent carbon rings form aromatic benzene structures and catalyze polymer synthesis reactions."),
        ("ecology_biomes", "Trophic webs cycle nitrogen and carbon between canopy producers, herbivores, and soil decomposers."),
        ("computer_networks", "Packet-switched routers forward TCP segments across autonomous systems using congestion windows."),
    ];

    for (slug, body) in topics {
        let pages = vec![format!(
            "# Chapter 1: {slug}\n## 1.1 Core Principles\n{body} This section explains the foundational relationships clearly so learners can apply them in practice."
        )];
        corpus.push((slug, build_pdf_from_pages(&pages, None)));
    }

    assert_eq!(corpus.len(), 10);

    for (name, bytes) in &corpus {
        let res = orchestrator
            .run_build(
                &format!("w_{name}"),
                bytes,
                &IngestOptions::default(),
                |_, _| {},
            )
            .await
            .unwrap_or_else(|e| panic!("corpus item {name} failed: {e:?}"));

        assert!(!res.kus.is_empty(), "{name} produced 0 KUs");
        for ku in res.kus.values() {
            assert_eq!(ku.gate_results.lexical, GateVerdict::Pass);
            assert_eq!(ku.gate_results.faithfulness, GateVerdict::Pass);
            assert!(ku.gate_results.meaning_sim >= 0.72);
            assert!(
                ku.gate_results.reading_grade <= 8.4,
                "corpus={name} ku={} fallback={} grade={} text={}",
                ku.id,
                ku.gate_results.used_template_fallback,
                ku.gate_results.reading_grade,
                ku.levels.grade_8
            );
        }
    }
}
