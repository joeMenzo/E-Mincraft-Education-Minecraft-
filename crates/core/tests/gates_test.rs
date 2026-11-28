use emc_core::gates::{verify_lexical_gate, verify_style_gate};
use emc_core::schemas::{GateVerdict, ReadingLevel};

#[test]
fn test_lexical_gate_good_vs_bad_20_5() {
    let source = vec![
        "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy."
            .to_string(),
    ];
    let whitelist = vec![
        "thylakoid".to_string(),
        "ATP".to_string(),
        "NADPH".to_string(),
        "Calvin cycle".to_string(),
    ];

    // PRD §20.5 BAD verbatim copy MUST fail
    let bad = "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy.";
    let bad_res = verify_lexical_gate(bad, &source, &whitelist);
    assert_eq!(bad_res.verdict, GateVerdict::Fail);
    assert!(bad_res.longest_common_run > 6);
    assert!(bad_res.shared_8grams > 0);

    // PRD §20.5 GOOD paraphrased copy MUST pass
    let good = "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water apart — releasing the oxygen you're breathing right now — and charges two carrier molecules, ATP and NADPH. Think of it like solar panels charging batteries for a kitchen that cooks later. Those batteries power the next stage, where sugar actually gets built. Follow the batteries: the Calvin Cycle ore is deeper in this forest.";
    let good_res = verify_lexical_gate(good, &source, &whitelist);
    assert_eq!(good_res.verdict, GateVerdict::Pass);
    assert!(good_res.longest_common_run <= 6);
    assert_eq!(good_res.shared_8grams, 0);
}

#[test]
fn test_style_gate_flesch_kincaid_and_length() {
    let grade_8_text = "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water molecules apart, which releases the oxygen you're breathing right now. The captured energy gets packed into two carrier molecules, ATP and NADPH — think of them as charged batteries. Those batteries then power the next stage, the Calvin cycle, where sugar actually gets built. So the light reactions don't make food directly; they make the energy that makes food.";
    let style_8 = verify_style_gate(grade_8_text, ReadingLevel::Grade8, 0.4);
    assert_eq!(style_8.verdict, GateVerdict::Pass);
    assert!(style_8.reading_grade <= 8.4);
    assert!(style_8.word_count <= 120);

    let grade_5_text = "Leaves catch sunlight like tiny solar panels. The sunlight splits water and lets out oxygen. It also charges two little energy batteries called ATP and NADPH. Later, the plant spends those batteries to build sugar.";
    let style_5 = verify_style_gate(grade_5_text, ReadingLevel::Grade5, 0.4);
    assert_eq!(style_5.verdict, GateVerdict::Pass);
    assert!(style_5.reading_grade <= 5.4);
}
