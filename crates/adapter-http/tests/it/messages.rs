//! Contract tests of the messages that endpoints are sent (specs/027-plugin-endpoints research R5,
//! SC-005): unchanged, within their limits, and over both protocols.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use adapter_http::{IngressRules, Limits};
use testkit::fakes::{Driven, Gate};
use testkit::http::{Connection, Reply};

use crate::endpoints::{PLACE, phases, served};
use crate::ingress::request;
use crate::rate_limit::direct;
use crate::support::{Encrypted, Running, limits, rules};

const MOST: usize = 1 << 20;

/// `length` bytes, all values among them.
fn message(length: usize) -> Vec<u8> {
    let mut state = 27_u32;
    let next = |_| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state.to_be_bytes()[0]
    };
    (0..length).map(next).collect()
}

/// The message that the last handler got.
fn received(site: &Running) -> Vec<u8> {
    let driven = site.phases.driven();
    let last = driven.iter().rev().find_map(|one| match one {
        Driven::Served(_, asked) => Some(asked.message().to_vec()),
        _ => None,
    });
    last.unwrap()
}

/// The head of a message to the `path` of the plugin, with `headers`.
fn head(path: &str, headers: &[&str]) -> String {
    let line = format!("POST {PLACE}{path} HTTP/1.1");
    request(&line, &[&["Host: example.com"], headers].concat())
}

/// `message` in pieces of `size`, as HTTP/1.1 writes one whose length it does not say.
fn chunked(message: &[u8], size: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for piece in message.chunks(size) {
        bytes.extend(format!("{:x}\r\n", piece.len()).as_bytes());
        bytes.extend(piece);
        bytes.extend(b"\r\n");
    }
    bytes.extend(b"0\r\nX-After: 1\r\n\r\n");
    bytes
}

fn site(limits: Limits) -> Running {
    Running::serving(direct(rules()), limits, phases(None))
}

fn stated(connection: &mut Connection, path: &str, message: &[u8]) -> Reply {
    let head = head(path, &[&format!("Content-Length: {}", message.len())]);
    connection.send_bytes(head.as_bytes()).unwrap();
    // The server may have refused it already.
    let _ = connection.send_bytes(message);
    connection.answer().unwrap()
}

#[test]
fn messages_of_every_size_arrive_unchanged_over_one_connection() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    for length in [0, 1, 1_023, 16_384, 65_537, MOST - 1, MOST] {
        let message = message(length);
        let reply = stated(&mut connection, "large/1", &message);
        assert_eq!(
            (reply.status, reply.header("connection")),
            (200, None),
            "{length}"
        );
        assert!(received(&site) == message, "{length}");
        connection
            .send(&head("large/1", &["Transfer-Encoding: chunked"]))
            .unwrap();
        connection.send_bytes(&chunked(&message, 10_007)).unwrap();
        let reply = connection.answer().unwrap();
        assert_eq!(
            (reply.status, reply.header("connection")),
            (200, None),
            "{length}"
        );
        assert!(received(&site) == message, "{length}");
    }
}

#[test]
fn a_message_in_pieces_is_refused_once_it_is_too_large() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send(&head("small", &["Transfer-Encoding: chunked"]))
        .unwrap();
    let mut pieces = chunked(&message(1_025), 100);
    // Its end does not come.
    pieces.truncate(pieces.len() - 17);
    connection.send_bytes(&pieces).unwrap();
    let reply = connection.answer().unwrap();
    assert_eq!(
        (reply.status, reply.header("connection")),
        (413, Some("close"))
    );
    assert_eq!(served(&site), 0);
    // To the byte.
    let mut connection = Connection::open(site.address).unwrap();
    assert_eq!(
        stated(&mut connection, "small", &message(1_024)).status,
        200
    );
    assert_eq!(
        stated(&mut connection, "small", &message(1_025)).status,
        413
    );
}

#[test]
fn a_message_that_does_not_end_never_reaches_the_plugin() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send(&head("small", &["Content-Length: 9"]))
        .unwrap();
    connection.send("half").unwrap();
    drop(connection);
    // Pieces that are not written as HTTP says.
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send(&head("small", &["Transfer-Encoding: chunked"]))
        .unwrap();
    connection.send("zz\r\n").unwrap();
    let reply = connection.answer();
    assert!(reply.map_or(true, |reply| reply.status == 400));
    assert_eq!(site.get("/").status, 404);
    assert_eq!(served(&site), 0);
}

#[test]
fn a_message_has_its_time_to_arrive() {
    let site = site(Limits {
        message_time: Duration::from_millis(100),
        ..limits()
    });
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send(&head("small", &["Content-Length: 9"]))
        .unwrap();
    connection.send("half").unwrap();
    let reply = connection.answer().unwrap();
    assert_eq!(
        (reply.status, reply.header("connection")),
        (408, Some("close"))
    );
    assert_eq!(served(&site), 0);
}

#[test]
fn a_caller_is_told_to_go_on_only_if_the_message_may_come() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    let expect = "Expect: 100-continue";
    connection
        .send(&head("small", &[expect, "Content-Length: 4"]))
        .unwrap();
    assert_eq!(connection.head().unwrap().status, 100);
    connection.send("paid").unwrap();
    assert_eq!(connection.answer().unwrap().status, 200);
    assert_eq!(received(&site), b"paid");
    connection
        .send(&head("small", &[expect, "Content-Length: 1025"]))
        .unwrap();
    assert_eq!(connection.answer().unwrap().status, 413);
}

