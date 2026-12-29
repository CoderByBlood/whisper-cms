//! Contract test of what a server records of handshakes, of requests by protocol, and of connections that it
//! closes (specs/019-ingress-controller FR-022 and FR-044, research R22): in a binary of its own, as it
//! captures the telemetry of every thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Instance, Limits, Listening, Server, ServingCertificates};
use application::certificates::{CertificateUse, Proof};
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRules, TrustedProxies};
use domain::serving_way::HostName;
use jiff::Timestamp;
use testkit::certificates::TestAuthority;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::{Connection, ask, network_address};
use testkit::http2::{Frame, Frames, Http2, Windows, kind};
use testkit::telemetry::capture_process;

const HOST: &str = "secret.example";
const HANDSHAKES: &str = "whisper.tls.handshakes";

/// Runs a server that listens as `listening` says, and trusts no proxy, while `visits` happen at its ports.
fn served(
    listening: Listening,
    metrics: &'static FakeMetrics,
    visits: impl FnOnce(SocketAddr, Option<SocketAddr>),
) {
    let server = Server::bind(listening).unwrap();
    let (address, plain, stopper) = (server.address(), server.plain_address(), server.stopper());
    let limits = Limits {
        handshake: Duration::from_millis(500),
        ..Limits::default()
    };
    let rules = IngressRules {
        rate_limit: None,
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://secret.example/").unwrap(),
        additional_hosts: vec![HostName::parse("www.secret.example").unwrap()],
        kept_out: false,
    };
    let answers = Arc::new(FakeAnswers::default());
    let running = std::thread::spawn(move || {
        server
            .trusting(TrustedProxies::new(Vec::new()).unwrap())
            .run(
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
    visits(address, plain);
    stopper.stop();
    assert_eq!(running.join().unwrap().closed, 0);
}

/// What `metric` counted, by its label `label`, in order.
fn counted(metrics: &FakeMetrics, metric: &str, label: &str) -> Vec<String> {
    metrics
        .recorded()
        .iter()
        .filter(|recorded| recorded.name == metric)
        .flat_map(|recorded| recorded.labels.clone())
        .filter(|(name, _)| *name == label)
        .map(|(_, value)| value.to_owned())
        .collect()
}

/// Waits until `count` handshakes were recorded. The visitor can know that one failed before the
/// server does, and the next would then be recorded first.
fn ended(metrics: &FakeMetrics, count: usize) {
    let started = Instant::now();
    while counted(metrics, HANDSHAKES, "outcome").len() < count {
        assert!(started.elapsed() < Duration::from_secs(30), "{count}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// One visit for each way that a handshake, a request, and a connection can end.
fn visits(
    address: SocketAddr,
    plain: SocketAddr,
    authority: &TestAuthority,
    certificates: &ServingCertificates,
    metrics: &FakeMetrics,
) {
    let client = |protocol| authority.client(rustls::ALL_VERSIONS, &[protocol]).unwrap();
    let (http1, http2) = (client("http/1.1"), client("h2"));
    let connect = |name| Connection::encrypted(address, name, &http1);
    assert!(connect(HOST).is_err());
    ended(metrics, 1);
    let pair = || authority.valid(&[HOST]).unwrap();
    certificates.put_in_use(&pair()).unwrap();
    assert!(connect("other.secret.example").is_err());
    ended(metrics, 2);
    let mut open = Connection::open(address).unwrap();
    open.send("GET /secret HTTP/1.1\r\n\r\n").unwrap();
    let _ = open.rest();
    ended(metrics, 3);
    // One leaves without a word.
    drop(Connection::open(address).unwrap());
    ended(metrics, 4);
    let mut silent = Connection::open(address).unwrap();
    let _ = silent.rest();
    ended(metrics, 5);
    // It does not trust the certificate, and leaves.
    let stranger = TestAuthority::new().unwrap();
    let strange = stranger.client(rustls::ALL_VERSIONS, &[]).unwrap();
    assert!(Connection::encrypted(address, HOST, &strange).is_err());
    ended(metrics, 6);
    // There is no proof yet.
    assert!(Connection::encrypted(address, HOST, &client("acme-tls/1")).is_err());
    ended(metrics, 7);
    let proof = Proof::Tls {
        host: HOST.to_owned(),
        pair: pair(),
    };
    certificates.prove(proof).unwrap();
    let strange = stranger.client(rustls::ALL_VERSIONS, &["acme-tls/1"]);
    assert!(Connection::encrypted(address, HOST, &strange.unwrap()).is_err());
    ended(metrics, 8);
    let mut shown = Connection::encrypted(address, HOST, &client("acme-tls/1")).unwrap();
    let _ = shown.rest();

    for (line, host, status) in [
        ("GET /secret HTTP/1.1", HOST, 404),
        ("GET /secret HTTP/1.0", HOST, 404),
        ("GET /secret HTTP/1.1", "other.secret.example", 421),
        ("GET /secret HTTP/1.1", "www.secret.example", 301),
    ] {
        let mut connection = connect(HOST).unwrap();
        connection
            .send(&format!("{line}\r\nHost: {host}\r\n\r\n"))
            .unwrap();
        assert_eq!(connection.answer().unwrap().status, status);
    }
    let browser = Http2::open(address, HOST, &http2, Windows::DEFAULT).unwrap();
    let reply = browser.ask("GET", "https://secret.example/secret", &[]);
    assert_eq!(reply.unwrap().status, 404);

    certificates
        .prove(Proof::Http {
            token: "token".to_owned(),
            text: "secret".to_owned(),
        })
        .unwrap();
    for (path, status) in [("/.well-known/acme-challenge/token", 200), ("/secret", 301)] {
        let reply = ask(plain, "GET", path, &[]).unwrap();
        assert_eq!(reply.status, status);
    }

    // The network ends this one, while the server waits for more: that is nobody's abuse.
    let mut broken = Frames::open(address, HOST, &http2, &[]).unwrap();
    // The server has taken the settings, and has nothing left to say.
    let taken = |frame: &Frame| (frame.kind, frame.flags) == (kind::SETTINGS, 1);
    while !taken(&broken.read().unwrap()) {}
    broken.reset().unwrap();
    // An answer to a request that is none breaks the protocol.
    let mut wrong = Frames::open(address, HOST, &http2, &[]).unwrap();
    while !taken(&wrong.read().unwrap()) {}
    wrong.send(kind::DATA, 0, 0, b"secret").unwrap();
    let _ = wrong.rest();

    let mut frames = Frames::open(address, HOST, &http2, &[]).unwrap();
    while frames.send(kind::PING, 0, 0, &[0; 8]).is_ok() {}
}

#[test]
fn handshakes_protocols_and_closed_connections_are_recorded_and_name_nobody() {
    let captured = capture_process();
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let authority = TestAuthority::new().unwrap();
    let certificates = ServingCertificates::default();
    let listening = Listening::Encrypted {
        listen: "127.0.0.1:0".parse().unwrap(),
        http: Some("127.0.0.1:0".parse().unwrap()),
        certificates: certificates.clone(),
    };
    served(listening, metrics, |address, plain| {
        visits(address, plain.unwrap(), &authority, &certificates, metrics);
    });
    assert_eq!(
        counted(metrics, HANDSHAKES, "outcome"),
        [
            "no_certificate",
            "unknown_name",
            "not_tls",
            "failed",
            "timed_out",
            "failed",
            "unknown_name",
            "failed",
            "proof",
            "ok",
            "ok",
            "ok",
            "ok",
            "ok",
            "ok",
            "ok",
            "ok"
        ]
    );
    assert_eq!(
        counted(metrics, "whisper.http.requests", "outcome"),
        [
            "not_found",
            "not_found",
            "misdirected",
            "other_host",
            "not_found",
            "proof",
            "to_https"
        ]
    );
    assert_eq!(
        counted(metrics, "whisper.http.requests", "protocol"),
        ["1.1", "1.0", "1.1", "1.1", "2", "1.1", "1.1"]
    );
    let refused = || counted(metrics, "whisper.http.connections.refused", "reason");
    assert_eq!(refused(), ["abusive", "abusive"]);

    if let Some(network) = network_address() {
        let everywhere = Listening::BehindProxy("0.0.0.0:0".parse().unwrap());
        served(everywhere, metrics, |address, _| {
            let mut other = Connection::open((network, address.port()).into()).unwrap();
            assert_eq!(other.rest().unwrap_or_default(), b"");
        });
        assert_eq!(refused(), ["abusive", "abusive", "not_a_proxy"]);
    }
    let captured = captured();
    let closed: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.message == "connection refused")
        .map(|event| event.fields["reason"].clone())
        .collect();
    assert_eq!(closed, refused());
    let everything = format!("{captured:?}{:?}", metrics.recorded()).to_lowercase();
    for visitor in ["secret", "127.0.0.1", "token"] {
        assert!(!everything.contains(visitor), "{visitor}: {everything}");
    }
}
