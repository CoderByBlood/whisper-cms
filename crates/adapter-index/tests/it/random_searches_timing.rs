//! The 10,000 random sites and searches of specs/030-site-search SC-007. This is no measurement: it is here
//! because it needs a release build, and runs with the profile `timing`.

use std::thread;

use crate::random_searches::{EACH, compare};

#[test]
fn of_ten_thousand_random_searches_none_tells_of_hidden_items() {
    let each: u64 = if cfg!(debug_assertions) { 2 } else { 50 };
    let searches = usize::try_from(each).unwrap() * 4 * EACH;
    assert!(cfg!(debug_assertions) || searches == 10_000);
    let finding: usize = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| scope.spawn(move || compare(part * each..(part + 1) * each)))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!(finding > searches / 6, "{finding}");
}
