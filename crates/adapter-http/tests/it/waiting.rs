//! Handlers of endpoints that wait for a service: they have no place meanwhile, so that nobody else
//! waits for them (specs/028-outbound-network US5; research R8). And pages that wait for a place, which searches
//! and feeds do not take from them (docs/arc42, AD-144).

use std::time::Duration;

use adapter_http::{HandlerPlaces, Limits};
use application::serving::Answer;
use testkit::conformance::handler_place;
use testkit::fakes::{FakeAnswers, FakeRequestPhases, Gate};
use testkit::http::Connection;
use tokio::runtime::Builder;
use tokio::time::timeout;

use crate::endpoints::{phases, start};
use crate::support::{Running, limits, rules};

#[test]
fn the_places_of_handlers_conform() {
    let runtime = Builder::new_current_thread().enable_time().build().unwrap();
    let places = HandlerPlaces::new(1);
    let handle = runtime.handle().clone();
    // A handler runs on a thread that may block.
    let checked = runtime.spawn_blocking(move || {
        let take = || {
            let taking = async { timeout(Duration::from_millis(10), places.take()).await };
            handle.block_on(taking).ok()
        };
        handler_place::check(take)
    });
    assert_eq!(runtime.block_on(checked).unwrap(), Ok(()));
}

/// A site with one place for handlers, which wait for `gate`.
fn site(gate: &Gate, time: Duration) -> Running {
    let one = Limits {
        endpoint_places: 1,
        endpoint_wait: Duration::from_millis(100),
        ..limits()
    };
    let phases: FakeRequestPhases = phases(None);
    phases.hold_waits(gate, time);
    Running::serving(rules(), one, phases)
}

/// `count` callers whose handlers all wait.
fn waiting(site: &Running, gate: &Gate, count: usize) -> Vec<Connection> {
    let callers = (0..count).map(|_| start(site)).collect();
    // With a single place, the second waits only if the first gave it back.
    gate.reached(count);
    callers
}

/// Scenario 4.
#[test]
fn others_are_answered_while_handlers_wait() {
    let gate = Gate::default();
    let site = site(&gate, Duration::from_secs(30));
    let callers = waiting(&site, &gate, 3);
    assert_eq!(site.get("/").status, 404, "pages are as ever");
    gate.open();
    for mut caller in callers {
        assert_eq!(caller.answer().unwrap().status, 200);
    }
}

/// Spec Changes 3.
#[test]
fn a_handler_without_a_place_in_time_is_told_to_come_back() {
    let (waits, runs) = (Gate::default(), Gate::default());
    let site = site(&waits, Duration::from_millis(200));
    let mut first = waiting(&site, &waits, 1).pop().unwrap();
    // The next one takes the place, and keeps it.
    site.phases.hold_handlers(&runs);
    let mut second = start(&site);
    runs.reached(1);
    waits.open();
    let reply = first.answer().unwrap();
    assert_eq!(reply.status, 503);
    assert_eq!(reply.header("retry-after"), Some("1"));
    runs.open();
    assert_eq!(second.answer().unwrap().status, 200);
}

#[test]
fn a_caller_who_leaves_and_a_stop_leave_no_place_taken() {
    let gate = Gate::default();
    let site = site(&gate, Duration::from_secs(30));
    drop(waiting(&site, &gate, 1));
    let mut stays = start(&site);
    gate.reached(2);
    site.stopper.stop();
    gate.open();
    assert_eq!(stays.answer().unwrap().status, 200, "it is finished");
    assert_eq!(site.stopped().closed, 0);
}

/// A site that makes one page at a time, and answers at `/slow/`, `/search/`, and `/feed/` once `gate` is open.
fn one_page(gate: &Gate) -> Running {
    let answers = FakeAnswers::default().searching("/search/", Answer::NotFound);
    let answers = ["/slow/", "/search/", "/feed/"]
        .into_iter()
        .fold(answers, |answers, path| answers.waiting(path, gate));
    let answers = answers.feeding("/feed/");
    let one = Limits {
        pages: 1,
        ..limits()
    };
    Running::within(one, answers)
}

#[test]
fn a_page_waits_until_there_is_a_place_to_make_it() {
    let gate = Gate::default();
    let site = one_page(&gate);
    let mut slow = site.asking("/slow/");
    gate.reached(1);
    let mut next = site.asking("/next/");
    assert_eq!(
        site.get("/_whisper/health").status,
        200,
        "health needs none"
    );
    // Were it made now, it would be asked for while others are answered.
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(site.asked(), 1, "the next page is not begun");
    gate.open();
    assert_eq!(slow.answer().unwrap().status, 200);
    assert_eq!(next.answer().unwrap().status, 404);
    assert_eq!(site.asked(), 2);
}

#[test]
fn searches_and_feeds_that_wait_keep_no_page_from_being_made() {
    let gate = Gate::default();
    let site = one_page(&gate);
    let mut waiting: Vec<Connection> = Vec::new();
    for (count, path) in ["/search/", "/feed/", "/search/"].iter().enumerate() {
        waiting.push(site.asking(path));
        // With a single place, the next one comes this far only if this one gave it back.
        gate.reached(count + 1);
    }
    assert_eq!(site.get("/next/").status, 404, "pages are as ever");
    gate.open();
    for mut visitor in waiting {
        assert_eq!(visitor.answer().unwrap().status, 200);
    }
}

#[test]
fn a_page_that_fails_and_a_visitor_who_leaves_leave_no_place_taken() {
    let gate = Gate::default();
    let one = Limits {
        pages: 1,
        ..limits()
    };
    let answers = FakeAnswers::default().waiting("/slow/", &gate);
    let site = Running::within(one, answers.panicking("/panics/").failing("/fails/"));
    assert_eq!(site.get("/panics/").status, 500);
    assert_eq!(site.get("/fails/").status, 500);
    let slow = site.asking("/slow/");
    gate.reached(1);
    drop(site.asking("/waits/"));
    drop(slow);
    gate.open();
    assert_eq!(site.get("/next/").status, 404);
}
