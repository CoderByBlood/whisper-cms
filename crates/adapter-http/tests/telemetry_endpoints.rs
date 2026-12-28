//! Contract test of what a server records of requests to endpoints of plugins
//! (specs/027-plugin-endpoints FR-026 and FR-033, contracts/configuration.md *Telemetry*): in a binary
//! of its own, as it captures the telemetry of every thread.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Instance, Limits, Listening, Server};
use application::extensions::EndpointOutcome;
use domain::configuration::BaseAddress;
use domain::endpoint::{EndpointAnswer, WrittenEndpoint, WrittenProof};
use domain::ingress::CorsRules;
use domain::serving_way::LoopbackAddress;
use jiff::Timestamp;
use testkit::endpoints::registered;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases, Gate, Recorded};
use testkit::http::Connection;
use testkit::telemetry::{Captured, capture_process};
use tracing::Level;

const PLACE: &str = "/_whisper/plugins/acme/shop/";

/// The endpoints, of which those of `signed` need a proof.
fn phases() -> FakeRequestPhases {
    let written = |method, path, form| WrittenEndpoint {
        method: Some(method),
        path: Some(path),
        largest_message: (method == "POST").then_some(1_024),
        proof: (path != "open/{number}").then_some(WrittenProof {
            signature: form,
            token: form.is_none().then_some("X-Token"),
            secret: Some("signing"),
        }),
        ..WrittenEndpoint::default()
    };
    let all = [
        ("open", written("POST", "open/{number}", None)),
        ("read", written("GET", "open/{number}", None)),
        ("token", written("POST", "token/{number}", None)),
        // The secret is none for this form.
        ("unfit", written("POST", "unfit", Some("standard-webhooks"))),
    ];
    FakeRequestPhases::registering(registered("acme/shop", &all, Some("my-secret")).unwrap())
}

fn answered() -> EndpointOutcome {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let answer = EndpointAnswer::parse(br#"{"type":"text/plain"}"#, b"secret".to_vec(), &base);
    EndpointOutcome::Answered(answer.unwrap())
}

/// Sends a request and gives its status, or none if it was `cut` off by the caller.
fn send(address: SocketAddr, line: &str, headers: &str, message: &str) -> u16 {
    let mut connection = Connection::open(address).unwrap();
    let text = format!(
        "{line} HTTP/1.1\r\nHost: example.com\r\nX-Other: secret\r\n{headers}\r\n{message}"
    );
    connection.send(&text).unwrap();
    connection.head().unwrap().status
}

/// The first label of every value of the metric `name`.
fn labels(recorded: &[Recorded], name: &str) -> Vec<&'static str> {
    let values = recorded.iter().filter(|one| one.name == name);
    values.map(|one| one.labels[0].1).collect()
}

