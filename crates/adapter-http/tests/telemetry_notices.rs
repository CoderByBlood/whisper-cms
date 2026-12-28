//! Contract test of what a server records of notices of new commits (specs/039-live-content-updates FR-006): in a
//! binary of its own, as it captures the telemetry of every thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Instance, Limits, Listening, Notices, Server};
use domain::address::NOTICE_ADDRESS;
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRules, TrustedProxies};
use domain::notice::{NoticeSecret, NoticeSender};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::Connection;
use testkit::telemetry::capture_process;
use tracing::Level;

const SECRET: &str = "0123456789abcdef0123456789abcdef";

/// Sends `message` with `headers`; the connection has no answer yet.
fn send(address: SocketAddr, headers: &str, message: &str) -> Connection {
    let mut connection = Connection::open(address).unwrap();
    let head = format!("POST {NOTICE_ADDRESS}?secret HTTP/1.1\r\nHost: secret.example\r\n");
    let text = format!("{head}X-Other: secret\r\n{headers}\r\n{message}");
    connection.send(&text).unwrap();
    connection
}

/// What became of each notice, as it was counted.
fn outcomes(metrics: &FakeMetrics) -> Vec<&'static str> {
    let recorded = metrics.recorded().into_iter();
    let counted = recorded.filter(|one| one.name == "whisper.git.notices");
    let labels = counted.flat_map(|one| one.labels);
    labels.map(|(_, outcome)| outcome).collect()
}

/// Waits until `count` notices were counted.
fn until(metrics: &FakeMetrics, count: usize) {
    let began = Instant::now();
    while outcomes(metrics).len() < count {
        assert!(began.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn each_notice_is_counted_and_each_reason_of_a_refusal_is_said_once() {
    let captured = capture_process();
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let secret = NoticeSecret::new(SecretValue::new(SECRET.into()).unwrap()).unwrap();
    let key = secret.key(NoticeSender::Gitlab).unwrap();
    let server = Server::bind(Listening::BehindProxy("127.0.0.1:0".parse().unwrap())).unwrap();
    let (tell, _told) = sync_channel(1);
    let server = server.taking(Notices::new(key, tell));
    let (address, stopper) = (server.address(), server.stopper());
    let limits = Limits {
        notices: 1,
        message_time: Duration::from_millis(500),
        ..Limits::default()
    };
    let rules = IngressRules {
        rate_limit: None,
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://secret.example/").unwrap(),
        additional_hosts: Vec::new(),
        kept_out: false,
    };
    let running = std::thread::spawn(move || {
        let phases = Arc::new(FakeRequestPhases::default());
        let answers = Arc::new(FakeAnswers::default());
        server
            .trusting(TrustedProxies::new(Vec::new()).unwrap())
            .run(
                limits,
                Arc::new(Instance::new(answers, phases, rules)),
                Timestamp::now,
                metrics,
            )
    });
    let right = format!("X-Gitlab-Token: {SECRET}\r\nContent-Length: 6\r\n");
    let status =
        |headers: &str, message: &str| send(address, headers, message).answer().unwrap().status;
    assert_eq!(status(&right, "secret"), 202);
    for _ in 0..2 {
        assert_eq!(status("Content-Length: 6\r\n", "secret"), 401);
    }
    let wrong = "X-Gitlab-Token: secret\r\nContent-Length: 6\r\n";
    assert_eq!(status(wrong, "secret"), 401);
    assert_eq!(status("Content-Length: 30000000\r\n", ""), 413);
    // The rest of it does not come, and meanwhile there is no place.
    let expects = format!("{right}Expect: 100-continue\r\n");
    let mut slow = send(address, &expects, "");
    assert_eq!(slow.head().unwrap().status, 100);
    assert_eq!(status(&right, "secret"), 503);
    assert_eq!(slow.answer().unwrap().status, 408);
    let mut leaves = send(address, &expects, "");
    assert_eq!(leaves.head().unwrap().status, 100);
    drop(leaves);
    until(metrics, 8);
    stopper.stop();
    running.join().unwrap();

    let expected = [
        "taken",
        "missing",
        "missing",
        "wrong",
        "too_large",
        "busy",
        "too_slow",
        "left",
    ];
    assert_eq!(outcomes(metrics), expected);
    let captured = captured();
    let warnings = { captured.events.iter() }.filter(|event| event.level == Level::WARN);
    let reasons: Vec<&str> = warnings
        .map(|event| {
            assert_eq!(event.message, "a notice of new commits was refused");
            event.fields["reason"].as_str()
        })
        .collect();
    let said = ["missing", "wrong", "too_large", "busy", "too_slow", "left"];
    assert_eq!(reasons, said);
    // Nothing of what was sent, and not by whom.
    let all = format!("{captured:?}");
    for word in ["secret", SECRET, "127.0.0.1"] {
        assert!(!all.contains(word), "{word}");
    }
}
