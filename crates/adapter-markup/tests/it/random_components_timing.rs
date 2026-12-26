//! The million bodies of specs/036-content-components SC-005. This is no measurement: it is here because it needs a
//! release build, and runs with the profile `timing`.

use crate::random_components::check;

#[test]
fn of_a_million_bodies_with_components_no_value_adds_markup() {
    let threads = 4;
    let each = 1_000_000 / threads;
    let shown = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|part| scope.spawn(move || check(part * each, (part + 1) * each)))
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts.map(|(shown, _)| shown).sum::<usize>()
    });
    assert!(shown > 200_000, "{shown}");
}
