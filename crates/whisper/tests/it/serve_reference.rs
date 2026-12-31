//! How soon `whisper serve` starts and answers: specs/018-server-runtime SC-001 and SC-002, and
//! specs/019-ingress-controller SC-003.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::measuring::{Ask, fifty_visitors, over, site};
use crate::serving::Serving;

#[test]
fn a_site_of_a_thousand_posts_starts_in_a_second() {
    let site = site(1_000, 300);
    Serving::start(&site, &[]).kill();
    let started = Instant::now();
    let server = Serving::start(&site, &[]);
    let elapsed = started.elapsed();
    assert_eq!(server.report.get("index").unwrap(), "reused");
    println!("started in {elapsed:?}");
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

/// How `visitor` asks over plain HTTP.
fn plainly(address: SocketAddr, visitor: usize) -> impl Ask {
    over(Connection::open(address).unwrap(), visitor)
}

#[test]
fn fifty_visitors_of_ten_thousand_posts_are_answered_in_fifty_milliseconds() {
    let site = site(10_000, 10);
    let server = Serving::start(&site, &[]);
    let slow = fifty_visitors(|visitor| plainly(server.address, visitor));
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}

/// What specs/019-ingress-controller SC-003 asks for: a visitor who sends ten times the default
/// limit, 200 requests a second, is refused and takes nothing from the others.
#[test]
fn one_visitor_who_asks_too_much_does_not_slow_the_others() {
    let site = site(10_000, 10);
    let server = Serving::start(&site, &[]);
    let address = server.address;
    let (stopping, refused) = (AtomicBool::new(false), AtomicUsize::new(0));
    let slow = thread::scope(|scope| {
        scope.spawn(|| {
            let mut connection = Connection::open(address).unwrap();
            let request =
                "GET /media/picture.jpg HTTP/1.1\r\nHost: a\r\nX-Forwarded-For: 198.51.100.1\r\n\r\n";
            while !stopping.load(Ordering::SeqCst) {
                connection.send(request).unwrap();
                if connection.answer().unwrap().status == 429 {
                    refused.fetch_add(1, Ordering::SeqCst);
                }
                thread::sleep(Duration::from_millis(4));
            }
        });
        // Until the burst is used up.
        while refused.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(10));
        }
        let slow = fifty_visitors(|visitor| plainly(address, visitor));
        stopping.store(true, Ordering::SeqCst);
        slow
    });
    println!("{} requests refused meanwhile", refused.into_inner());
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}
