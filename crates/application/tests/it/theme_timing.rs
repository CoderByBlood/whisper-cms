//! A million hostile answers (specs/025-theme-runtime SC-004).

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use crate::theme_hostile::nothing_gets_past_the_rules;

#[test]
fn of_a_million_random_answers_none_gets_past_the_rules() {
    let cases: u64 = if cfg!(debug_assertions) {
        50_000
    } else {
        1_000_000
    };
    let next = AtomicU64::new(0);
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let first = next.fetch_add(1_000, Ordering::Relaxed);
                    if first >= cases {
                        return;
                    }
                    nothing_gets_past_the_rules(first..first + 1_000);
                }
            });
        }
    });
}
