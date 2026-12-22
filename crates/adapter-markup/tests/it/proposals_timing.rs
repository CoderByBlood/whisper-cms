//! The million proposals of specs/026-plugin-response-proposals SC-003. This is no measurement: it is
//! here because it needs a release build, and runs with the profile `timing`.

use crate::random_proposals::check;

#[test]
fn of_a_million_proposals_none_adds_more_than_the_rules_permit() {
    let threads = 4;
    let each = 1_000_000 / threads;
    let applied = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|part| scope.spawn(move || check(part * each, (part + 1) * each)))
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts
            .flat_map(std::collections::BTreeMap::into_values)
            .sum::<usize>()
    });
    assert!(applied > 100_000, "{applied}");
}
