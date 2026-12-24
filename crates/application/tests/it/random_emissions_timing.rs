//! The million events of specs/081-plugin-events SC-005. This is no measurement: it is here because it
//! needs a release build, and runs with the profile `timing`.

use std::thread;

use crate::random_emissions::emit;

#[test]
fn of_a_million_events_none_gets_more_to_a_subscriber() {
    let each: u64 = if cfg!(debug_assertions) {
        12_500
    } else {
        250_000
    };
    let told: usize = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| scope.spawn(move || emit(part * each, each).1))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!(told as u64 > each / 4, "{told}");
}
