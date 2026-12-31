//! No stop of `whisper serve` cuts an answer off (specs/018-server-runtime SC-006). Unix only, for `SIGTERM`.
#![cfg(unix)]

use std::net::SocketAddr;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use testkit::http::Connection;

use crate::measuring::{PICTURE, site};
use crate::serving::Serving;

/// Asks for the picture until the server stops; counts the whole answers in `whole`.
fn load(address: SocketAddr, stopping: &AtomicBool, whole: &AtomicUsize) {
    while let Ok(mut connection) = Connection::open(address) {
        let request = "GET /media/picture.jpg HTTP/1.1\r\nHost: localhost\r\n\r\n";
        while connection.send(request).is_ok() {
            // An answer that has not begun may be missing once the server was asked to stop.
            let Ok(head) = connection.head() else {
                assert!(stopping.load(Ordering::SeqCst), "closed without an answer");
                break;
            };
            assert_eq!(head.status, 200);
            let body = connection.body(&head);
            assert_eq!(body.map(|body| body.len()).ok(), Some(PICTURE), "cut off");
            whole.fetch_add(1, Ordering::SeqCst);
        }
    }
    assert!(stopping.load(Ordering::SeqCst), "it stopped by itself");
}

#[test]
fn a_hundred_stops_under_load_cut_no_answer_off() {
    let site = site(10, 1);
    for stop in 0..100 {
        let mut server = Serving::start(&site, &[]);
        let address = server.address;
        let (stopping, whole) = (AtomicBool::new(false), AtomicUsize::new(0));
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| load(address, &stopping, &whole));
            }
            while whole.load(Ordering::SeqCst) < 20 {
                thread::yield_now();
            }
            stopping.store(true, Ordering::SeqCst);
            let id = server.child.id().to_string();
            let sent = Command::new("kill").args(["-TERM", &id]).status().unwrap();
            assert!(sent.success());
        });
        assert_eq!(server.child.wait().unwrap().code(), Some(0), "stop {stop}");
    }
}
