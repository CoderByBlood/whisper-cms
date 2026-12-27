//! What a request to an endpoint of a plugin writes to the log, traces, and counts on the event bus,
//! without anything of the request or the answer (specs/027-plugin-endpoints FR-026,
//! contracts/configuration.md *Telemetry*). In a binary of its own, as it captures the telemetry of its
//! thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::outbound::NoPlace;
use application::extensions::{
    AnswerFacts, EndpointAsked, EndpointOutcome, Invocation, Keys, NoReading, Registered, Reply,
    RequestFacts, RequestPhases, endpoint_table,
};
use domain::endpoint::Lookup;
use domain::extension::Ending;
use domain::proof::Proven;
use jiff::Timestamp;
use testkit::fakes::FakeSandbox;
use testkit::telemetry::{Captured, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::module;
use support::telling::{ALL, Plugin, bus, counter, viewed};

/// What `gave` writes when the shop's endpoint gives it.
fn captured(gave: Invocation) -> Captured {
    let shop = Plugin {
        id: "acme/shop",
        events: &[],
        tables: "[endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{number}\"\n\
                 headers = [\"X-Kind\"]\n[emits.viewed]\n\
                 values = { product = \"text\", price = \"number\", note = \"text?\" }\n",
        granted: &ALL,
    };
    let of_shop = module("acme/shop");
    let endpoints = FakeSandbox::default().running(&of_shop, [gave]);
    let endpoints = endpoints.emitting(&of_shop, &[&viewed(1)]);
    let bus = bus(&[shop, counter("beta/count")], FakeSandbox::default());
    let table = endpoint_table(bus.extensions());
    let bus = bus.with_endpoints(endpoints, Registered::new(table, Keys::default()));
    let request = RequestFacts {
        method: "POST".to_owned(),
        path: "/_whisper/plugins/acme/shop/orders/secret".to_owned(),
        query: Some("secret=secret".to_owned()),
        headers: vec![("x-kind".to_owned(), b"secret".to_vec())],
    };
    let Lookup::Found(found) = bus.endpoints().table().find(&request.path, "POST") else {
        return Captured::default();
    };
    let message = Proven::needless(found.endpoint, b"secret".to_vec()).unwrap();
    let asked = EndpointAsked::new(&found, &request, Timestamp::UNIX_EPOCH, message);
    let ((), mut captured) = capture(|_| {
        let (proposed, _) = bus.propose(bus.observe(None, || (request, None)), &NoReading);
        let facts = |_: &EndpointOutcome| AnswerFacts {
            status: 200,
            headers: vec![],
        };
        let _ = bus.endpoint(
            proposed,
            asked,
            &mut NoPlace,
            (|outcome| outcome, facts),
            &NoReading,
        );
    });
    captured.metrics = bus.metrics().recorded();
    let text = format!("{captured:?}");
    assert!(!text.contains("secret"), "{text}");
    captured
}

/// The labels of every value of the metric `name`.
fn labels(captured: &Captured, name: &str) -> Vec<String> {
    let values = captured.metrics.iter().filter(|one| one.name == name);
    let joined = |labels: &[(&str, &str)]| {
        let values: Vec<_> = labels.iter().map(|(_, value)| *value).collect();
        values.join(" ")
    };
    values.map(|one| joined(&one.labels)).collect()
}

#[test]
fn a_handler_that_answers_is_recorded_as_any_other_with_what_it_emitted() {
    let answer = Invocation {
        reply: Some(Reply {
            head: br#"{"type":"text/plain"}"#.to_vec(),
            content: b"secret".to_vec(),
        }),
        ..Invocation::ended(Ending::Completed)
    };
    let captured = captured(answer);
    let handled = labels(&captured, "whisper.extension.handled");
    // It is no handler of an event: the server counts what became of the request.
    assert_eq!(handled, ["plugin completed"]);
    assert_eq!(labels(&captured, "whisper.events.emitted"), ["sent"]);
    let invoked = labels(&captured, "whisper.extension.invocations");
    assert!(
        invoked.iter().any(|one| one.contains("endpoint")),
        "{invoked:?}"
    );
    let mut spans = captured.spans.iter();
    let invocation = spans.find(|span| span.name == "whisper.extension.invoke");
    assert_eq!(invocation.unwrap().fields["extension"], "acme/shop");
}

#[test]
fn an_answer_that_cannot_be_used_is_told_with_its_reason_alone() {
    let answer = Invocation {
        reply: Some(Reply {
            head: br#"{"type":"secret/type"}"#.to_vec(),
            content: b"secret".to_vec(),
        }),
        ..Invocation::ended(Ending::Completed)
    };
    let captured = captured(answer);
    let invoked = labels(&captured, "whisper.extension.invocations");
    assert_eq!(invoked, ["endpoint bad-answer"]);
    assert_eq!(labels(&captured, "whisper.events.emitted"), ["discarded"]);
}
