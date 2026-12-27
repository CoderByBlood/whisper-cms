//! The conformance suite of the `Places` port.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use application::places::{CostlyPlaces, Places};

use super::verdict;

/// Longer than anything here takes.
const LONG: Duration = Duration::from_mins(5);
const SHORT: Duration = Duration::from_millis(30);

/// Waits until `right`, or until `over` says that it cannot become right any more. Gives whether it is.
fn until(right: impl Fn() -> bool, over: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(30);
    let mut found = right();
    while !found && !over() && Instant::now() < end {
        thread::yield_now();
        found = right();
    }
    found
}

/// Checks the places that `make` makes, of which `busy` tells how many are taken and how many wait.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<Q: Places>(
    make: impl Fn(CostlyPlaces) -> Q,
    busy: impl Fn(&Q) -> (usize, usize) + Copy + Sync,
) -> Result<(), String> {
    let of = |running, waiting, patience| {
        make(CostlyPlaces {
            running,
            waiting,
            patience,
        })
    };
    let two = of(2, 0, LONG);
    let taken = [two.enter(LONG), two.enter(LONG), two.enter(LONG)];
    two.leave();
    let again = two.enter(Duration::ZERO);

    let hurried = of(1, 1, Duration::ZERO);
    let _ = hurried.enter(LONG);
    let hurried = hurried.enter(LONG);
    let patient = of(1, 1, LONG);
    let _ = patient.enter(LONG);
    let began = Instant::now();
    let patient = patient.enter(SHORT);
    let waited = began.elapsed();

    let line = of(1, 3, LONG);
    let _ = line.enter(LONG);
    let (tell, told) = mpsc::channel();
    let (came, order) = thread::scope(|scope| {
        let mut came = Vec::new();
        for number in 0..3_usize {
            let (line, tell) = (&line, tell.clone());
            let waits = scope.spawn(move || {
                let entered = line.enter(LONG);
                let _ = tell.send((number, entered));
            });
            // Who is back already did not wait.
            let right = || busy(line) == (1, number + 1);
            came.push(until(right, || waits.is_finished()));
        }
        // No more may wait.
        came.push(!line.enter(LONG));
        let mut order = Vec::new();
        for left in (0..3).rev() {
            line.leave();
            // The place is never free in between, so nobody who comes now can take it.
            came.push(busy(&line) == (1, left));
            order.extend(told.recv_timeout(LONG));
        }
        line.leave();
        (came, order)
    });
    let empty = busy(&line);
    verdict(
        "Places",
        [
            (
                taken == [true, true, false],
                "there must be as many places as are allowed, and nobody waits if none may",
            ),
            (again, "a place that is given back must be free"),
            (!hurried, "nobody may wait longer than these places allow"),
            (
                !patient && waited >= SHORT,
                "nobody may wait longer than asked, nor give up before",
            ),
            (
                came.iter().all(|as_expected| *as_expected),
                "as many may wait as are allowed, and a freed place must go on to one of them",
            ),
            (
                order == [(0, true), (1, true), (2, true)],
                "who came first must get the first place",
            ),
            (empty == (0, 0), "all places must be free at the end"),
        ],
    )
}
