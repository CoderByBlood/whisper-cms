//! When a running server fetches (specs/039-live-content-updates FR-002, FR-007, FR-008; data-model.md, *The fetcher*).

use std::time::{Duration, Instant};

use application::live::{Event, Following};
use proptest::prelude::*;

const MINUTE: Duration = Duration::from_mins(1);
const SECOND: Duration = Duration::from_secs(1);

/// What is due after each of `events`, in seconds since the start, when each happened at its second.
fn due(events: &[(Event, u64)]) -> Vec<Option<u64>> {
    let start = Instant::now();
    let mut following = Following::new(MINUTE);
    let after = events.iter().map(|(event, second)| {
        following = following.after(*event, start + SECOND * u32::try_from(*second).unwrap_or(0));
        let next = following.next();
        next.map(|next| next.duration_since(start).as_secs())
    });
    after.collect()
}

#[test]
fn it_fetches_after_a_notice_only_and_not_more_often_than_every_five_seconds() {
    use Event::{Fetched, Notice};
    assert_eq!(due(&[(Notice, 9)]), [Some(9)]);
    let events = [
        (Notice, 0),
        (Fetched, 1),
        // Two that came while it fetched lead to one more.
        (Notice, 1),
        (Notice, 2),
        (Fetched, 7),
        (Notice, 100),
    ];
    let expected = [Some(0), None, Some(6), Some(6), None, Some(100)];
    assert_eq!(due(&events), expected);
}

#[test]
fn after_a_failure_it_tries_again_six_times_within_about_an_hour() {
    use Event::{Failed, Notice};
    let mut events = vec![(Notice, 0)];
    let mut expected = vec![Some(0)];
    let mut second = 0;
    for pause in [1, 2, 4, 8, 16, 32] {
        events.push((Failed, second));
        second += pause * 60;
        expected.push(Some(second));
    }
    assert_eq!(second, 63 * 60);
    // Then nothing until the next notice, which begins from the start.
    events.extend([(Failed, second), (Notice, second), (Failed, second + 5)]);
    expected.extend([None, Some(second + 5), Some(second + 65)]);
    assert_eq!(due(&events), expected);
}

#[test]
fn a_notice_brings_the_next_try_forward_but_not_to_less_than_a_minute() {
    use Event::{Failed, Fetched, Notice};
    let events = [
        (Notice, 0),
        (Failed, 0),
        (Failed, 60),
        (Failed, 180),
        // It would be at 420.
        (Notice, 200),
        (Notice, 300),
        // The pauses go on where they were.
        (Failed, 240),
        (Notice, 500),
        (Fetched, 500),
        (Notice, 501),
        (Failed, 505),
    ];
    let expected = [
        Some(0),
        Some(60),
        Some(180),
        Some(420),
        Some(240),
        Some(240),
        Some(720),
        Some(500),
        None,
        Some(505),
        Some(565),
    ];
    assert_eq!(due(&events), expected);
}

proptest! {
    /// Whatever the remote does and whenever notices come.
    #[test]
    fn it_is_never_too_soon_and_always_comes_to_an_end(
        steps in prop::collection::vec((0..3_u8, 0..200_u32), 1..200),
        lasts in 0..700_u32,
    ) {
        let mut now = Instant::now();
        let mut following = Following::new(MINUTE);
        let mut ended: Option<(Instant, bool)> = None;
        // The fetches since the last notice.
        let mut fetches = 0;
        for (kind, wait) in steps {
            now += SECOND * wait;
            if kind == 0 {
                following = following.after(Event::Notice, now);
                prop_assert!(following.next().is_some());
                fetches = 0;
                continue;
            }
            let Some(next) = following.next() else {
                continue;
            };
            now = now.max(next);
            if let Some((ended, failed)) = ended {
                let least = if failed { MINUTE } else { 5 * SECOND };
                // After it gave up, a notice counts as the first.
                let least = if fetches == 0 { 5 * SECOND } else { least };
                prop_assert!(next >= ended + least);
            }
            now += SECOND * lasts;
            fetches += 1;
            prop_assert!(fetches <= 7);
            let failed = kind == 1;
            let event = if failed { Event::Failed } else { Event::Fetched };
            following = following.after(event, now);
            ended = Some((now, failed));
            prop_assert!(failed || following.next().is_none());
        }
    }
}
