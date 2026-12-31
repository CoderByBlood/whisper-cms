//! The 1,000 histories of specs/039-live-content-updates SC-010. So many need a release build.

use std::thread;

#[test]
fn a_thousand_histories_are_told_as_a_visitor_finds_them() {
    let histories = if cfg!(debug_assertions) { 50 } else { 250 };
    // The seeds of each part are its own; a failure in one fails the test when the scope ends.
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(move || crate::random_told::check(histories));
        }
    });
}
