//! The fakes of what threads share pass their conformance suites, and implementations that break a rule do not.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use application::places::{Alone, CostlyPlaces, Places};
use application::shared::Shared;
use testkit::conformance::{places, shared};
use testkit::fakes::{FakePlaces, FakeShared};

#[test]
fn the_fake_shared_value_conforms() {
    assert_eq!(shared::check::<FakeShared<u64>>(), Ok(()));
}

/// Forgets every change, and never waits.
#[derive(Debug)]
struct Forgetful(Mutex<u64>);

impl From<u64> for Forgetful {
    fn from(value: u64) -> Self {
        Self(Mutex::new(value))
    }
}

impl Shared<u64> for Forgetful {
    fn change<R>(&self, change: impl FnOnce(&mut u64) -> R) -> R {
        change(
            &mut self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        )
    }

    fn tell<R>(&self, change: impl FnOnce(&mut u64) -> R) -> R {
        self.change(change)
    }

    fn wait<R>(&self, _: Option<Instant>, look: impl FnMut(&mut u64) -> Option<R>) -> Option<R> {
        self.change(look)
    }
}

#[test]
fn a_value_that_forgets_does_not_conform() {
    let error = shared::check::<Forgetful>().unwrap_err();
    for rule in ["may be lost", "not before", "must be woken"] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
}

#[test]
fn the_fake_places_conform() {
    let make =
        |allowed: CostlyPlaces| FakePlaces::new(allowed.running, allowed.waiting, allowed.patience);
    assert_eq!(places::check(make, FakePlaces::busy), Ok(()));
}

/// Lets nobody wait, whoever may.
struct Impatient(CostlyPlaces, AtomicUsize);

impl Places for Impatient {
    fn enter(&self, _: Duration) -> bool {
        let more = |running| (running < self.0.running).then_some(running + 1);
        let entered = self.1.try_update(Ordering::SeqCst, Ordering::SeqCst, more);
        entered.is_ok()
    }

    fn leave(&self) {
        self.1.fetch_sub(1, Ordering::SeqCst);
    }
}

#[test]
fn places_for_which_nobody_waits_do_not_conform() {
    let make = |allowed| Impatient(allowed, AtomicUsize::new(0));
    let error = places::check(make, |places| (places.1.load(Ordering::SeqCst), 0)).unwrap_err();
    assert!(error.contains("nor give up before"), "{error}");
}

#[test]
fn a_command_always_has_a_place() {
    let place = Alone.take(Duration::ZERO).unwrap();
    assert!(Alone.enter(Duration::ZERO));
    assert!(matches!(place.turn().take(Duration::ZERO), Some(None)));
}
