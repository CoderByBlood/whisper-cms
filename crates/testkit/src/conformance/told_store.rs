//! The conformance suite of the `ToldStore` port. It says nothing of how the note is kept.

use application::live::{Told, ToldStore};
use domain::configuration::EnvironmentName;
use domain::repository::CommitId;
use jiff::Timestamp;

use super::verdict;

/// A note of `environment` at the commit of forty times `digit`.
#[expect(
    clippy::expect_used,
    reason = "a wrong example fails the tests that use it"
)]
fn note(environment: &str, digit: &str, nanoseconds: i128) -> Told {
    Told {
        environment: EnvironmentName::new(environment).expect("the name is right"),
        commit: CommitId::parse(&digit.repeat(40)).expect("the commit is right"),
        moment: Timestamp::from_nanosecond(nanoseconds).expect("the moment is right"),
    }
}

/// A note.
#[must_use]
pub fn first() -> Told {
    note("production", "a", 1_798_416_000_123_456_789)
}

/// One of another environment, commit, and moment.
#[must_use]
pub fn second() -> Told {
    note("staging", "b", 1_798_416_060_000_000_001)
}

/// Checks the store that `open` opens each time, as another start of a server does. Nothing was written there yet.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: ToldStore>(open: impl Fn() -> S) -> Result<(), String> {
    let nothing = open().read() == Ok(None);
    let store = open();
    let written = store.write(&first()) == Ok(()) && store.read() == Ok(Some(first()));
    let kept = open().read() == Ok(Some(first()));
    let replaced = open().write(&second()) == Ok(()) && open().read() == Ok(Some(second()));
    let again = open().write(&first()) == Ok(()) && open().read() == Ok(Some(first()));
    verdict(
        "ToldStore",
        [
            (nothing, "before anything is written there must be nothing"),
            (written, "what was written must be read, to the nanosecond"),
            (kept, "it must be there when the store is opened again"),
            (
                replaced && again,
                "only what was written last must be there, also if it is older",
            ),
        ],
    )
}
