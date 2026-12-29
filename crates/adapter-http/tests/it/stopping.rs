//! Contract tests of stopping (specs/018-server-runtime FR-023, research R11).

use std::sync::Arc;
use std::time::{Duration, Instant};

use adapter_http::Limits;
use domain::media::MediaType;
use testkit::fakes::{Driven, FakeAnswers, Gate, page};
use testkit::http::Connection;

use crate::support::{Running, limits};

/// Stops `site` and waits until it no longer accepts connections.
fn stop(site: &Running) {
    site.stopper.stop();
    while Connection::open(site.address).is_ok() {}
}

#[test]
fn requests_in_progress_finish_and_new_connections_are_refused() {
    let gate = Gate::default();
    let large = vec![7; 16 * 1024 * 1024];
    let site = Running::new(FakeAnswers::default().waiting("/slow", &gate).with_file(
        "/large",
        &large,
        MediaType::UNKNOWN,
    ));
    let mut slow = site.asking("/slow");
    gate.reached(1);
    let mut download = site.asking("/large");
    assert_eq!(download.head().unwrap().status, 200);
    stop(&site);
    gate.open();
    let reply = slow.answer().unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("connection"), Some("close"));
    assert_eq!(download.rest().unwrap().len(), large.len());
    let phases = Arc::clone(&site.phases);
    assert_eq!(site.stopped().closed, 0);
    // Told once that the server closes (specs/022-event-bus-phases research R10).
    let closing = phases
        .driven()
        .into_iter()
        .filter(|one| *one == Driven::Closing);
    assert_eq!(closing.count(), 1);
}

#[test]
fn connections_that_wait_for_a_request_do_not_hold_up_a_stop() {
    let site = Running::new(FakeAnswers::default().with("/", page("hello")));
    let mut unused = Connection::open(site.address).unwrap();
    let mut used = site.asking("/");
    assert_eq!(used.answer().unwrap().status, 200);
    let started = Instant::now();
    site.stopper.stop();
    assert_eq!(site.stopped().closed, 0);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(used.rest().unwrap(), b"");
    // It may never have been accepted, and is then reset.
    assert!(unused.rest().map_or(true, |rest| rest.is_empty()));
}

#[test]
fn after_the_time_to_finish_the_rest_is_closed_and_counted() {
    let gate = Gate::default();
    let site = Running::within(
        Limits {
            finishing: Duration::from_millis(300),
            ..limits()
        },
        FakeAnswers::default().waiting("/slow", &gate),
    );
    let mut slow = [site.asking("/slow"), site.asking("/slow")];
    gate.reached(2);
    let started = Instant::now();
    site.stopper.stop();
    let stopped = site.stopped();
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert_eq!(stopped.closed, 2);
    for connection in &mut slow {
        assert!(connection.answer().is_err());
    }
    gate.open();
}

#[test]
fn requests_that_were_answered_are_finalized_before_the_server_ends() {
    let gate = Gate::default();
    let site = Running::new(FakeAnswers::default());
    site.phases.hold(&gate);
    assert_eq!(site.get("/").status, 404);
    gate.reached(1);
    stop(&site);
    let phases = Arc::clone(&site.phases);
    let opening = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        gate.open();
    });
    assert_eq!(site.stopped().closed, 0);
    let finalized = |one: &Driven| matches!(one, Driven::Finalized(..));
    assert!(phases.driven().iter().any(finalized));
    opening.join().unwrap();
}

#[test]
fn requests_that_are_not_finalized_in_the_time_to_finish_are_not_waited_for() {
    let gate = Gate::default();
    let finishing = Duration::from_millis(300);
    let site = Running::within(
        Limits {
            finishing,
            ..limits()
        },
        FakeAnswers::default(),
    );
    site.phases.hold(&gate);
    assert_eq!(site.get("/").status, 404);
    gate.reached(1);
    let started = Instant::now();
    site.stopper.stop();
    // Their connections had ended.
    assert_eq!(site.stopped().closed, 0);
    assert!(started.elapsed() >= finishing);
    gate.open();
}

#[test]
fn a_second_stop_does_not_wait() {
    let gate = Gate::default();
    let site = Running::new(FakeAnswers::default().waiting("/slow", &gate));
    let _slow = site.asking("/slow");
    gate.reached(1);
    let started = Instant::now();
    // No other connection is opened in between: it could still be closing, and be counted.
    site.stopper.stop();
    site.stopper.stop();
    assert_eq!(site.stopped().closed, 1);
    assert!(started.elapsed() < Duration::from_secs(10));
    gate.open();
}

/// A process of its own is asked to stop, as a service manager does it.
#[cfg(unix)]
#[test]
fn a_signal_stops_the_server() {
    use std::process::Command;

    const SERVING: &str = "WHISPER_TEST_STOPS_AT_A_SIGNAL";
    if std::env::var_os(SERVING).is_some() {
        let site = Running::new(FakeAnswers::default());
        let process = std::process::id().to_string();
        let asked = Command::new("kill").args(["-TERM", &process]).status();
        assert!(asked.unwrap().success());
        assert_eq!(site.stopped().closed, 0);
        return;
    }
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "stopping::a_signal_stops_the_server"])
        .env(SERVING, "1")
        .spawn()
        .unwrap();
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if began.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.unwrap().success());
}
