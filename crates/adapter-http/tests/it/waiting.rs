//! Handlers of endpoints that wait for a service: they have no place meanwhile, so that nobody else
//! waits for them (specs/028-outbound-network US5; research R8).

use std::time::Duration;

use adapter_http::{HandlerPlaces, Limits};
use testkit::conformance::handler_place;
use testkit::fakes::{FakeRequestPhases, Gate};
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
