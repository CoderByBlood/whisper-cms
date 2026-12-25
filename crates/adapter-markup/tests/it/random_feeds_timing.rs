//! The 10,000 random feeds of specs/031-feeds SC-009. This is no measurement: it is here because it needs a
//! release build, and runs with the profile `timing`.

use std::thread;

use crate::random_feed_answers::{Found, check};

#[test]
fn of_ten_thousand_random_feeds_only_valid_harmless_ones_are_sent() {
    let each: u64 = if cfg!(debug_assertions) { 20 } else { 2_500 };
    let found = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| scope.spawn(move || check(1_000 + part * each, 1_000 + (part + 1) * each)))
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts.fold(Found::default(), Found::and)
    });
    println!("{found:?}");
    let feeds = usize::try_from(4 * each).unwrap();
    assert_eq!(found.good + found.refused, feeds);
    assert!(
        found.good > feeds / 3 && found.applied > feeds / 3,
        "{found:?}"
    );
}
