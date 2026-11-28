use chrono::Utc;
use emc_core::mastery::{FixedClock, MasterySchedule};
use emc_core::schemas::KuState;

#[test]
fn test_mastery_requires_1_day_spacing_via_clock() {
    let mut clock = FixedClock::new(Utc::now());
    let mut sched = MasterySchedule::default();

    // First correct quiz answer transitions Discovered -> Learned
    let state1 = sched.record_quiz_outcome(KuState::Discovered, true, &clock);
    assert_eq!(state1, KuState::Learned);

    // Second correct quiz answer 10 minutes later stays Learned (requires >= 1 day spacing)
    clock.advance_secs(600);
    let state2 = sched.record_quiz_outcome(state1, true, &clock);
    assert_eq!(state2, KuState::Learned);

    // Advancing clock by >= 86,400 seconds (1 day) + correct answer transitions to Mastered
    clock.advance_secs(86_401);
    assert!(sched.is_due(&clock));
    let state3 = sched.record_quiz_outcome(state2, true, &clock);
    assert_eq!(state3, KuState::Mastered);
}
