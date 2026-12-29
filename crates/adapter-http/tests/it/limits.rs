//! Contract tests of the limits for visitors (specs/018-server-runtime FR-020, research R10).

use std::net::{TcpListener, UdpSocket};
use std::time::{Duration, Instant};

use adapter_http::{Limits, Server};
use domain::media::MediaType;
use testkit::fakes::{FakeAnswers, Gate, page};
use testkit::http::Connection;

use crate::support::{ANY, Running, limits};

const SHORT: Duration = Duration::from_millis(300);

fn site(limits: Limits) -> Running {
    Running::within(limits, FakeAnswers::default().with("/", page("hello")))
}

#[test]
fn the_limits_are_those_that_are_documented() {
    let limits = Limits::default();
    assert_eq!(limits.head_bytes, 16_384);
    assert_eq!(limits.address_bytes, 8_192);
    assert_eq!(limits.body_bytes, 1_048_576);
    assert_eq!(limits.head_time, Duration::from_secs(15));
    assert_eq!(limits.stalled, Duration::from_secs(30));
    assert_eq!(limits.connections, 1_000);
    assert_eq!(limits.visitor_connections, 100);
    assert_eq!(limits.visitors, 200_000);
    assert_eq!(limits.forgetting, Duration::from_mins(1));
    assert_eq!(limits.message_time, Duration::from_secs(30));
    assert_eq!(limits.messages, 64 << 20);
    assert_eq!(limits.visitor_messages, 4 << 20);
    assert_eq!(limits.endpoint_wait, Duration::from_secs(1));
    assert!((1..=8).contains(&limits.endpoint_places));
    assert!((4..=64).contains(&limits.pages));
    assert!(limits.visitor_answers >= 1);
    assert_eq!(limits.visitor_answers * 4, usize::from(limits.pages));
    assert_eq!(limits.finishing, Duration::from_secs(30));
    assert_eq!(limits.pause, Duration::from_millis(100));
}

#[test]
fn a_head_that_is_too_large_or_not_http_is_refused() {
    let site = site(limits());
    let cookie = format!("Cookie: {}", "a".repeat(12 * 1024));
    assert_eq!(site.ask("GET", "/", &[&cookie]).status, 200);
    let cookie = format!("Cookie: {}", "a".repeat(17 * 1024));
    for (sent, status) in [
        (format!("GET / HTTP/1.1\r\n{cookie}\r\n\r\n"), 431),
        (
            format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(17 * 1024)),
            431,
        ),
        ("hello there\r\n\r\n".to_owned(), 400),
    ] {
        let mut connection = Connection::open(site.address).unwrap();
        // The server may close before everything is sent.
        let _ = connection.send(&sent);
        let reply = connection.answer().unwrap();
        assert_eq!((reply.status, reply.body.len()), (status, 0));
        assert_eq!(reply.header("connection"), Some("close"));
    }
    assert_eq!(site.get("/").status, 200);
    // A server that is told to allow less than is possible still answers.
    let small = self::site(Limits {
        head_bytes: 0,
        ..limits()
    });
    assert_eq!(small.get("/").status, 200);
}

#[test]
fn a_slow_head_and_an_idle_connection_are_closed() {
    let site = site(Limits {
        head_time: SHORT,
        ..limits()
    });
    for begun in ["", "GET / HTT", "GET / HTTP/1.1\r\nHost: a\r\n\r\n"] {
        let started = Instant::now();
        let mut connection = Connection::open(site.address).unwrap();
        connection.send(begun).unwrap();
        let _ = connection.rest().unwrap();
        let waited = started.elapsed();
        assert!(waited >= SHORT, "{begun:?}: {waited:?}");
        assert!(waited < Duration::from_secs(10), "{begun:?}: {waited:?}");
    }
    assert_eq!(site.get("/").status, 200);
}

#[test]
fn a_body_is_not_read_and_ends_the_connection() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send("GET / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nhello")
        .unwrap();
    let reply = connection.answer().unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("connection"), Some("close"));
    assert_eq!(connection.rest().unwrap(), b"");
    // Announced and never sent: the answer does not wait for it.
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 999999999\r\n\r\n")
        .unwrap();
    assert_eq!(connection.answer().unwrap().status, 413);
    assert_eq!(connection.rest().unwrap(), b"");
}

/// The heads of requests that are answered before all that was sent is read, with the answer.
fn refused_early() -> [(String, u16); 2] {
    let head = |rest: &str| format!("POST / HTTP/1.1\r\nHost: a\r\n{rest}");
    [
        (head("Content-Length: 999999999\r\n\r\n"), 413),
        (head(&format!("X-Long: {}", "a".repeat(64 * 1024))), 431),
    ]
}