/// Holds `count` messages of `length` bytes in handlers that wait for `gate`.
fn holding(site: &Running, gate: &Gate, count: usize, length: usize) -> Vec<Connection> {
    let open = |_| {
        let mut connection = Connection::open(site.address).unwrap();
        let length = format!("Content-Length: {length}");
        connection.send(&head("large/1", &[&length])).unwrap();
        connection
    };
    let mut held: Vec<_> = (0..count).map(open).collect();
    for connection in &mut held {
        connection.send_bytes(&message(length)).unwrap();
    }
    gate.reached(count);
    held
}

/// Research R5: what has arrived is counted until its handler is done, for each caller and for all.
#[test]
fn messages_have_only_so_much_room() {
    for (each, all) in [(2_500, 1 << 20), (1 << 20, 2_500)] {
        let site = site(Limits {
            visitor_messages: each,
            messages: all,
            endpoint_places: 8,
            ..limits()
        });
        let gate = Gate::default();
        site.phases.hold_handlers(&gate);
        let held = holding(&site, &gate, 2, 1_000);
        let mut connection = Connection::open(site.address).unwrap();
        let refused = stated(&mut connection, "small", &message(501));
        assert_eq!(
            (refused.status, refused.header("retry-after")),
            (503, Some("1"))
        );
        gate.open();
        for mut one in held {
            assert_eq!(one.answer().unwrap().status, 200);
        }
        // There is room again.
        let mut connection = Connection::open(site.address).unwrap();
        assert_eq!(
            stated(&mut connection, "large/1", &message(2_500)).status,
            200
        );
        assert_eq!(
            stated(&mut connection, "large/1", &message(2_501)).status,
            503
        );
    }
}

/// FR-010 and US3 scenario 3: callers who are slow keep nobody from the only place there is.
#[test]
fn a_message_takes_no_place_while_it_arrives() {
    let site = site(Limits {
        endpoint_places: 1,
        endpoint_wait: Duration::from_millis(100),
        ..limits()
    });
    let slow = |_| {
        let mut connection = Connection::open(site.address).unwrap();
        let head = head("small", &["Content-Length: 9"]);
        connection.send(&head).unwrap();
        connection.send("half").unwrap();
        connection
    };
    let slow: Vec<_> = (0..70).map(slow).collect();
    for _ in 0..3 {
        let mut connection = Connection::open(site.address).unwrap();
        assert_eq!(stated(&mut connection, "small", b"whole").status, 200);
    }
    assert_eq!(served(&site), 3);
    // Those who left have not reached the plugin, and the others still do.
    let mut slow = slow.into_iter();
    let mut last = slow.next().unwrap();
    drop(slow);
    last.send(" done").unwrap();
    assert_eq!(last.answer().unwrap().status, 200);
    assert_eq!(received(&site), b"half done");
    assert_eq!(served(&site), 4);
}

/// The handler ends as it would when its caller leaves, and gives its place back.
#[test]
fn a_handler_ends_also_when_its_caller_left() {
    let site = site(Limits {
        endpoint_places: 1,
        ..limits()
    });
    let gate = Gate::default();
    site.phases.hold_handlers(&gate);
    let held = holding(&site, &gate, 1, 1_000);
    drop(held);
    gate.open();
    let mut connection = Connection::open(site.address).unwrap();
    assert_eq!(stated(&mut connection, "small", b"next").status, 200);
    assert_eq!(served(&site), 2);
}

/// What was accepted before the server stops is answered.
#[test]
fn a_message_that_was_begun_is_answered_when_the_server_stops() {
    let site = site(limits());
    let mut connection = Connection::open(site.address).unwrap();
    let expect = ["Expect: 100-continue", "Content-Length: 9"];
    connection.send(&head("small", &expect)).unwrap();
    assert_eq!(connection.head().unwrap().status, 100);
    site.stopper.stop();
    while Connection::open(site.address).is_ok() {}
    connection.send("half done").unwrap();
    let reply = connection.answer().unwrap();
    assert_eq!(
        (reply.status, reply.header("connection")),
        (200, Some("close"))
    );
    assert_eq!(received(&site), b"half done");
    assert_eq!(site.stopped().closed, 0);
}

/// A caller that a proxy does not name counts with all others only.
#[test]
fn callers_who_are_not_known_share_the_room_of_all() {
    let site = Running::serving(
        rules(),
        Limits {
            visitor_messages: 10,
            ..limits()
        },
        phases(None),
    );
    let mut connection = Connection::open(site.address).unwrap();
    assert_eq!(
        stated(&mut connection, "small", &message(1_000)).status,
        200
    );
}

/// Research R5: a connection of HTTP/2 may send what its requests announce, however many there are.
#[test]
fn many_large_messages_arrive_over_one_connection_of_http2() {
    let unlimited = IngressRules {
        rate_limit: None,
        ..rules()
    };
    let site = Encrypted::serving(unlimited, limits(), phases(None));
    let browser = site.http2();
    let address = format!("https://example.com{PLACE}large/1");
    let message = message(MOST);
    for round in 0..17 {
        let asked: Vec<_> = (0..3)
            .map(|_| browser.send("POST", &address, &[], Some(&message)).unwrap())
            .collect();
        for reply in browser.answers(asked) {
            let reply = reply.unwrap();
            assert_eq!(
                (reply.status, reply.text().as_str()),
                (200, "thanks"),
                "{round}"
            );
        }
        assert!(received(&site.site) == message);
    }
    assert_eq!(served(&site.site), 51);
    // Only the request ends that is refused.
    let refused = browser.send("POST", &address, &[], Some(&vec![0; MOST + 1]));
    let refused = browser.answer(refused.unwrap());
    assert!(refused.map_or(true, |reply| reply.status == 413));
    assert_eq!(
        browser
            .ask("GET", "https://example.com/", &[])
            .unwrap()
            .status,
        404
    );
}
