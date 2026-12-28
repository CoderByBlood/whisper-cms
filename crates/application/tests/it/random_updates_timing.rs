//! The 10,000 histories of specs/039-live-content-updates SC-001. These are no measurements: they are here because they
//! need a release build, and run with the profile `timing`.

use std::thread;

#[test]
fn ten_thousand_updated_histories_are_as_rebuilt() {
    let histories = if cfg!(debug_assertions) { 25 } else { 2_500 };
    // The seeds of each part are its own; a failure in one fails the test when the scope ends.
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(move || crate::random_updates::check(histories));
        }
    });
}
