//! Sites of a size to measure, visitors who ask for their pages, and what a server takes.

#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{fs, thread};

use testkit::http::{Connection, Reply};

use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

/// A file larger than what the system keeps for a visitor.
pub const PICTURE: usize = 300_000;

fn inline(path: &str, text: &str) -> String {
    format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len())
}

/// A site of `posts` posts of 10 KB and a picture, made by `commits` commits.
pub fn site(posts: usize, commits: usize) -> Site {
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

/// What gives the answer for an address, over one connection.
pub trait Ask: FnMut(&str) -> Reply {}

impl<F: FnMut(&str) -> Reply> Ask for F {}

/// The address of `visitor`, as a proxy gives it.
pub fn address(visitor: usize) -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::from(0x0a00_0000 + u32::try_from(visitor).unwrap())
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

/// All bytes of the files in `folder`.
pub fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let sizes = entries.map(|entry| {
        let path = entry.path();
        if path.is_dir() {
            size(&path)
        } else {
            // It may be tidied away meanwhile.
            entry.metadata().map_or(0, |metadata| metadata.len())
        }
    });
    sizes.sum()
}

/// The kilobytes that the process `id` keeps from others. On macOS `ps` also counts what the process has given back and
/// the system has not taken yet, which only says how much it once had, so the system is asked for the rest.
pub fn memory(id: u32) -> u64 {
    if !cfg!(target_os = "macos") {
        return usage(id).0;
    }
    let shown = Command::new("vmmap")
        .args(["--summary", &id.to_string()])
        .output();
    let text = crate::process::text(&shown.unwrap().stdout);
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("Physical footprint:"));
    let megabytes = line.unwrap().trim().strip_suffix('M').unwrap();
    // It has one digit after the point.
    let tenths: u64 = megabytes.replace('.', "").parse().unwrap();
    tenths * 1024 / 10
}

/// The file of the post `number` of [`site_with`], whose title has `version`.
pub fn post(number: usize, version: usize) -> (String, String) {
    let body = "A line of the body of a post, long enough to give it some weight.\n".repeat(150);
    let text = format!(
        "+++\ntitle = \"Post {number} v{version}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
         date = 2026-01-01T00:00:00Z\ntags = [\"t{}\"]\n+++\nThis is v{version}.\n{body}",
        number % 50
    );
    (format!("content/posts/p{number}.md"), text)
}

/// How many times each of 50 readers asks.
const EACH: usize = 40;

/// The time within which 95 % of the answers to 50 readers at once are given, who ask for `feeds` in
/// turn, each as `connect` makes them.
pub fn fifty_readers<A: Ask>(connect: impl Fn(usize) -> A + Sync, feeds: &[String]) -> Duration {
    let mut times: Vec<Duration> = thread::scope(|scope| {
        let readers: Vec<_> = (0..50)
            .map(|reader| {
                let connect = &connect;
                scope.spawn(move || {
                    let mut ask = connect(reader);
                    let times = (0..EACH).map(|at| {
                        let feed = &feeds[(reader + at) % feeds.len()];
                        let started = Instant::now();
                        let reply = ask(feed);
                        let elapsed = started.elapsed();
                        assert_eq!(reply.status, 200, "{feed}");
                        elapsed
                    });
                    times.collect::<Vec<_>>()
                })
            })
            .collect();
        let readers = readers.into_iter();
        readers.flat_map(|one| one.join().unwrap()).collect()
    });
    times.sort();
    let slow = times[times.len() * 95 / 100];
    println!("95 % of {} feeds within {slow:?}", times.len());
    slow
}

/// The 95th percentile of `times`.
pub fn p95(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times.get(times.len() * 95 / 100).copied().unwrap()
}
