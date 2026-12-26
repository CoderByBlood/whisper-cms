//! `whisper serve` starts, answers, idles, and stops within the bounds of
//! specs/018-server-runtime SC-001, SC-002, SC-005, and SC-006. The bounds of time are the spec's in
//! builds without debug assertions and ten times them otherwise. Unix only, for `ps` and `SIGTERM`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::{Connection, Reply};

use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

/// How much slower a build with debug assertions may be.
pub const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// A file larger than what the system keeps for a visitor.
const PICTURE: usize = 300_000;

/// Held by each test of `whisper serve`'s times while it measures.
pub static MEASURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn inline(path: &str, text: &str) -> String {
    format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len())
}

/// A site of `posts` posts of 10 KB and a picture, made by `commits` commits.
fn site(posts: usize, commits: usize) -> Site {
    site_with(&site_toml(ONE), posts, commits)
}

/// [`site`], whose `site.toml` is `toml`.
pub fn site_with(toml: &str, posts: usize, commits: usize) -> Site {
    let body = "A line of the body of a post, long enough to give it some weight.\n".repeat(150);
    site_of(toml, posts, commits, |_| body.clone())
}

/// [`site_with`], whose posts have the bodies that `body` gives for their numbers.
pub fn site_of(toml: &str, posts: usize, commits: usize, body: impl Fn(usize) -> String) -> Site {
    let site = Site::new(ONE);
    if toml != site_toml(ONE) {
        site.commit("main", &[("site.toml", toml.as_bytes())]);
    }
    let mut stream = format!("reset refs/heads/plain\nfrom {}\n\n", site.head("main"));
    let picture = inline("media/picture.jpg", &"p".repeat(PICTURE));
    for commit in 0..commits {
        let time = 1_790_000_000 + commit;
        let _ = write!(
            stream,
            "commit refs/heads/plain\ncommitter F <f@example.com> {time} +0000\ndata 1\nc\n"
        );
        for index in (commit..posts).step_by(commits) {
            let text = format!(
                "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
                 date = 2026-01-01T00:00:00Z\ntags = [\"t{}\"]\n+++\n{}",
                index % 50,
                body(index)
            );
            stream.push_str(&inline(&format!("content/posts/p{index}.md"), &text));
        }
        if commit == 0 {
            stream.push_str(&picture);
        }
    }
    site.import(&stream);
    site
}

/// The memory in kilobytes and the processor time of the process `id`, as `ps` tells them.
pub fn usage(id: u32) -> (u64, String) {
    let id = id.to_string();
    let shown = Command::new("ps")
        .args(["-o", "rss=,time=", "-p", &id])
        .output();
    let text = crate::process::text(&shown.unwrap().stdout);
    let (memory, time) = text.trim().split_once(' ').unwrap();
    (memory.parse().unwrap(), time.trim().to_owned())
}

#[test]
fn a_site_of_a_thousand_posts_starts_in_a_second_and_then_idles() {
    let _measuring = MEASURING.lock();
    let site = site(1_000, 300);
    Serving::start(&site, &[]).kill();
    let started = Instant::now();
    let server = Serving::start(&site, &[]);
    let elapsed = started.elapsed();
    assert_eq!(server.report.get("index").unwrap(), "reused");
    assert!(elapsed < Duration::from_secs(1) * SLACK, "{elapsed:?}");

    // After some visits.
    for index in 0..1_000 {
        let reply = server.get(&format!("/2026/01/01/p{index}/"));
        assert_eq!(reply.status, 200);
    }
    thread::sleep(Duration::from_secs(1));
    let (_, before) = usage(server.child.id());
    thread::sleep(Duration::from_secs(5));
    let (memory, after) = usage(server.child.id());
    println!("started in {elapsed:?}; idle with {memory} KB");
    assert_eq!(before, after, "it uses processor time while idle");
    assert!(memory < 50 * 1024, "{memory} KB");
}

/// What gives the answer for an address, over one connection.
pub trait Ask: FnMut(&str) -> Reply {}

impl<F: FnMut(&str) -> Reply> Ask for F {}

/// The address of `visitor`, as a proxy gives it.
pub fn address(visitor: usize) -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::from(0x0a00_0000 + u32::try_from(visitor).unwrap())
}

/// How `visitor` asks over plain HTTP.
fn plainly(address: SocketAddr, visitor: usize) -> impl Ask {
    over(Connection::open(address).unwrap(), visitor)
}

/// How `visitor` asks over `connection`, of HTTP/1.1.
pub fn over(mut connection: Connection, visitor: usize) -> impl Ask {
    let from = address(visitor);
    move |target| {
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: example.com\r\nX-Forwarded-For: {from}\r\n\r\n"
        );
        connection.send(&request).unwrap();
        connection.answer().unwrap()
    }
}

