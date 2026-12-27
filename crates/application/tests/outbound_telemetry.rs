//! What calls to services write to the log and trace, without any of their data
//! (specs/028-outbound-network FR-031; contracts/configuration.md, *Telemetry*). In a binary of its own,
//! as it captures the telemetry of its thread.

use std::time::{Duration, Instant};

use application::extensions::outbound::{ServiceKeys, service_table};
use domain::service::{CallFailure, ServiceAnswer};
use testkit::fakes::{FakeOutbound, FakeSandbox, FakeServiceCaller};
use testkit::telemetry::{Captured, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::module;
use support::telling::{ALL, Plugin, bus, request};

const SHOP: Plugin<'_> = Plugin {
    id: "acme/shop",
    events: &["response.sent"],
    tables: "[services.\"api.mail.example\"]\n",
    granted: &ALL,
};

/// Something of a call that is in no telemetry is `private` in each part.
const HEAD: &[u8] = br#"{"service":"api.mail.example","method":"PUT","path":"/private?private",
    "headers":[["x-private","private"]],"note":"private"}"#;

/// The telemetry of `requests` requests, in each of which the shop hands over `calls`, and of what
/// `services` say, each request a second after the one before.
fn telemetry(calls: &[&[u8]], services: FakeServiceCaller, requests: u64) -> Captured {
    let calls: Vec<_> = calls.iter().map(|head| (*head, &b"private"[..])).collect();
    let sandbox = FakeSandbox::default().calling(&module("acme/shop"), &calls);
    let bus = bus(&[SHOP], sandbox);
    let table = service_table(bus.extensions());
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let bus = bus.with_services(Some((FakeSandbox::default(), services, outbound)));
    let ((), mut captured) = capture(|_| {
        for second in 0..requests {
            let cause = tracing::info_span!("cause");
            cause.in_scope(|| request(&bus));
            let _ = bus.work(Instant::now() + Duration::from_secs(second));
        }
        bus.stop_services();
    });
    captured.metrics = bus.metrics().recorded();
    captured
}

fn without_data(captured: &Captured) {
    let text = format!("{captured:?}");
    assert!(
        !text.contains("private"),
        "data of a call is in the telemetry"
    );
}

/// The fields of the events with `message`.
fn events<'a>(captured: &'a Captured, message: &str) -> Vec<Vec<(&'a str, &'a str)>> {
    let events = captured.events.iter().filter(|one| one.message == message);
    events
        .map(|one| {
            one.fields
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect()
        })
        .collect()
}

#[test]
fn a_call_is_a_span_of_its_own() {
    let headers = vec![("x-other".to_owned(), b"private".to_vec())];
    let answer = ServiceAnswer::new(202, headers, b"private".to_vec());
    let services = FakeServiceCaller::default().giving("api.mail.example", [answer]);
    let captured = telemetry(&[HEAD], services, 1);
    let spans = captured.spans.iter();
    let calls: Vec<_> = spans
        .filter(|span| span.name == "whisper.service.call")
        .collect();
    assert_eq!(calls.len(), 1);
    let field = |name: &str| calls[0].fields.get(name).map(String::as_str);
    assert_eq!(field("extension"), Some("acme/shop"));
    assert_eq!(field("host"), Some("api.mail.example"));
    assert_eq!(field("method"), Some("PUT"));
    assert_eq!(field("outcome"), Some("answered"));
    assert_eq!(field("status"), Some("202"));
    assert_eq!(field("attempts"), Some("1"));
    assert_eq!(calls[0].parent, None);
    // What its handler does is in it.
    let invoked = captured.spans.iter().filter(|span| {
        span.parent.as_deref() == Some("whisper.service.call")
            && span.name == "whisper.extension.invoke"
    });
    assert_eq!(invoked.count(), 1);
    without_data(&captured);
}

#[test]
fn a_pause_and_its_end_are_in_the_log_once() {
    let failed = Err(CallFailure::BadAnswer);
    let results = std::iter::repeat_n(failed, 5).chain([ServiceAnswer::new(200, vec![], vec![])]);
    let services = FakeServiceCaller::default().giving("api.mail.example", results);
    let captured = telemetry(&[HEAD], services, 40);
    let paused = events(
        &captured,
        "a service of a plugin fails again and again, and is not called for this time",
    );
    assert_eq!(paused.len(), 1, "{paused:?}");
    let expected = [
        ("extension", "acme/shop"),
        ("host", "api.mail.example"),
        ("seconds", "30"),
    ];
    for field in expected {
        assert!(paused[0].contains(&field), "{paused:?}");
    }
    let works = events(&captured, "a service of a plugin works again");
    assert_eq!(works.len(), 1, "{works:?}");
    without_data(&captured);
}

/// Once a minute for each reason, with the service as the plugin wrote it.
#[test]
fn refused_calls_are_in_the_log_once_for_each_reason() {
    let other = br#"{"service":"other.example","method":"POST","path":"/private"}"#;
    let wrong = br#"{"service":"http://api.mail.example","private":1}"#;
    let captured = telemetry(&[other, wrong, other], FakeServiceCaller::default(), 3);
    let message =
        "a call of a plugin to a service was refused; for a minute this is not said again";
    let refused = events(&captured, message);
    let said: Vec<_> = refused
        .iter()
        .map(|fields| {
            let field = |name: &str| fields.iter().find(|(key, _)| *key == name).unwrap().1;
            (field("extension"), field("reason"), field("host"))
        })
        .collect();
    assert_eq!(
        said,
        [
            ("acme/shop", "malformed", "http://api.mail.example"),
            ("acme/shop", "service", "other.example"),
        ]
    );
    without_data(&captured);
}

#[test]
fn a_stop_says_how_many_calls_of_a_plugin_are_lost() {
    let services =
        FakeServiceCaller::default().giving("api.mail.example", [Err(CallFailure::NoConnection)]);
    let captured = telemetry(&[HEAD, HEAD], services, 1);
    let lost = events(
        &captured,
        "calls of a plugin to services are lost, as the server stopped",
    );
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].contains(&("calls", "2")), "{lost:?}");
    without_data(&captured);
}
