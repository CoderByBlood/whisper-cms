//! How often one visitor may ask (specs/019-ingress-controller data-model.md `RateLimit`,
//! research R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use domain::configuration::InvalidValue;
use domain::ingress::RateLimit;
use proptest::prelude::*;

const MINUTE: Duration = Duration::from_secs(60);
const MOMENT: Duration = Duration::from_nanos(1);

fn limit(requests_per_minute: i64, burst: i64) -> RateLimit {
    RateLimit::new(requests_per_minute, Some(burst)).unwrap()
}

/// Whether each request at `times`, in order, is admitted.
fn asked(limit: RateLimit, times: &[Duration]) -> Vec<bool> {
    let mut full_at = Duration::ZERO;
    times
        .iter()
        .map(|now| {
            limit
                .admit(full_at, *now)
                .map(|next| full_at = next)
                .is_ok()
        })
        .collect()
}

#[test]
fn the_default_is_1200_a_minute_and_600_at_once() {
    let limit = RateLimit::default();
    assert_eq!((limit.requests_per_minute(), limit.burst()), (1_200, 600));
    assert_eq!(RateLimit::new(1_200, None), Ok(limit));
}

#[test]
fn the_burst_is_half_the_rate_rounded_up_unless_set() {
    for (rate, burst) in [(1, 1), (2, 1), (3, 2), (60, 30), (1_000_000, 500_000)] {
        assert_eq!(RateLimit::new(rate, None).unwrap().burst(), burst);
    }
    assert_eq!(limit(60, 5).burst(), 5);
}

#[test]
fn both_numbers_are_from_one_to_a_million() {
    let refused = Err(InvalidValue::OutOfRange {
        min: 1,
        max: 1_000_000,
    });
    for wrong in [0, -1, 1_000_001, i64::MAX, i64::MIN] {
        assert_eq!(RateLimit::new(wrong, None), refused);
        assert_eq!(RateLimit::new(60, Some(wrong)), refused);
    }
    for right in [1, 1_000_000] {
        assert!(RateLimit::new(right, Some(right)).is_ok());
    }
}

#[test]
fn the_burst_is_admitted_at_once_and_then_one_for_each_interval() {
    let limit = limit(60, 3);
    let second = Duration::from_secs(1);
    let start = Duration::from_secs(1_000);
    let mut full_at = Duration::ZERO;
    for _ in 0..3 {
        full_at = limit.admit(full_at, start).unwrap();
    }
    assert_eq!(limit.admit(full_at, start), Err(second));
    assert_eq!(
        limit.admit(full_at, start + second.saturating_sub(MOMENT)),
        Err(MOMENT)
    );
    full_at = limit.admit(full_at, start + second).unwrap();
    assert_eq!(limit.admit(full_at, start + second), Err(second));
    // After a minute of rest the burst is back, and no more than it.
    let rested = vec![start + MINUTE; 4];
    assert_eq!(asked(limit, &rested), [true, true, true, false]);
}

proptest! {
    /// In any span, at most the burst and what the rate gives for it.
    #[test]
    fn no_span_admits_more_than_the_burst_and_the_rate(
        rate in 1_i64..5_000,
        burst in 1_i64..50,
        gaps in prop::collection::vec(0_u64..2_000_000_000, 1..120),
    ) {
        let limit = limit(rate, burst);
        let times: Vec<Duration> = gaps
            .iter()
            .scan(0, |now, gap| { *now += gap; Some(Duration::from_nanos(*now)) })
            .collect();
        let admitted: Vec<u128> = times
            .iter()
            .zip(asked(limit, &times))
            .filter_map(|(time, admitted)| admitted.then_some(time.as_nanos()))
            .collect();
        let (rate, burst) = (u128::try_from(rate).unwrap(), u128::try_from(burst).unwrap());
        for (first, from) in admitted.iter().enumerate() {
            for (last, to) in admitted.iter().enumerate().skip(first) {
                let count = u128::try_from(last - first + 1).unwrap();
                prop_assert!((count - burst.min(count)) * MINUTE.as_nanos() <= (to - from) * rate);
            }
        }
    }

    /// Whoever asks no more often than the rate is never refused.
    #[test]
    fn asking_at_the_rate_is_always_admitted(
        rate in 1_i64..1_000_000,
        burst in 1_i64..50,
        more in prop::collection::vec(0_u64..1_000, 1..200),
    ) {
        let interval = MINUTE.as_nanos().div_ceil(u128::try_from(rate).unwrap());
        let interval = u64::try_from(interval).unwrap();
        let times: Vec<Duration> = more
            .iter()
            .scan(0, |now, more| { *now += interval + more; Some(Duration::from_nanos(*now)) })
            .collect();
        prop_assert!(asked(limit(rate, burst), &times).into_iter().all(|admitted| admitted));
    }

    /// The wait told is exactly long enough, and a refusal changes nothing.
    #[test]
    fn after_the_wait_told_and_not_before_the_next_request_is_admitted(
        rate in 1_i64..1_000_000,
        burst in 1_i64..50,
        now in 0_u64..u64::MAX / 4,
    ) {
        let limit = limit(rate, burst);
        let now = Duration::from_nanos(now);
        let mut full_at = Duration::ZERO;
        for _ in 0..burst {
            full_at = limit.admit(full_at, now).unwrap();
        }
        let wait = limit.admit(full_at, now).unwrap_err();
        prop_assert!(limit.admit(full_at, now + wait.saturating_sub(MOMENT)).is_err());
        prop_assert!(limit.admit(full_at, now + wait).is_ok());
    }
}