/// If the server closed the connection at once, what is still on its way would reset it, and a system may then
/// throw away the answer, which the visitor has not read yet.
#[test]
fn who_is_refused_while_sending_is_not_cut_off() {
    let site = site(limits());
    for (head, status) in refused_early() {
        let mut connection = Connection::open(site.address).unwrap();
        connection.send(&head).unwrap();
        // The server has answered.
        assert_eq!(connection.head().unwrap().status, status);
        for _ in 0..5 {
            connection.send_bytes(&[b'a'; 1_000]).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        // It ended its side in order.
        connection.rest().unwrap();
    }
}

#[test]
fn who_goes_on_sending_after_a_refusal_is_cut_off() {
    let site = site(limits());
    for (head, status) in refused_early() {
        let mut connection = Connection::open(site.address).unwrap();
        connection.send(&head).unwrap();
        assert_eq!(connection.head().unwrap().status, status);
        let started = Instant::now();
        while connection.send_bytes(&[b'a'; 1_000]).is_ok() {
            assert!(started.elapsed() < Duration::from_secs(20), "{status}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn a_visitor_who_stops_reading_is_cut_off() {
    let large = vec![7; 32 * 1024 * 1024];
    let site = Running::within(
        Limits {
            stalled: SHORT,
            ..limits()
        },
        FakeAnswers::default().with_file("/large", &large, MediaType::UNKNOWN),
    );
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send("GET /large HTTP/1.1\r\nHost: a\r\n\r\n")
        .unwrap();
    assert_eq!(connection.head().unwrap().status, 200);
    std::thread::sleep(SHORT * 5);
    // What was on its way still arrives, but not the whole file.
    let got = connection.rest().map_or(0, |rest| rest.len());
    assert!(got < large.len(), "{got}");
    // One who reads gets all of it.
    assert_eq!(site.get("/large").body.len(), large.len());
}

#[test]
fn more_connections_than_allowed_wait_for_their_turn() {
    let gate = Gate::default();
    let site = Running::within(
        Limits {
            connections: 2,
            ..limits()
        },
        FakeAnswers::default()
            .with("/", page("hello"))
            .waiting("/slow", &gate),
    );
    let mut waiting: Vec<_> = (0..2)
        .map(|_| Connection::open(site.address).unwrap())
        .collect();
    for connection in &mut waiting {
        connection.send("GET /slow HTTP/1.0\r\n\r\n").unwrap();
    }
    gate.reached(2);
    let mut third = Connection::open(site.address).unwrap();
    third.send("GET / HTTP/1.0\r\n\r\n").unwrap();
    std::thread::sleep(SHORT);
    assert_eq!(site.answers.asked().len(), 2);
    gate.open();
    assert_eq!(third.answer().unwrap().status, 200);
    for connection in &mut waiting {
        assert_eq!(connection.answer().unwrap().status, 200);
    }
}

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

#[test]
fn a_server_that_cannot_accept_waits_and_still_stops() {
    let socket = UdpSocket::bind(ANY).unwrap();
    let address = socket.local_addr().unwrap();
    let server = Server::on(pretending(socket)).unwrap();
    let running = Running::of(
        server,
        Limits {
            pause: Duration::from_millis(10),
            ..limits()
        },
        FakeAnswers::default(),
    );
    let sender = UdpSocket::bind(ANY).unwrap();
    let _ = sender.send_to(b"a", address).unwrap();
    std::thread::sleep(SHORT);
    running.stopper.stop();
    assert_eq!(running.stopped().closed, 0);
    // It gave its socket back.
    drop(UdpSocket::bind(address).unwrap());
}

/// Half as many as the machine can do things at once, but `most`.
fn half(most: usize) -> usize {
    let machine = std::thread::available_parallelism().map_or(1, usize::from);
    (machine / 2).clamp(1, most)
}

#[test]
fn half_of_the_machine_is_for_handlers_of_endpoints() {
    assert_eq!(usize::from(Limits::default().endpoint_places), half(8));
}

#[test]
fn half_of_the_machine_finalizes_requests() {
    let gate = Gate::default();
    let site = site(limits());
    site.phases.hold(&gate);
    let places = half(16);
    for _ in 0..places + 2 {
        assert_eq!(site.get("/").status, 200);
    }
    gate.reached(places);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(gate.count(), places, "the others wait");
    gate.open();
    gate.reached(places + 2);
}
