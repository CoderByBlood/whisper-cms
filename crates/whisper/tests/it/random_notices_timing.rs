//! Ten thousand notices that nobody proves, or that are too large (specs/039-live-content-updates SC-011, FR-006): none
//! makes the server fetch, and they take no memory. Unix only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fmt::Write as _;
use std::thread;

use domain::address::NOTICE_ADDRESS;
use domain::notice::{NoticeSecret, NoticeSender};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::http::Connection;

use crate::live_notice::{SECRET, notify, pushed, set_up, store};
use crate::live_timing::memory;
use crate::living::taken_up;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// The headers and the message of the forged notice `number`, and what is answered to it.
fn forged(number: usize) -> (Vec<(String, String)>, Vec<u8>, u16) {
    let guess = format!("{SECRET}{number}");
    let guessed = NoticeSecret::new(SecretValue::new(guess.into()).unwrap()).unwrap();
    let right = NoticeSecret::new(SecretValue::new(SECRET.into()).unwrap()).unwrap();
    let sign = |secret: &NoticeSecret, sender, message: &[u8]| {
        let key = secret.key(sender).unwrap();
        key.sign(message, "msg_1", Timestamp::now())
    };
    let message = format!("{{\"number\":{number}}}").into_bytes();
    let github = NoticeSender::Github;
    let (headers, status) = match number % 8 {
        0 => (Vec::new(), 401),
        1 => (sign(&guessed, github, &message), 401),
        // The proof of another message.
        2 => (sign(&right, github, b"{}"), 401),
        // That of another host, which knows the secret.
        3 => (sign(&right, NoticeSender::Forgejo, &message), 401),
        4 => {
            let mut twice = sign(&right, github, &message);
            twice.extend(twice.clone());
            (twice, 401)
        }
        5 => {
            let mut cut = sign(&right, github, &message);
            for (_, value) in &mut cut {
                value.truncate(value.len() - 1);
            }
            (cut, 401)
        }
        6 => {
            let mut changed = sign(&right, github, &message);
            for (_, value) in &mut changed {
                let last = if value.ends_with('0') { "1" } else { "0" };
                value.truncate(value.len() - 1);
                value.push_str(last);
            }
            (changed, 401)
        }
        _ => (
            vec![("content-length".to_owned(), "26214401".to_owned())],
            413,
        ),
    };
    (headers, message, status)
}

fn send(server: &Serving, number: usize) {
    let (headers, message, expected) = forged(number);
    let mut head = format!("POST {NOTICE_ADDRESS} HTTP/1.1\r\nHost: localhost\r\n");
    for (name, value) in &headers {
        let _ = write!(head, "{name}: {value}\r\n");
    }
    if expected == 401 {
        let _ = write!(head, "content-length: {}\r\n", message.len());
    }
    let mut connection = Connection::open(server.address).unwrap();
    let bytes = [head.as_bytes(), b"\r\n", &message].concat();
    connection.send_bytes(&bytes).unwrap();
    let status = connection.head().unwrap().status;
    // More than four that announce themselves rightly are not read at the same moment.
    let busy = status == 503 && [1, 2, 6].contains(&(number % 8));
    assert!(status == expected || busy, "{number}: {status}");
}

#[test]
fn ten_thousand_notices_without_a_proof_make_it_do_nothing() {
    let site = Site::new(ONE);
    let remote = site.serve(None);
    let certificate = "repository_certificate = \"authority.pem\"";
    set_up(&site, &remote.url("origin"), "github", certificate);
    assert_status(&store(&site, SECRET), 0);
    let server = Serving::start(&site, &["--log", "info"]);
    // It asks the remote once by itself after its start.
    server.log_with(&["the remote has"]);
    let commit = pushed(&site, 0);
    let before = remote.requests();
    let first = memory(server.child.id());
    thread::scope(|scope| {
        for part in 0..8 {
            let server = &server;
            scope.spawn(move || {
                for number in (part..10_000).step_by(8) {
                    // Each thread has some of every kind.
                    send(server, number / 8 + part);
                }
            });
        }
    });
    assert_eq!(remote.requests(), before);
    let log = server.log();
    assert!(!log.contains("the remote was fetched"), "{log}");
    let refused = log.matches("a notice of new commits was refused").count();
    assert!((4..=12).contains(&refused), "{refused}: {log}");

    // Four of the largest at once, which are right, take none either.
    let large = vec![b' '; 25 * 1024 * 1024];
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let status = notify(&server, NoticeSender::Github, SECRET, &large).status;
                assert_eq!(status, 202);
            });
        }
    });
    let last = memory(server.child.id());
    println!("memory: {first} KB, and {last} KB afterwards");
    assert!(last < first + 10 * 1024, "{first} KB, {last} KB");
    taken_up(&server, &commit);
}
