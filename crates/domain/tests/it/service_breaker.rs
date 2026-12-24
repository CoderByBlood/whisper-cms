//! Contract tests of pauses (specs/028-outbound-network data-model.md, *States of a service*;
//! FR-022).

use std::time::{Duration, Instant};

use domain::service::{Attempt, Breaker, Turn};

const SECOND: Duration = Duration::from_secs(1);

/// A breaker that failed 5 times in a row at `now`.
#[expect(
    clippy::expect_used,
    reason = "a test helper: a failure fails the test"
)]
fn paused(now: Instant) -> Breaker {
    let mut breaker = Breaker::default();
    let turns = [None, None, None, None, Some(Turn::Paused(30 * SECOND))];
    for turn in turns {
        let attempt = breaker.may_try(now).expect("it is not paused yet");
        assert_eq!(breaker.ended(attempt, false, now), turn);
    }
    breaker
}

#[test]
fn five_failures_in_a_row_pause_a_service() {
    let now = Instant::now();
    let mut breaker = paused(now);
    assert!(breaker.may_try(now).is_none());
    assert!(
        breaker
            .may_try(now + Duration::from_millis(29_999))
            .is_none()
    );
    assert!(breaker.may_try(now + 30 * SECOND).is_some());
}

#[test]
fn a_success_begins_the_count_again() {
    let now = Instant::now();
    let mut breaker = Breaker::default();
    for good in [false, false, false, false, true, false, false, false, false] {
        let attempt = breaker.may_try(now).unwrap();
        assert_eq!(breaker.ended(attempt, good, now), None);
    }
    let attempt = breaker.may_try(now).unwrap();
    let turn = breaker.ended(attempt, false, now);
    assert_eq!(turn, Some(Turn::Paused(30 * SECOND)));
}

#[test]
fn after_a_pause_one_call_tries_and_others_fail_meanwhile() {
    let now = Instant::now();
    let mut breaker = paused(now);
    let later = now + 30 * SECOND;
    let trial = breaker.may_try(later).unwrap();
    assert!(breaker.may_try(later).is_none());
    assert!(breaker.may_try(later + 3_600 * SECOND).is_none());
    assert_eq!(breaker.ended(trial, true, later), Some(Turn::Works));
    // Nothing is left of the failures before.
    for _ in 0..4 {
        let attempt = breaker.may_try(later).unwrap();
        assert_eq!(breaker.ended(attempt, false, later), None);
    }
    assert!(breaker.may_try(later).is_some());
}

#[test]
fn each_failed_trial_doubles_the_pause_up_to_ten_minutes() {
    let mut now = Instant::now();
    let mut breaker = paused(now);
    let mut pause = 30 * SECOND;
    for next in [60, 120, 240, 480, 600, 600] {
        now += pause;
        let trial = breaker.may_try(now).unwrap();
        pause = Duration::from_secs(next);
        let turn = breaker.ended(trial, false, now);
        assert_eq!(turn, Some(Turn::Paused(pause)));
        assert!(
            breaker
                .may_try(now + Duration::from_secs(next - 1))
                .is_none()
        );
    }
    // It works again, and the next pause is short.
    now += pause;
    let trial = breaker.may_try(now).unwrap();
    assert_eq!(breaker.ended(trial, true, now), Some(Turn::Works));
    let failed = (0..5).filter_map(|_| {
        let attempt: Attempt = breaker.may_try(now)?;
        breaker.ended(attempt, false, now)
    });
    assert_eq!(failed.collect::<Vec<_>>(), [Turn::Paused(30 * SECOND)]);
}

#[test]
fn what_was_under_way_before_a_pause_changes_nothing() {
    let now = Instant::now();
    let mut breaker = Breaker::default();
    let old: Vec<_> = (0..3).filter_map(|_| breaker.may_try(now)).collect();
    for _ in 0..5 {
        let attempt = breaker.may_try(now).unwrap();
        breaker.ended(attempt, false, now);
    }
    let later = now + 30 * SECOND;
    let mut old = old.into_iter();
    let ended = breaker.ended(old.next().unwrap(), true, now);
    assert_eq!((ended, breaker.may_try(now).is_none()), (None, true));
    let trial = breaker.may_try(later).unwrap();
    // Neither a success nor a failure of these says how the trial ends.
    assert_eq!(breaker.ended(old.next().unwrap(), true, later), None);
    assert_eq!(breaker.ended(old.next().unwrap(), false, later), None);
    assert!(breaker.may_try(later).is_none());
    assert_eq!(breaker.ended(trial, true, later), Some(Turn::Works));
}