/// One visitor's requests to a site of `posts` posts, one after another; gives how long each took.
fn visit(mut ask: impl Ask, visitor: usize, posts: usize) -> Vec<Duration> {
    (0..200)
        .map(|at| {
            let index = (visitor * 977 + at * 131) % posts;
            let (target, status) = match at % 5 {
                0 => ("/media/picture.jpg".to_owned(), 200),
                1 => (format!("/tag/t{}/", index % 50), 200),
                2 => (format!("/2026/01/01/nothing-{index}/"), 404),
                _ => (format!("/2026/01/01/p{index}/"), 200),
            };
            let started = Instant::now();
            let reply = ask(&target);
            let elapsed = started.elapsed();
            assert_eq!(reply.status, status, "{target}");
            elapsed
        })
        .collect()
}

#[test]
fn fifty_visitors_of_ten_thousand_posts_are_answered_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site(10_000, 10);
    let server = Serving::start(&site, &[]);
    let slow = fifty_visitors(|visitor| plainly(server.address, visitor));
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// The time within which 95 % of the answers to 50 visitors at once are given, each of whom asks as
/// `connect` makes them.
pub fn fifty_visitors<A: Ask>(connect: impl Fn(usize) -> A + Sync) -> Duration {
    fifty_visitors_of(10_000, connect)
}

/// The same for a site of `posts` posts.
pub fn fifty_visitors_of<A: Ask>(posts: usize, connect: impl Fn(usize) -> A + Sync) -> Duration {
    let mut times: Vec<Duration> = thread::scope(|scope| {
        let visitors: Vec<_> = (0..50)
            .map(|visitor| {
                let connect = &connect;
                scope.spawn(move || visit(connect(visitor), visitor, posts))
            })
            .collect();
        visitors
            .into_iter()
            .flat_map(|visitor| visitor.join().unwrap())
            .collect()
    });
    times.sort();
    let slow = times.get(times.len() * 95 / 100).copied().unwrap();
    println!("95 % of {} answers within {slow:?}", times.len());
    slow
}

/// What specs/019-ingress-controller SC-003 asks for: a visitor who sends ten times the default
/// limit, 200 requests a second, is refused and takes nothing from the others.
#[test]
fn one_visitor_who_asks_too_much_does_not_slow_the_others() {
    let _measuring = MEASURING.lock();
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
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// What specs/019-ingress-controller SC-004 asks for, with a limit that makes the server remember
/// each visitor for a minute.
#[test]
fn a_million_visitors_take_little_memory() {
    let _measuring = MEASURING.lock();
    let site = site_with(&(site_toml(ONE) + ONE_EACH), 10, 1);
    let server = Serving::start(&site, &[]);
    let address = server.address;
    a_million_visitors(&server, || Connection::open(address).unwrap());
}

/// A limit of one request for each visitor.
pub const ONE_EACH: &str = "\n[rate_limit]\nrequests_per_minute = 1\nburst = 1\n";

/// Asks `server` for a million visitors over what `connect` opens, and measures what they add.
pub fn a_million_visitors(server: &Serving, connect: impl Fn() -> Connection + Sync) {
    const AT_ONCE: u32 = 100;
    let visits = |first: u32, count: u32| {
        let mut connection = connect();
        for group in (first..first + count).step_by(AT_ONCE as usize) {
            let requests = (group..group + AT_ONCE).fold(String::new(), |mut all, visitor| {
                // Scattered, and each only once, as the factor is odd.
                let visitor = std::net::Ipv4Addr::from(visitor.wrapping_mul(0x9e37_79b1));
                let _ = write!(
                    all,
                    "PUT / HTTP/1.1\r\nHost: example.com\r\nX-Forwarded-For: {visitor}\r\n\r\n"
                );
                all
            });
            connection.send(&requests).unwrap();
            for _ in 0..AT_ONCE {
                assert_eq!(connection.answer().unwrap().status, 405);
            }
        }
    };
    // Each of eight connections is for visitors of its own, from `skip` on.
    let all = |skip: u32, each: u32| {
        thread::scope(|scope| {
            for worker in 0..8 {
                let visits = &visits;
                scope.spawn(move || visits(worker * 125_000 + skip, each));
            }
        });
    };
    all(0, AT_ONCE);
    let (before, _) = usage(server.child.id());
    let started = Instant::now();
    // Those before have used their allowance up.
    all(AT_ONCE, 125_000 - AT_ONCE);
    let (after, _) = usage(server.child.id());
    println!(
        "a million visitors in {:?}: from {before} KB to {after} KB",
        started.elapsed()
    );
    assert!(after < before + 16 * 1024, "{before} KB, {after} KB");
}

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
    let _measuring = MEASURING.lock();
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
