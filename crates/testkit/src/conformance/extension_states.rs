//! The conformance suite of the `ExtensionStates` port.

use std::thread;
use std::time::Duration;

use application::extensions::{ExtensionState, ExtensionStates};
use domain::extension::Voice;
use domain::policy::ExtensionId;

use super::verdict;

/// How many threads change states at once, and how often each does.
const THREADS: usize = 4;
const TIMES: usize = 20;

/// Writes one line at the beginning, and gives whether it was allowed.
fn write(states: &impl ExtensionStates, extension: &ExtensionId) -> bool {
    states.update(extension, |state| {
        let (voice, allowance) = state.voice.allow(Duration::ZERO, 1, false);
        (ExtensionState { voice, ..state }, allowance.lines == 1)
    })
}

/// The state of `extension`, which stays as it is.
fn read(states: &impl ExtensionStates, extension: &ExtensionId) -> ExtensionState {
    states.update(extension, |state| (state.clone(), state))
}

/// Checks `states`, in which nothing was changed yet, through the port only: each of `extensions`
/// has a state of its own, and no change is lost.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(states: &impl ExtensionStates, [one, other]: &[ExtensionId; 2]) -> Result<(), String> {
    let new = read(states, one);
    let first = write(states, one);
    let kept = read(states, one);
    let untouched = read(states, other);
    thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                for _ in 0..TIMES {
                    write(states, one);
                    write(states, other);
                }
            });
        }
    });
    // Of the lines that a minute has, so many must be left as were not used.
    let left = |used: usize, extension| {
        let allowed = (0..Voice::LINES).filter(|_| write(states, extension));
        allowed.count() == Voice::LINES - used
    };
    verdict(
        "ExtensionStates",
        [
            (
                new == ExtensionState::default(),
                "the first state must be the default",
            ),
            (first, "what the change gives must be given back"),
            (kept != new, "the changed state must be kept"),
            (
                untouched == ExtensionState::default(),
                "an extension must not change another's state",
            ),
            (
                left(THREADS * TIMES + 1, one) && left(THREADS * TIMES, other),
                "no change may be lost when several threads make them",
            ),
        ],
    )
}
