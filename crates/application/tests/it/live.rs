//! The site that a server answers from, which is exchanged as a whole (specs/039-live-content-updates research R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use application::live::{Live, Present};
use application::serving::Current as _;
use application::shared::Shared;
use testkit::fakes::{FakeAnswers, FakeShared};

type Site = Live<FakeAnswers, FakeShared<Present<FakeAnswers>>>;

#[test]
fn all_that_have_it_see_the_exchange_and_the_former_one_goes_with_its_last_user() {
    let (first, second) = (
        Arc::new(FakeAnswers::default()),
        Arc::new(FakeAnswers::default()),
    );
    let site = Site::new(Arc::clone(&first));
    let other = site.clone();
    let request = other.now();
    assert!(Arc::ptr_eq(&request, &first) && site.is_present(&first));
    let former = site.exchange(Arc::clone(&second));
    assert!(former.is_some_and(|former| Arc::ptr_eq(&former, &first)));
    assert!(Arc::ptr_eq(&other.now(), &second) && !other.is_present(&first));
    // The one of the test, and the one of the request that is not over.
    assert_eq!(Arc::strong_count(&first), 2);
    drop(request);
    assert_eq!(Arc::strong_count(&first), 1);
}

#[test]
fn whoever_waits_is_woken_by_the_exchange_or_when_the_time_is_over() {
    let first = Arc::new(FakeAnswers::default());
    let site = Site::new(Arc::clone(&first));
    let began = Instant::now();
    site.wait(&first, began + Duration::from_millis(20));
    assert!(began.elapsed() >= Duration::from_millis(20));
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| site.wait(&first, began + Duration::from_mins(1)));
        drop(site.exchange(Arc::new(FakeAnswers::default())));
        assert!(waiting.join().is_ok());
    });
    assert!(began.elapsed() < Duration::from_secs(30));
}

/// An instance ended: whoever waits for the next site is woken, and requests that come late still have the last one.
#[test]
fn whoever_waits_is_woken_by_the_end() {
    let last = Arc::new(FakeAnswers::default());
    let site = Site::new(Arc::clone(&last));
    let began = Instant::now();
    assert!(!site.has_ended());
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| site.wait(&last, began + Duration::from_mins(1)));
        site.clone().end();
        assert!(waiting.join().is_ok());
    });
    assert!(began.elapsed() < Duration::from_secs(30));
    assert!(site.has_ended() && !site.is_present(&last));
    assert!(site.exchange(Arc::new(FakeAnswers::default())).is_none());
    assert!(Arc::ptr_eq(&site.now(), &last));
}

/// What is served is nothing for a log.
#[test]
fn it_is_printed_without_the_site() {
    let site = Site::new(Arc::new(FakeAnswers::default()));
    assert_eq!(format!("{site:?}"), "Live { .. }");
    let printed = Live::<FakeAnswers, Printed>::new(Arc::new(FakeAnswers::default()));
    printed.is_present(&site.now());
    assert_eq!(TOLD.lock().unwrap().as_str(), "Present { .. }");
}

/// What the last [`Printed`] had to print.
static TOLD: Mutex<String> = Mutex::new(String::new());

/// Prints what it is to keep.
#[derive(Debug)]
struct Printed(FakeShared<Present<FakeAnswers>>);

impl From<Present<FakeAnswers>> for Printed {
    fn from(present: Present<FakeAnswers>) -> Self {
        *TOLD.lock().unwrap() = format!("{present:?}");
        Self(FakeShared::from(present))
    }
}

impl Shared<Present<FakeAnswers>> for Printed {
    fn change<R>(&self, change: impl FnOnce(&mut Present<FakeAnswers>) -> R) -> R {
        self.0.change(change)
    }

    fn tell<R>(&self, change: impl FnOnce(&mut Present<FakeAnswers>) -> R) -> R {
        self.0.tell(change)
    }

    fn wait<R>(
        &self,
        until: Option<Instant>,
        look: impl FnMut(&mut Present<FakeAnswers>) -> Option<R>,
    ) -> Option<R> {
        self.0.wait(until, look)
    }
}
