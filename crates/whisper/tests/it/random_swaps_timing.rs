//! A thousand sequences of random commits, as `random_swaps` has a few (specs/040-blue-green-swaps SC-001).

use std::thread;

use crate::random_swaps::go_along;

/// How many sequences there are, divided among so many sites. They mostly wait for the disk, so many go on at once. Fewer in
/// a build that is not for this.
const SEQUENCES: usize = if cfg!(debug_assertions) { 20 } else { 1_000 };
const SITES: usize = 10;

#[test]
fn a_thousand_sequences_lead_to_the_answers_of_a_start() {
    thread::scope(|scope| {
        for seed in 0..SITES {
            scope.spawn(move || go_along(u64::try_from(seed).unwrap(), SEQUENCES / SITES));
        }
    });
}
