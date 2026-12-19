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

use testkit::http::Connection;

use crate::serving::Serving;
use crate::site_repository::{ONE, Site};

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// A file larger than what the system keeps for a visitor.
const PICTURE: usize = 300_000;

/// Held by each test of this module while it measures.
static MEASURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn inline(path: &str, text: &str) -> String {
    format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len())
}

/// A site of `posts` posts of 10 KB and a picture, made by `commits` commits.
fn site(posts: usize, commits: usize) -> Site {
    let site = Site::new(ONE);
    let body = "A line of the body of a post, long enough to give it some weight.\n".repeat(150);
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
                 date = 2026-01-01\ntags = [\"t{}\"]\n+++\n{body}",
                index % 50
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
fn usage(id: u32) -> (u64, String) {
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
        assert_eq!(reply.status, 503);
    }
    thread::sleep(Duration::from_secs(1));
    let (_, before) = usage(server.child.id());
    thread::sleep(Duration::from_secs(5));
    let (memory, after) = usage(server.child.id());
    println!("started in {elapsed:?}; idle with {memory} KB");
    assert_eq!(before, after, "it uses processor time while idle");
    assert!(memory < 50 * 1024, "{memory} KB");
}

/// One visitor's requests, one after another on one connection; gives how long each took.
fn visit(address: SocketAddr, visitor: usize) -> Vec<Duration> {
    let mut connection = Connection::open(address).unwrap();
    (0..200)
        .map(|at| {
            let index = (visitor * 977 + at * 131) % 10_000;
            let (target, status) = match at % 5 {
                0 => ("/media/picture.jpg".to_owned(), 200),
                1 => (format!("/tag/t{}/", index % 50), 503),
                2 => (format!("/2026/01/01/nothing-{index}/"), 404),
                _ => (format!("/2026/01/01/p{index}/"), 503),
            };
            let request = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let started = Instant::now();
            connection.send(&request).unwrap();
            let reply = connection.answer().unwrap();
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
    let address = server.address;
    let visitors: Vec<_> = (0..50)
        .map(|visitor| thread::spawn(move || visit(address, visitor)))
        .collect();
    let mut times: Vec<Duration> = visitors
        .into_iter()
        .flat_map(|visitor| visitor.join().unwrap())
        .collect();
    times.sort();
    let slow = times.get(times.len() * 95 / 100).copied().unwrap();
    println!("95 % of {} answers within {slow:?}", times.len());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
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
