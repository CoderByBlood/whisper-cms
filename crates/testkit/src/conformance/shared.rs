//! The conformance suite of the `Shared` port.

use std::thread;
use std::time::{Duration, Instant};

use application::shared::Shared;

use super::verdict;

/// How many threads change the value at once, and how often each does.
const THREADS: u64 = 4;
const TIMES: u64 = 200;
/// Longer than anything here takes.
const LONG: Duration = Duration::from_mins(5);
const SHORT: Duration = Duration::from_millis(30);

/// Checks what keeps a number, as `S` makes it, through the port only.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: Shared<u64>>() -> Result<(), String> {
    let shared = S::from(3);
    let first = shared.change(|value| *value);
    let given = shared.tell(|value| {
        *value = 0;
        "given"
    });
    thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                for _ in 0..TIMES {
                    shared.change(|value| *value += 1);
                }
            });
        }
    });
    let counted = shared.change(|value| *value);
    let at_once = shared.wait(Some(Instant::now()), |value| (*value > 0).then_some(*value));
    // The same question for all who wait, for a 7.
    let seven = |value: &mut u64| (*value == 7).then(|| std::mem::take(value));
    let began = Instant::now();
    let never = shared.wait(Some(began + SHORT), seven);
    let waited = began.elapsed();
    // One waits with an end, and one without.
    let woken = [Some(Instant::now() + LONG), None].map(|until| {
        shared.change(|value| *value = 0);
        thread::scope(|scope| {
            let told = scope.spawn(|| shared.wait(until, seven));
            thread::sleep(SHORT);
            shared.tell(|value| *value = 5);
            shared.tell(|value| *value = 7);
            told.join().ok().flatten()
        })
    });
    let after = shared.change(|value| *value);
    verdict(
        "Shared",
        [
            (
                first == 3,
                "it must begin with the value that it is made from",
            ),
            (given == "given", "what a change gives must be given back"),
            (
                counted == THREADS * TIMES,
                "no change may be lost when several threads make them",
            ),
            (
                at_once == Some(counted),
                "who waits must look at once, also when its time is over",
            ),
            (
                never.is_none() && waited >= SHORT,
                "who waits must give up when its time is over, and not before",
            ),
            (
                woken == [Some(7); 2],
                "who waits must be woken by what is told",
            ),
            (after == 0, "what is changed while looking must be kept"),
        ],
    )
}
