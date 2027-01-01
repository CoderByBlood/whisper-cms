//! No random template adds markup or runs a value, and one that works too long is stopped: specs/023-template-engine
//! SC-001 and SC-004, and specs/089-page-feed-repairs SC-002. So many need a release build.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use domain::template::{RenderReason, Value};

use crate::escaping::random_templates_add_nothing_and_read_back;
use crate::rough::rough_templates_run_no_value;
use crate::too_long::{TOO_LONG, compiled, render};

/// SC-004.
#[test]
fn a_template_that_works_too_long_is_stopped() {
    let templates = compiled(TOO_LONG);
    for (name, _) in TOO_LONG {
        let ended = render(&templates, name, &Value::fields([]));
        assert_eq!(ended, Err(RenderReason::TooMuchWork), "{name}");
    }
}

/// SC-001: of a million random templates with hostile values, none adds markup, and each value
/// reads back as written.
#[test]
fn of_a_million_random_templates_none_adds_markup() {
    let cases: u64 = if cfg!(debug_assertions) {
        50_000
    } else {
        1_000_000
    };
    let next = AtomicU64::new(0);
    let started = Instant::now();
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let first = next.fetch_add(1_000, Ordering::Relaxed);
                    if first >= cases {
                        return;
                    }
                    random_templates_add_nothing_and_read_back(first..(first + 1_000).min(cases));
                }
            });
        }
    });
    println!("{cases} random templates in {:?}", started.elapsed());
}

/// SC-002 of specs/089-page-feed-repairs: of 100,000 more rough templates that the guard accepts, none runs a
/// value.
#[test]
fn of_a_hundred_thousand_rough_templates_none_runs_a_value() {
    const CASES: u64 = 100_000;
    // Those before are of the ordinary tests.
    const FIRST: u64 = 10_000;
    let (next, accepted) = (AtomicU64::new(0), AtomicUsize::new(0));
    let started = Instant::now();
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let first = next.fetch_add(1_000, Ordering::Relaxed);
                    if first >= CASES {
                        return;
                    }
                    let first = FIRST + first;
                    let found = rough_templates_run_no_value(first..first + 1_000);
                    accepted.fetch_add(found, Ordering::Relaxed);
                }
            });
        }
    });
    let accepted = accepted.into_inner();
    assert!(accepted >= 10_000, "only {accepted} are accepted");
    println!(
        "{accepted} of {CASES} rough templates in {:?}",
        started.elapsed()
    );
}
