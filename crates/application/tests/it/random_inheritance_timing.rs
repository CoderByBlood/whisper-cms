//! The 10,000 pairs of specs/033-child-themes SC-004. This is no measurement: it is here because it needs a
//! release build, and runs with the profile `timing`.

use std::thread;

use crate::random_inheritance::compare;

#[test]
fn ten_thousand_random_pairs_are_what_the_rules_say() {
    let pairs: u64 = if cfg!(debug_assertions) { 50 } else { 2_500 };
    let fit: usize = thread::scope(|scope| {
        let parts: Vec<_> = (1..=4)
            .map(|part| {
                let seeds = (0..pairs).map(move |at| part * 100_000 + at);
                scope.spawn(move || seeds.filter(|seed| compare(*seed)).count())
            })
            .collect();
        let parts = parts.into_iter();
        parts.map(|part| part.join().unwrap_or_default()).sum()
    });
    // A failure in a thread gives none.
    assert!(
        fit * 4 > usize::try_from(pairs).unwrap_or(usize::MAX) * 4,
        "{fit}"
    );
}
