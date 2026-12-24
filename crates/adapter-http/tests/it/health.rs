//! Contract tests of listening and of the health address (specs/018-server-runtime FR-005, FR-018).

use std::net::TcpListener;

use adapter_http::{Listening, Server};
use domain::address::HEALTH_ADDRESS;
use testkit::fakes::FakeAnswers;
use testkit::http::Connection;

use crate::support::{ANY, Running, same_machine};

#[test]
fn a_server_listens_where_it_says() {
    let server = Server::bind(same_machine()).unwrap();
    assert!(server.address().ip().is_loopback());
    assert_ne!(server.address().port(), 0);
    let given = Server::on(TcpListener::bind(ANY).unwrap()).unwrap();
    assert_ne!(given.address(), server.address());
}

#[test]
fn an_address_that_cannot_be_listened_on_is_named_with_the_reason() {
    let taken = TcpListener::bind(ANY).unwrap().local_addr().unwrap();
    let first = Server::bind(Listening::BehindProxy(taken)).unwrap();
    // An address of the block reserved for documentation, which no machine has.
    for address in [first.address(), "192.0.2.1:80".parse().unwrap()] {
        let error = Server::bind(Listening::BehindProxy(address)).unwrap_err();
        assert_eq!(error.address, address);
        assert_ne!(error.reason, "");
        assert_eq!(
            error.to_string(),
            format!("cannot listen on {address}: {}", error.reason)
        );
    }
}

#[test]
fn a_serving_server_is_healthy_whatever_the_site_is() {
    let running = Running::new(FakeAnswers::default().failing("/"));
    let reply = running.get(HEALTH_ADDRESS);
    assert_eq!((reply.status, reply.text().as_str()), (200, "healthy"));
    assert_eq!(
        reply.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(running.get("/_whisper/health?now").status, 200);

    let head = running.ask("HEAD", HEALTH_ADDRESS, &[]);
    assert_eq!(
        (head.status, head.header("content-length")),
        (200, Some("7"))
    );
    assert_eq!(running.ask("POST", HEALTH_ADDRESS, &[]).status, 405);
    // The site is not asked, and the clock not read.
    assert_eq!(running.answers.asked(), []);
    // Only that one address is the server's health. The site has nothing of what is beside it, and is
    // not asked either (specs/027-plugin-endpoints FR-007).
    assert_eq!(running.get("/_whisper/health/").status, 404);
    assert_eq!(running.answers.asked(), []);
}

#[test]
fn a_finishing_server_is_unhealthy_on_a_connection_that_was_open() {
    let running = Running::new(FakeAnswers::default());
    let mut open = Connection::open(running.address).unwrap();
    open.send("GET /_whisper/health HTTP/1.1\r\nHost: a\r\n")
        .unwrap();
    // Once another request is answered, the server has read the half that was sent before it.
    assert_eq!(running.get("/").status, 404);
    running.stopper.stop();
    while Connection::open(running.address).is_ok() {}
    open.send("\r\n").unwrap();
    let reply = open.answer().unwrap();
    assert_eq!((reply.status, reply.text().as_str()), (503, "unhealthy"));
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    assert_eq!(reply.header("connection"), Some("close"));
    assert_eq!(open.rest().unwrap(), b"");
    assert_eq!(running.stopped().closed, 0);
}
