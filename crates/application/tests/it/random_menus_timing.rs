//! The 10,000 menus of specs/034-navigation-menus SC-004. This is no measurement: it is here because it needs a
//! release build, and runs with the profile `timing`.

use std::thread;

use crate::random_menus::compare;

#[test]
fn ten_thousand_random_menus_are_what_the_rules_say() {
    // Each number is five menus.
    let sites: u64 = if cfg!(debug_assertions) { 5 } else { 500 };
    let marks: Vec<usize> = thread::scope(|scope| {
        let parts: Vec<_> = (1..=4)
            .map(|part| {
                let seeds = (0..sites).map(move |at| part * 100_000 + at);
                scope.spawn(move || seeds.map(|seed| compare(seed).0).sum())
            })
            .collect();
        let parts = parts.into_iter();
        parts.map(|part| part.join().unwrap_or_default()).collect()
    });
    // A failure in a thread gives none.
    assert!(marks.iter().all(|marks| *marks > 0), "{marks:?}");
}
