//! The conformance suite of the `HandlerPlace` port.

use std::time::{Duration, Instant};

use application::extensions::outbound::HandlerPlace;

use super::verdict;

/// Checks the places of which `take` takes one, if one is free. There is exactly one, and nobody has it.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<P: HandlerPlace>(take: impl Fn() -> Option<P>) -> Result<(), String> {
    let soon = || Instant::now() + Duration::from_millis(100);
    let mut place = take();
    let held = take().is_none();
    let mut other_got_it = false;
    let given = place.as_mut().and_then(|place| {
        place.without(soon(), || {
            other_got_it = take().is_some();
            7
        })
    });
    let again = take().is_none();

    // Somebody has it when the wait is over, and keeps it.
    let mut waits = 0;
    let until = soon();
    let mut other = None;
    let lost = place.as_mut().map(|place| {
        place.without(until, || {
            waits += 1;
            other = take();
        })
    });
    let over = Instant::now();
    let late = over < until || over > until + Duration::from_secs(5);
    drop(place);
    let nobody = take().is_none();
    drop(other);
    verdict(
        "HandlerPlace",
        [
            (held, "a handler must have the place that it took"),
            (other_got_it, "its place must be free while it waits"),
            (given == Some(7), "what the wait gave must be given"),
            (again, "it must have a place again after it waited"),
            (
                lost == Some(None) && waits == 1,
                "it must be told that no place is free, after it waited once",
            ),
            (!late, "it must be told so at the moment that it named"),
            (nobody, "it may give back only what it has"),
            (take().is_some(), "every place must be free in the end"),
        ],
    )
}
