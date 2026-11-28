use crate::schemas::KuState;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

pub const MIN_MASTERY_SPACING_SECS: i64 = 86_400; // 24 hours per FR-803 & ADR-006

/// Injectable time provider (`ADR-006`, `INC-05`) so tests and dev headers can advance time by ≥1 day.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
}

/// Lets the same scheduling API accept either an injectable clock or a plain
/// timestamp (the HTTP server already has `now` when it calls these methods).
pub trait Now {
    fn now_utc(&self) -> DateTime<Utc>;
}

impl<T: Clock + ?Sized> Now for &T {
    fn now_utc(&self) -> DateTime<Utc> {
        Clock::now_utc(*self)
    }
}

impl Now for DateTime<Utc> {
    fn now_utc(&self) -> DateTime<Utc> {
        *self
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FixedClock {
    pub now: DateTime<Utc>,
}

impl FixedClock {
    pub const fn new(now: DateTime<Utc>) -> Self {
        Self { now }
    }

    pub fn advance_secs(&mut self, secs: i64) {
        self.now += Duration::seconds(secs);
    }
}

impl Clock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.now
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OffsetClock {
    pub offset_secs: i64,
}

impl Clock for OffsetClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now() + Duration::seconds(self.offset_secs)
    }
}

/// SM-2-lite spaced repetition schedule stored per `(user_id, world_id, ku_id)` (`FR-803`, `FR-902`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterySchedule {
    pub correct_streak: u32,
    pub easiness_factor: f32,
    pub interval_days: f32,
    pub last_correct_at: Option<DateTime<Utc>>,
    pub next_review_due_at: Option<DateTime<Utc>>,
}

impl Default for MasterySchedule {
    fn default() -> Self {
        Self {
            correct_streak: 0,
            easiness_factor: 2.5,
            interval_days: 0.0,
            last_correct_at: None,
            next_review_due_at: None,
        }
    }
}

impl MasterySchedule {
    /// Applies a quiz attempt outcome and returns the updated `KuState`.
    /// - Transition to `Learned` happens immediately on the first correct answer (or `"Got it!"` click).
    /// - Transition to `Mastered` requires a second correct answer separated by `>= 86,400` seconds (1 day)
    ///   from the previous correct answer (`FR-803`, `ADR-006`).
    pub fn record_quiz_outcome(
        &mut self,
        current_state: KuState,
        all_correct: bool,
        clock: impl Now,
    ) -> KuState {
        let now = clock.now_utc();
        if !all_correct {
            self.correct_streak = 0;
            self.easiness_factor = (self.easiness_factor - 0.2).max(1.3);
            self.interval_days = 1.0;
            self.next_review_due_at = Some(now + Duration::days(1));
            return current_state;
        }

        let spaced_at_least_one_day = self
            .last_correct_at
            .map(|prev| (now - prev).num_seconds() >= MIN_MASTERY_SPACING_SECS)
            .unwrap_or(false);

        self.correct_streak = self.correct_streak.saturating_add(1);
        self.easiness_factor = (self.easiness_factor + 0.1).min(3.0);

        let new_state = if current_state == KuState::Mastered
            || (self.correct_streak >= 2 && spaced_at_least_one_day)
        {
            self.interval_days = if self.interval_days < 1.0 {
                3.0
            } else {
                self.interval_days * self.easiness_factor
            };
            KuState::Mastered
        } else {
            if self.interval_days < 1.0 {
                self.interval_days = 1.0;
            }
            KuState::Learned
        };

        self.last_correct_at = Some(now);
        let next_secs = (f64::from(self.interval_days) * 86_400.0) as i64;
        self.next_review_due_at = Some(now + Duration::seconds(next_secs.max(86_400)));
        new_state
    }

    pub fn is_due(&self, clock: impl Now) -> bool {
        match self.next_review_due_at {
            Some(due) => clock.now_utc() >= due,
            None => false,
        }
    }
}
