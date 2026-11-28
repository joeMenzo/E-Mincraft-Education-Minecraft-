use emc_core::xp::{
    claim_ku_xp_pool, compute_level_progress, evaluate_ore_break_xp, XP_FIRST_BREAK_ORE,
    XP_KU_POOL_MAX, XP_REBREAK_ORE, XP_WRONG_ANSWER_PENALTY,
};

#[test]
fn test_xp_awards_and_level_curve() {
    // Level 1 -> 2 costs 100 XP; Level 2 -> 3 costs 200 XP (total 300 XP); Level 3 -> 4 costs 300 XP (total 600 XP)
    assert_eq!(compute_level_progress(0).level, 1);
    assert_eq!(compute_level_progress(99).level, 1);
    let l2 = compute_level_progress(100);
    assert_eq!(l2.level, 2);
    assert_eq!(l2.xp_in_level, 0);
    assert_eq!(l2.xp_for_next_level, 200);

    let l3 = compute_level_progress(350);
    assert_eq!(l3.level, 3);
    assert_eq!(l3.xp_in_level, 50);
    assert_eq!(l3.xp_for_next_level, 300);

    // Wrong answers never deduct XP
    assert_eq!(XP_WRONG_ANSWER_PENALTY, 0);

    // KU 25 XP pool is paid at most once ("Got it! +25 XP")
    let mut awarded = 0u16;
    assert_eq!(claim_ku_xp_pool(&mut awarded), u32::from(XP_KU_POOL_MAX));
    assert_eq!(claim_ku_xp_pool(&mut awarded), 0);

    // Re-breaking ore gives +10 first time (opens popup), then +2 up to 5 times (never opens popup)
    let mut rebreaks = 0u16;
    assert_eq!(
        evaluate_ore_break_xp(false, &mut rebreaks),
        (XP_FIRST_BREAK_ORE, true)
    );
    for _ in 0..5 {
        assert_eq!(
            evaluate_ore_break_xp(true, &mut rebreaks),
            (XP_REBREAK_ORE, false)
        );
    }
    assert_eq!(evaluate_ore_break_xp(true, &mut rebreaks), (0, false));
}
