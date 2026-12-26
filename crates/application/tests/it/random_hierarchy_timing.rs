//! The 10,000 pages of specs/032-default-theme SC-006. This is no measurement: it is here because it needs a
//! release build, and runs with the profile `timing`.

use std::thread;

use crate::random_hierarchy::compare;

#[test]
fn ten_thousand_random_pages_have_the_templates_of_the_table() {
    let sites: u64 = if cfg!(debug_assertions) { 10 } else { 130 };
    let compared: usize = thread::scope(|scope| {
        let parts: Vec<_> = (1..=4)
            .map(|part| scope.spawn(move || (0..sites).map(|at| compare(part * 1_000 + at)).sum()))
            .collect();
        let parts = parts
            .into_iter()
            .map(|part| -> usize { part.join().unwrap() });
        parts.sum()
    });
    assert!(cfg!(debug_assertions) || compared >= 10_000, "{compared}");
}
