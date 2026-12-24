//! What endpoints cost those who call them, and those who do not: specs/027-plugin-endpoints SC-001 to
//! SC-003. The bounds of time are the spec's in builds without debug assertions and ten times them
//! otherwise. Unix only, as the measures of `whisper serve` are.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;
use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};

use crate::callers::{endpoint, plugin};
use crate::events_timing::best;
use crate::proposals::site;
use crate::serve_timing::{MEASURING, SLACK, over};
use crate::serving::Serving;
use crate::site_repository::Site;

/// The 95th percentile of `times`.
pub fn p95(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times.get(times.len() * 95 / 100).copied().unwrap()
}

/// A server for a site with these `plugins`.
pub fn served(plugins: &[(String, Package)]) -> (Site, Serving) {
    let plugins: Vec<_> = plugins.iter().map(|(id, one)| (id.as_str(), one)).collect();
    let site = site(&plugins);
    let server = Serving::start(&site, &[]);
    (site, server)
}

/// The plugin `id` with one endpoint, `hook`, which gives back the message and does `end`.
fn hook(id: &str, end: &str) -> (String, Package) {
    let handling = Handling {
        end,
        ..Handling::saying(r#"{"status":200,"type":"image/png"}"#, Said::Message)
    };
    let tables = endpoint("hook", "POST", "hook", "");
    (id.to_owned(), plugin(id, &tables, &[handling]))
}

/// Sends `message` to the endpoint of the plugin `id`.
fn send(connection: &mut Connection, id: &str, visitor: usize, message: &[u8]) -> u16 {
    let head = format!(
        "POST /_whisper/plugins/{id}/hook HTTP/1.1\r\nHost: localhost\r\n\
         X-Forwarded-For: 198.51.100.{visitor}\r\nContent-Length: {}\r\n\r\n",
        message.len()
    );
    connection.send(&head).unwrap();
    connection.send_bytes(message).unwrap();
    connection.answer().unwrap().status
}

/// SC-001, as far as one version can tell: pages of a site whose plugin has an endpoint cost what they
/// cost with a plugin that has none. Three starts of each kind are compared, as in `events_timing`.
#[test]
fn endpoints_cost_those_who_read_pages_nothing() {
    let _measuring = MEASURING.lock();
    let sites: Vec<(Site, Serving)> = [false, true, false, true, false, true]
        .into_iter()
        .map(|has| {
            let id = "acme/shop";
            let without = (id.to_owned(), plugin(id, "", &[]));
            served(&[if has { hook(id, "") } else { without }])
        })
        .collect();
    let servers: [&Serving; 6] = std::array::from_fn(|at| &sites.get(at).unwrap().1);
    let [first, has_first, second, has_second, third, has_third] = best(servers, 11);
    println!(
        "95th percentile: without endpoints {:?}, with one {:?}",
        [first, second, third],
        [has_first, has_second, has_third]
    );
    let fastest = first.min(second).min(third);
    let slowest = first.max(second).max(third);
    // How far servers of the same kind differ is what measuring alone adds.
    let allowed = fastest + fastest * 2 * SLACK / 100 + slowest.abs_diff(fastest);
    let has = has_first.min(has_second).min(has_third);
    assert!(has <= allowed, "{has:?} is more than {allowed:?}");
}

/// SC-002.
#[test]
fn fifty_callers_with_messages_of_ten_kilobytes_wait_less_than_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let (_site, server) = served(&[hook("acme/shop", "")]);
    let (address, message) = (server.address, vec![b'a'; 10_000]);
    let times: Vec<Duration> = thread::scope(|scope| {
        let callers: Vec<_> = (1..=50)
            .map(|visitor| {
                let message = &message;
                scope.spawn(move || {
                    let mut connection = Connection::open(address).unwrap();
                    let times = (0..100).map(|_| {
                        let began = Instant::now();
                        let status = send(&mut connection, "acme/shop", visitor, message);
                        assert_eq!(status, 200);
                        began.elapsed()
                    });
                    times.collect::<Vec<_>>()
                })
            })
            .collect();
        let times = callers.into_iter().flat_map(|one| one.join().unwrap());
        times.collect()
    });
    let slowest = p95(times);
    println!("95th percentile of answers to 50 callers: {slowest:?}");
    assert!(slowest < Duration::from_millis(50) * SLACK, "{slowest:?}");
}

