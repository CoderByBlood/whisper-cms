//! What the proxy of tests does with those who ask for something else than a tunnel to a server that is there.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};

use testkit::proxy::TestProxy;

/// What the proxy says to `request`, until it closes the connection.
fn asked(proxy: &TestProxy, request: &str) -> String {
    let mut stream = TcpStream::connect(proxy.address()).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    // A connection that breaks has ended too.
    let _ = stream.read_to_string(&mut answer);
    answer
}

#[test]
fn it_opens_tunnels_and_does_nothing_else() {
    let proxy = TestProxy::start(None).unwrap();
    let answer = asked(&proxy, "GET http://pay.example/ HTTP/1.1\r\n\r\n");
    assert!(
        answer.starts_with("HTTP/1.1 405 Method Not Allowed\r\n"),
        "{answer}"
    );
}

#[test]
fn a_server_that_is_not_there_ends_the_connection() {
    let proxy = TestProxy::start(None).unwrap();
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let request = format!("CONNECT {} HTTP/1.1\r\n\r\n", nobody.unwrap());
    assert_eq!(asked(&proxy, &request), "");
}
