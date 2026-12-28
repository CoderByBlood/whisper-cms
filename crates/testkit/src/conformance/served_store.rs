//! The conformance suite of the `ServedStore` port. It says nothing of how the note is kept.

use application::serving::{Served, ServedStore};

use super::{told_store, verdict};

/// A note.
#[must_use]
pub fn first() -> Served {
    let told = told_store::first();
    Served {
        environment: told.environment,
        commit: told.commit,
    }
}

/// One of another environment and commit.
#[must_use]
pub fn second() -> Served {
    let told = told_store::second();
    Served {
        environment: told.environment,
        commit: told.commit,
    }
}

/// Checks the store that `open` opens each time, as another start of a server does. Nothing was written there yet.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: ServedStore>(open: impl Fn() -> S) -> Result<(), String> {
    let nothing = open().read() == Ok(None);
    let store = open();
    let written = store.write(&first()) == Ok(()) && store.read() == Ok(Some(first()));
    let kept = open().read() == Ok(Some(first()));
    let replaced = open().write(&second()) == Ok(()) && open().read() == Ok(Some(second()));
    verdict(
        "ServedStore",
        [
            (nothing, "before anything is written there must be nothing"),
            (written, "what was written must be read"),
            (kept, "it must be there when the store is opened again"),
            (replaced, "only what was written last must be there"),
        ],
    )
}
