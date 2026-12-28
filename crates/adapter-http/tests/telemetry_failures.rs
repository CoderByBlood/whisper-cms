//! Contract test of what a server records of failures outside a request's answer
//! (specs/018-server-runtime FR-024, research R14): in a binary of its own, as it captures the
//! telemetry of every thread.

use std::net::{TcpListener, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Instance, Limits, Listening, Server};
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRules, RateLimit};
use domain::media::MediaType;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::Connection;
use testkit::telemetry::{Captured, capture_process};
use tracing::Level;

/// `socket`, as if it were a listener: accepting from it fails.
#[cfg(unix)]
fn pretending(socket: UdpSocket) -> TcpListener {
    std::os::fd::OwnedFd::from(socket).into()
}

/// `socket`, as if it were a listener: accepting from it fails.
#[cfg(windows)]
fn pretending(socket: UdpSocket) -> TcpListener {
    std::os::windows::io::OwnedSocket::from(socket).into()
}

/// The rules of a site that sets none.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn rules() -> IngressRules {
    IngressRules {
        rate_limit: Some(RateLimit::default()),
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://example.com/").unwrap(),
        additional_hosts: Vec::new(),
        kept_out: false,
    }
}

/// Whether `message` was reported at `level`, with the system's reason, before long.
fn reported(captured: &impl Fn() -> Captured, level: Level, message: &str) -> bool {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        let seen = captured().events.iter().any(|event| {
            event.message == message
                && event.level == level
                && event
                    .fields
                    .get("error")
                    .is_some_and(|error| !error.is_empty())
        });
        if seen {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_file_cut_short_and_a_connection_that_cannot_be_accepted_are_reported() {
    let captured = capture_process();
    let answers = Arc::new(FakeAnswers::default().with_cut_file(
        "/cut",
        &vec![7; 200_000],
        150_000,
        MediaType::UNKNOWN,
    ));
    let server = Server::bind(Listening::BehindProxy("127.0.0.1:0".parse().unwrap())).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let running = {
        let answers = Arc::clone(&answers);
        std::thread::spawn(move || {
            server.run(
                Limits::default(),
                Arc::new(Instance::new(
                    answers,
                    Arc::new(FakeRequestPhases::default()),
                    rules(),
                )),
                Timestamp::now,
                metrics,
            )
        })
    };
    let mut connection = Connection::open(address).unwrap();
    connection
        .send("GET /cut HTTP/1.1\r\nHost: a\r\n\r\n")
        .unwrap();
    assert_eq!(connection.head().unwrap().status, 200);
    let _ = connection.rest();
    let cut = "a file could not be read to its end";
    assert!(reported(&captured, Level::ERROR, cut));
    stopper.stop();
    assert_eq!(running.join().unwrap().closed, 0);

    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    let server = Server::on(pretending(socket)).unwrap();
    let stopper = server.stopper();
    let running = std::thread::spawn(move || {
        server.run(
            Limits::default(),
            Arc::new(Instance::new(
                answers,
                Arc::new(FakeRequestPhases::default()),
                rules(),
            )),
            Timestamp::now,
            metrics,
        )
    });
    // Something to read wakes the server, which then cannot accept it.
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let _ = sender.send_to(b"a", address).unwrap();
    let refused = "a connection could not be accepted";
    assert!(reported(&captured, Level::WARN, refused));
    stopper.stop();
    assert_eq!(running.join().unwrap().closed, 0);
}