/// Waits until the server has recorded `count` requests to endpoints.
fn until(metrics: &FakeMetrics, count: usize) {
    let began = Instant::now();
    while labels(&metrics.recorded(), "whisper.endpoint.requests").len() < count {
        assert!(began.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Every way in which a request ends, one after the other.
fn ask_all(address: SocketAddr, phases: &FakeRequestPhases, metrics: &FakeMetrics) {
    let open = format!("POST {PLACE}open/secret?q=secret");
    let read = format!("GET {PLACE}open/secret?q=secret");
    let token = format!("POST {PLACE}token/secret");
    let long = "Content-Length: 6\r\n";
    phases.serve(answered());
    assert_eq!(send(address, &open, long, "secret"), 200);
    assert_eq!(send(address, &read, "If-None-Match: *\r\n", ""), 304);
    let retry = Duration::from_secs(9);
    for (outcome, status) in [
        (
            EndpointOutcome::Failed {
                reason: "a trap".to_owned(),
            },
            500,
        ),
        (EndpointOutcome::Quarantined { retry }, 503),
        (EndpointOutcome::Busy, 503),
    ] {
        phases.serve(outcome);
        assert_eq!(send(address, &open, long, "secret"), status);
    }
    let unfit = format!("POST {PLACE}unfit");
    assert_eq!(send(address, &unfit, long, "secret"), 503);
    // The same reason is said once a minute, and counted each time.
    for _ in 0..2 {
        let wrong = "X-Token: secret\r\nContent-Length: 6\r\n";
        assert_eq!(send(address, &token, wrong, "secret"), 401);
    }
    assert_eq!(send(address, &token, long, "secret"), 401);
    assert_eq!(send(address, &open, "Content-Length: 1025\r\n", ""), 413);
    // It does not come.
    assert_eq!(send(address, &open, long, ""), 408);
    let large = format!("Content-Length: 1001\r\n{}", "");
    assert_eq!(send(address, &open, &large, &"a".repeat(1_001)), 503);
    until(metrics, 12);
    let mut leaves = Connection::open(address).unwrap();
    let head = format!("{open} HTTP/1.1\r\nHost: example.com\r\n{long}\r\nsec");
    leaves.send(&head).unwrap();
    drop(leaves);
    until(metrics, 13);
}

fn check(captured: &Captured, recorded: &[Recorded]) {
    let expected = [
        "answered",
        "not-modified",
        "failed",
        "quarantined",
        "busy",
        "no-secret",
        "unproven",
        "unproven",
        "unproven",
        "too-large",
        "too-slow",
        "no-room",
        "left",
    ];
    assert_eq!(labels(recorded, "whisper.endpoint.requests"), expected);
    assert_eq!(labels(recorded, "whisper.endpoint.duration"), expected);
    let reasons = ["wrong", "wrong", "missing"];
    assert_eq!(labels(recorded, "whisper.endpoint.unproven"), reasons);
    let held = recorded.iter();
    let held: Vec<_> = held
        .filter(|one| one.name == "whisper.endpoint.messages.held")
        .map(|one| one.value)
        .collect();
    assert!(held.contains(&6.0), "{held:?}");
    assert_eq!(held.last(), Some(&0.0));
    let of_requests: Vec<_> = recorded
        .iter()
        .filter(|one| one.name == "whisper.http.requests")
        .map(|one| one.labels[1].1)
        .collect();
    assert_eq!(
        of_requests[..12],
        [
            "endpoint",
            "not_modified",
            "failed",
            "endpoint_unavailable",
            "endpoint_unavailable",
            "endpoint_unavailable",
            "unproven",
            "unproven",
            "unproven",
            "body_too_large",
            "message_too_slow",
            "endpoint_unavailable",
        ]
    );

    let spans: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.endpoint.request")
        .collect();
    let outcomes: Vec<_> = spans.iter().map(|span| &*span.fields["outcome"]).collect();
    assert_eq!(outcomes, expected);
    for span in &spans {
        assert_eq!(span.parent.as_deref(), Some("whisper.http.request"));
        assert_eq!(span.fields["plugin"], "acme/shop");
        assert_eq!(span.fields.len(), 4);
    }
    assert_eq!(spans[0].fields["endpoint"], "open");
    let declared = format!("{PLACE}open/{{number}}");
    assert_eq!(spans[0].fields["address"], declared);

    let refused: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.message == "a request without the right proof was refused")
        .map(|event| {
            assert_eq!(event.level, Level::WARN);
            assert_eq!(event.fields["plugin"], "acme/shop");
            assert_eq!(event.fields["address"], format!("{PLACE}token/{{number}}"));
            (&*event.fields["endpoint"], &*event.fields["reason"])
        })
        .collect();
    assert_eq!(refused, [("token", "wrong"), ("token", "missing")]);
}

#[test]
fn each_request_to_an_endpoint_is_recorded_without_anything_that_was_sent() {
    let captured = capture_process();
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let local = LoopbackAddress::new("127.0.0.1:0".parse().unwrap()).unwrap();
    let server = Server::bind(Listening::SameMachine(local)).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let phases = Arc::new(phases());
    let driven = Arc::clone(&phases);
    let limits = Limits {
        message_time: Duration::from_millis(200),
        messages: 1_000,
        ..Limits::default()
    };
    let rules = IngressRules {
        rate_limit: None,
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://example.com/").unwrap(),
        additional_hosts: Vec::new(),
        kept_out: false,
    };
    let running = std::thread::spawn(move || {
        let answers = Arc::new(FakeAnswers::default());
        server.run(
            limits,
            Arc::new(Instance::new(answers, driven, rules)),
            Timestamp::now,
            metrics,
        )
    });
    ask_all(address, &phases, metrics);
    // A caller who leaves while the handler runs: it ends, and what it took is free again.
    let gate = Gate::default();
    phases.serve(answered());
    phases.hold_handlers(&gate);
    let mut leaves = Connection::open(address).unwrap();
    let head = format!("POST {PLACE}open/1 HTTP/1.1\r\nHost: example.com\r\nContent-Length: 6\r\n");
    leaves.send(&format!("{head}\r\nsecret")).unwrap();
    gate.reached(1);
    drop(leaves);
    gate.open();
    until(metrics, 14);
    stopper.stop();
    running.join().unwrap();
    let mut recorded = metrics.recorded();
    let last = |one: &Recorded| one.name.starts_with("whisper.endpoint.") && one.labels.len() == 1;
    // Whether the caller had left before the handler ended is not told: both happen.
    for name in ["whisper.endpoint.requests", "whisper.endpoint.duration"] {
        let at = recorded
            .iter()
            .rposition(|one| one.name == name && last(one));
        let ended = recorded.remove(at.unwrap()).labels[0].1;
        assert!(["left", "answered"].contains(&ended), "{ended}");
    }
    let mut captured = captured();
    let of_last = |span: &testkit::telemetry::CapturedSpan| span.name == "whisper.endpoint.request";
    let at = captured.spans.iter().rposition(of_last).unwrap();
    captured.spans.remove(at);
    check(&captured, &recorded);
    let everything = format!("{captured:?}{recorded:?}").to_lowercase();
    // The only outcome with this word is a name.
    let everything = everything.replace("no-secret", "");
    assert!(!everything.contains("secret"), "{everything}");
}
