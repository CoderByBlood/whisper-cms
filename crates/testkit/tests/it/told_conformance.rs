//! The suite of `ToldStore` accepts its fake, and refuses stores that break the contract.

use application::live::{Told, ToldStore};
use application::note::NoteError;
use testkit::conformance::told_store::{check, first, second};
use testkit::fakes::FakeTold;

#[test]
fn the_fake_keeps_the_contract() {
    let store = FakeTold::default();
    assert_eq!(check(|| store.clone()), Ok(()));
}

#[test]
fn the_fake_fails_when_it_is_told_to() {
    let store = FakeTold::default();
    let failure = NoteError::Unusable {
        reason: "full".to_owned(),
    };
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
    Rounds,
    KeepsTheFirst,
    KeepsTheLatest,
}

struct Flawed(FakeTold, Flaw);

impl ToldStore for Flawed {
    fn read(&self) -> Result<Option<Told>, NoteError> {
        let read = self.0.read();
        match self.1 {
            Flaw::HasOneAtFirst => read.map(|told| told.or_else(|| Some(first()))),
            _ => read,
        }
    }

    fn write(&self, told: &Told) -> Result<(), NoteError> {
        let mut told = told.clone();
        let there = self.0.read()?;
        let stays = match self.1 {
            Flaw::KeepsTheFirst => there.is_some(),
            Flaw::KeepsTheLatest => there.is_some_and(|there| there.moment > told.moment),
            Flaw::Rounds => {
                let second = jiff::Timestamp::from_second(told.moment.as_second());
                told.moment = second.unwrap_or(told.moment);
                false
            }
            Flaw::HasOneAtFirst => false,
        };
        if stays { Ok(()) } else { self.0.write(&told) }
    }
}

#[test]
fn a_store_that_breaks_the_contract_is_refused() {
    for (flaw, said) in [
        (Flaw::HasOneAtFirst, "there must be nothing"),
        (Flaw::Rounds, "to the nanosecond"),
        (Flaw::KeepsTheFirst, "written last"),
        (Flaw::KeepsTheLatest, "also if it is older"),
    ] {
        let store = FakeTold::default();
        let checked = check(|| Flawed(store.clone(), flaw));
        assert!(
            checked.is_err_and(|problems| problems.contains(said)),
            "{flaw:?}"
        );
    }
    // One that forgets when it is closed.
    let checked = check(FakeTold::default);
    assert!(checked.is_err_and(|problems| problems.contains("opened again")));
}
