//! The suite of `ServedStore` accepts its fake, and refuses stores that break the contract.

use application::note::NoteError;
use application::serving::{Served, ServedStore};
use testkit::conformance::served_store::{check, first, second};
use testkit::fakes::FakeServed;

#[test]
fn the_fake_keeps_the_contract() {
    let store = FakeServed::default();
    assert_eq!(check(|| store.clone()), Ok(()));
}

#[test]
fn the_fake_fails_when_it_is_told_to() {
    let store = FakeServed::default();
    let failure = NoteError::Newer { found: 2, known: 1 };
    assert_eq!(store.write(&first()), Ok(()));
    store.fail(Some(failure.clone()));
    assert_eq!(store.read(), Err(failure.clone()));
    assert_eq!(store.write(&second()), Err(failure));
    store.fail(None);
    assert_eq!(store.read(), Ok(Some(first())));
}

/// How a store breaks the contract.
#[derive(Clone, Copy, Debug)]
enum Flaw {
    HasOneAtFirst,
    MixesNotes,
    KeepsTheFirst,
}

struct Flawed(FakeServed, Flaw);

impl ServedStore for Flawed {
    fn read(&self) -> Result<Option<Served>, NoteError> {
        let read = self.0.read();
        match self.1 {
            Flaw::HasOneAtFirst => read.map(|served| served.or_else(|| Some(first()))),
            Flaw::MixesNotes => read.map(|served| {
                served.map(|served| Served {
                    environment: second().environment,
                    ..served
                })
            }),
            Flaw::KeepsTheFirst => read,
        }
    }

    fn write(&self, served: &Served) -> Result<(), NoteError> {
        let there = self.0.read()?.is_some();
        if there && matches!(self.1, Flaw::KeepsTheFirst) {
            return Ok(());
        }
        self.0.write(served)
    }
}

#[test]
fn a_store_that_breaks_the_contract_is_refused() {
    for (flaw, said) in [
        (Flaw::HasOneAtFirst, "there must be nothing"),
        (Flaw::MixesNotes, "must be read"),
        (Flaw::KeepsTheFirst, "written last"),
    ] {
        let store = FakeServed::default();
        let checked = check(|| Flawed(store.clone(), flaw));
        assert!(
            checked.is_err_and(|problems| problems.contains(said)),
            "{flaw:?}"
        );
    }
    // One that forgets when it is closed.
    let checked = check(FakeServed::default);
    assert!(checked.is_err_and(|problems| problems.contains("opened again")));
}
