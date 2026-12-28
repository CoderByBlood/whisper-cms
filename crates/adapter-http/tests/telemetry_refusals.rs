//! Contract test of what a server records of what the ingress controller refuses
//! (specs/019-ingress-controller FR-015 and FR-022, research R11): in a binary of its own, as it
//! captures the telemetry of every thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::Arc;

use adapter_http::{IngressRules, Instance, Limits, Listening, Server};
use application::telemetry::MetricKind;
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRule, CorsRules, Origin, RateLimit, TrustedProxies};
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::{Connection, ask};
use testkit::telemetry::capture_process;
use tracing::Level;

const ORIGIN: &str = "Origin: https://secret.example";
const ASKS: &str = "Access-Control-Request-Method: GET";
const VISITOR: &str = "X-Forwarded-For: 203.0.113.9";
const HEALTH: &str = "/_whisper/health";

/// The rules of a site that sets `rate_limit` and permits one website, behind `trusted_proxies`.
fn rules(rate_limit: RateLimit) -> IngressRules {
    let origins = vec![Origin::parse("https://secret.example").unwrap()];
    let base_address = BaseAddress::parse("https://secret.example/").unwrap();
    let home = CorsRule::parse_path("/", &base_address).unwrap();
    IngressRules {
        rate_limit: Some(rate_limit),
        cors: CorsRules::new(vec![CorsRule::named(home, origins).unwrap()]).unwrap(),
        base_address,
        additional_hosts: Vec::new(),
        kept_out: false,
    }
}

/// Runs a server by `rules` while `visits` happen.
fn served(
    proxies: TrustedProxies,
    rules: IngressRules,
    metrics: &'static FakeMetrics,
    visits: impl FnOnce(SocketAddr),
) {
    let server = Server::bind(Listening::BehindProxy("127.0.0.1:0".parse().unwrap())).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let limits = Limits {
        visitor_connections: 1,
        ..Limits::default()
    };
    let answers = Arc::new(FakeAnswers::default());
    let running = std::thread::spawn(move || {
        server.trusting(proxies).run(
            limits,
            Arc::new(Instance::new(
                answers,
                Arc::new(FakeRequestPhases::default()),
                rules,
            )),
            Timestamp::now,
            metrics,
        )
    });
    visits(address);
    stopper.stop();
    assert_eq!(running.join().unwrap().closed, 0);
}

#[test]
fn each_refusal_is_recorded_under_its_own_reason_and_names_nobody() {
    let captured = capture_process();
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let long = format!("/secret{}", "a".repeat(8_192));
    let cases: [(&str, &str, &[&str], u16, &str); 8] = [
        ("GET", "/secret", &["Host: secret"], 400, "bad_host"),
        ("GET", "/secret", &[ORIGIN, ORIGIN], 400, "repeated_header"),
        ("GET", &long, &[], 414, "address_too_long"),
        (
            "POST",
            "/secret",
            &["Content-Length: 2000000"],
            413,
            "body_too_large",
        ),
        ("OPTIONS", "/secret", &[ORIGIN, ASKS], 204, "preflight"),
        ("OPTIONS", "/secret", &[ORIGIN], 405, "bad_method"),
        ("GET", "/secret", &[ORIGIN], 404, "not_found"),
        ("GET", "/secret", &[ORIGIN], 429, "rate_limited"),
    ];
    let seven = RateLimit::new(1, Some(7)).unwrap();
    served(
        TrustedProxies::default(),
        rules(seven),
        metrics,
        |address| {
            for (method, target, headers, status, outcome) in cases {
                let headers: Vec<&str> = [VISITOR].iter().chain(headers).copied().collect();
                let reply = ask(address, method, target, &headers).unwrap();
                assert_eq!(reply.status, status, "{outcome}");
            }
            let mut large = Connection::open(address).unwrap();
            let cookie = "secret".repeat(3_000);
            // The server may close before everything is sent.
            let _ = large.send(&format!("GET / HTTP/1.1\r\nCookie: {cookie}\r\n\r\n"));
            assert_eq!(large.answer().unwrap().status, 431);
            // A proxy that says nothing is told of once, and the health address is not why.
            let warned = || {
                let events = captured().events;
                let warnings = events.iter().filter(|event| event.level == Level::WARN);
                warnings
                    .map(|event| event.message.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(ask(address, "GET", HEALTH, &[]).unwrap().status, 200);
            assert_eq!(warned(), [""; 0]);
            for _ in 0..3 {
                assert_eq!(ask(address, "GET", "/secret", &[]).unwrap().status, 404);
            }
            let warned = warned();
            assert_eq!(warned.len(), 1);
            assert!(warned[0].contains("X-Forwarded-For"), "{warned:?}");
        },
    );
    // Nobody is trusted, so this machine is one visitor, who may have one connection.
    let nobody = TrustedProxies::new(Vec::new()).unwrap();
    served(nobody, rules(seven), metrics, |address| {
        let mut first = Connection::open(address).unwrap();
        first
            .send("GET /_whisper/health HTTP/1.1\r\nHost: a\r\n\r\n")
            .unwrap();
        assert_eq!(first.answer().unwrap().status, 200);
        let mut second = Connection::open(address).unwrap();
        assert!(second.head().is_err());
    });

    let captured = captured();
    let outcomes = || cases.iter().map(|(.., outcome)| *outcome);
    let spans: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.http.request")
        .map(|span| span.fields["outcome"].as_str())
        .take(cases.len())
        .collect();
    assert_eq!(spans, outcomes().collect::<Vec<_>>());
    let recorded = metrics.recorded();
    for outcome in outcomes().chain(["head_too_large"]) {
        let counted = recorded.iter().filter(|metric| {
            metric.name == "whisper.http.requests" && metric.labels.contains(&("outcome", outcome))
        });
        let expected = if outcome == "not_found" { 4 } else { 1 };
        assert_eq!(counted.count(), expected, "{outcome}");
    }
    let refused: Vec<_> = recorded
        .iter()
        .filter(|metric| metric.name == "whisper.http.connections.refused")
        .map(|metric| (metric.kind, metric.labels.clone()))
        .collect();
    assert_eq!(
        refused,
        [(MetricKind::Counter, vec![("reason", "too_many")])]
    );
    let told = |message: &str| {
        let events = captured.events.iter();
        events.filter(|event| event.message == message).count()
    };
    assert_eq!(told("connection refused"), 1);
    assert_eq!(told("request refused"), 1);

    let everything = format!("{captured:?}{recorded:?}").to_lowercase();
    for visitor in ["secret", "203.0.113.9", "127.0.0.1"] {
        assert!(!everything.contains(visitor), "{visitor}: {everything}");
    }
}