/// Calls the endpoint of the plugin `id` until `done`, and counts what it answered in `worked`.
fn harass(
    address: SocketAddr,
    id: &str,
    visitor: usize,
    (done, worked): (&AtomicBool, &AtomicUsize),
) {
    while !done.load(Ordering::Relaxed) {
        let mut connection = Connection::open(address).unwrap();
        for _ in 0..20 {
            if send(&mut connection, id, visitor, b"a") == 200 {
                worked.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Sends a message to the endpoint of the plugin `id` a byte at a time, until `done`.
fn crawl(address: SocketAddr, id: &str, visitor: usize, done: &AtomicBool) {
    let mut connection = Connection::open(address).unwrap();
    let head = format!(
        "POST /_whisper/plugins/{id}/hook HTTP/1.1\r\nHost: localhost\r\n\
         X-Forwarded-For: 198.51.100.{visitor}\r\nContent-Length: 60000\r\n\r\n"
    );
    connection.send(&head).unwrap();
    while !done.load(Ordering::Relaxed) {
        let _ = connection.send("a");
        thread::sleep(Duration::from_millis(20));
    }
}

/// SC-003: 40 callers of endpoints that work as long as they may, 20 each of some that never end and
/// that crash, and 20 who send as slowly as they can.
#[test]
fn hostile_endpoints_and_callers_do_not_slow_those_who_read_pages() {
    let _measuring = MEASURING.lock();
    // Its work is most of what a call may do, so that it never fails, and never rests.
    let works = "(loop $again
        (i32.store (i32.const 0) (i32.add (i32.load (i32.const 0)) (i32.const 1)))
        (br_if $again (i32.lt_u (i32.load (i32.const 0)) (i32.const 1000000))))";
    let plugins = [
        hook("acme/works", works),
        hook("acme/loops", "(loop br 0)"),
        hook("acme/crashes", "unreachable"),
    ];
    let (_site, server) = served(&plugins);
    let (address, done) = (server.address, AtomicBool::new(false));
    let worked = AtomicUsize::new(0);
    let times: Vec<Duration> = thread::scope(|scope| {
        for visitor in 1..=100 {
            let (done, both) = (&done, (&done, &worked));
            scope.spawn(move || match visitor {
                ..=40 => harass(address, "acme/works", visitor, both),
                41..=60 => harass(address, "acme/loops", visitor, both),
                61..=80 => harass(address, "acme/crashes", visitor, both),
                _ => crawl(address, "acme/works", visitor, done),
            });
        }
        thread::sleep(Duration::from_millis(200));
        let readers: Vec<_> = (200..204)
            .map(|visitor| {
                scope.spawn(move || {
                    let mut ask = over(Connection::open(address).unwrap(), visitor);
                    let times = (0..500).map(|_| {
                        let began = Instant::now();
                        assert_eq!(ask("/about/").status, 200);
                        began.elapsed()
                    });
                    times.collect::<Vec<_>>()
                })
            })
            .collect();
        let times = readers.into_iter().map(thread::ScopedJoinHandle::join);
        let times: Vec<_> = times.collect();
        done.store(true, Ordering::Relaxed);
        times.into_iter().flat_map(Result::unwrap).collect()
    });
    let slowest = p95(times);
    println!(
        "95th percentile of pages beside 100 hostile callers: {slowest:?}, while {} calls worked",
        worked.load(Ordering::Relaxed)
    );
    assert!(slowest < Duration::from_millis(50) * SLACK, "{slowest:?}");
}
