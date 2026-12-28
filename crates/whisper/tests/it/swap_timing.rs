//! How fast a change of the configuration is in force, what visitors notice of it, and what is left of the instances
//! before (specs/040-blue-green-swaps SC-002 to SC-004, SC-007, SC-008). The bounds are the spec's in builds without
//! debug assertions, and ten times them otherwise. Unix only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::certificates::TestAuthority;
use testkit::http::Connection;

use crate::live_timing::{memory, size, versions};
use crate::living::{go_to, prepared, swapped};
use crate::serve_https::{BASE, OWN};
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};
use crate::swap_interrupt::ended_at;

/// Fewer of what is only to be seen often enough in a build that is measured.
const SHARE: usize = if cfg!(debug_assertions) { 10 } else { 1 };

/// How the servers here are started. Their log does not have each request.
const QUIETLY: [&str; 4] = ["--log", "info,adapter_http=warn", "--minute", "20"];

/// So long a visitor waits before a new connection: a computer has only so many ports for those that it opened within a
/// minute.
const PAUSE: Duration = Duration::from_millis(50);

/// Says that it is done once it is dropped, also if a test fails.
struct Done<'a>(&'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Settings that limit no visitor.
const UNLIMITED: &str = "\n[rate_limit]\nrequests_per_minute = 1000000\nburst = 1000000\n";

/// The settings of the site with this title and more.
fn titled(title: &str, more: &str) -> (String, String) {
    let toml = site_toml(ONE).replace("Pulled", title);
    ("site.toml".to_owned(), format!("{toml}{UNLIMITED}{more}"))
}

/// SC-003: from the moment at which the branch is there until a visitor sees it.
#[test]
fn a_change_of_the_configuration_of_ten_thousand_posts_is_soon_in_force() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    let moved = "\n[permalinks]\nposts = \"/{slug}/\"\n";
    let commits = prepared(&site, 3, |number| {
        vec![match number {
            0 => titled("Second", ""),
            1 => titled("Second", moved),
            _ => titled("Third", moved),
        }]
    });
    let server = Serving::start(&site, &QUIETLY);
    let mut took = Vec::new();
    for (commit, (at, shows)) in
        commits
            .iter()
            .zip([("/", "Second"), ("/p9999/", "Post 9999"), ("/", "Third")])
    {
        go_to(&site, commit);
        let began = Instant::now();
        while !server.get(at).text().contains(shows) {
            assert!(began.elapsed() < Duration::from_mins(2), "{}", server.log());
            thread::sleep(Duration::from_millis(10));
        }
        took.push(began.elapsed());
    }
    println!("a title, all addresses, and a title again were in force after {took:?}");
    for (took, seconds) in took.into_iter().zip([10, 60, 10]) {
        assert!(took < Duration::from_secs(seconds) * SLACK, "{took:?}");
    }
}

/// SC-004: 50 visitors, while one instance after the other is made.
#[test]
fn fifty_visitors_are_answered_in_fifty_milliseconds_while_instances_are_made() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    // Limits of the text in listings concern every post, so the index is made anew.
    let commits = prepared(&site, 40, |number| {
        let limits = format!("\n[feeds]\nentries = {}\n", 10 + number % 2);
        vec![titled(&format!("Title {number}"), &limits)]
    });
    let server = Serving::start(&site, &QUIETLY);
    let visited = AtomicBool::new(false);
    let slow = thread::scope(|scope| {
        scope.spawn(|| {
            for commit in &commits {
                if visited.load(Ordering::SeqCst) {
                    break;
                }
                go_to(&site, commit);
                thread::sleep(Duration::from_millis(500));
            }
        });
        let finished = Done(&visited);
        let began = Instant::now();
        let mut slow = Duration::ZERO;
        for round in 0.. {
            let visitor_of = |visitor| {
                let connection = Connection::open(server.address).unwrap();
                over(connection, round * 50 + visitor)
            };
            slow = slow.max(fifty_visitors(visitor_of));
            if began.elapsed() > Duration::from_secs(12) {
                break;
            }
        }
        drop(finished);
        slow
    });
    let swaps = server.log().matches("the new instance serves").count();
    println!("{swaps} swaps; 95 % of the answers in each round within {slow:?}");
    assert!(swaps >= 5, "{swaps}: {}", server.log());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// A site whose title and post name the number of each of `count` commits.
fn numbered(site: &Site, count: usize) -> Vec<String> {
    prepared(site, count, |number| {
        let post = format!(
            "---\ntitle: Post version{number}\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\n\
             It is version{number}.\n"
        );
        let (path, toml) = titled(&format!("Site version{number}"), "");
        let toml = toml.replace("http://localhost:8080/", BASE);
        vec![(path, toml), ("content/posts/one.md".to_owned(), post)]
    })
}

/// SC-002: 100 swaps under 50 visitors, half of whom come over new connections, and half of whom keep theirs.
fn nobody_notices(connect: impl Fn(&Serving) -> Connection + Sync, settings: &str, site: &Site) {
    let swaps = 100 / SHARE;
    site.server_settings(settings);
    assert_status(&site.pull(&[]), 0);
    let commits = numbered(site, swaps + 1);
    go_to(site, commits.first().unwrap());
    let server = Serving::start(site, &QUIETLY);
    let done = AtomicBool::new(false);
    let (requests, seen) = thread::scope(|scope| {
        let visitors: Vec<_> = (0..50)
            .map(|visitor| {
                let (server, done, connect) = (&server, &done, &connect);
                scope.spawn(move || {
                    let mut seen = BTreeSet::new();
                    let (mut requests, mut last) = (0, 0);
                    let mut ask = over(connect(server), visitor);
                    while !done.load(Ordering::SeqCst) {
                        if visitor % 2 == 0 {
                            thread::sleep(PAUSE);
                            ask = over(connect(server), visitor);
                        }
                        let is_post = requests % 2 == 1;
                        let target = if is_post { "/2026/01/02/one/" } else { "/" };
                        let reply = ask(target);
                        let text = reply.text();
                        let versions = versions(&text);
                        assert_eq!(reply.status, 200, "{target}: {text}");
                        assert_eq!(versions.len(), 1, "{target} has {versions:?}: {text}");
                        // No later request gets a former instance.
                        let number = versions.first().unwrap().trim_start_matches("version");
                        let number: usize = number.parse().unwrap();
                        assert!(number >= last, "{number} after {last}");
                        last = number;
                        seen.insert(number);
                        requests += 1;
                    }
                    (requests, seen)
                })
            })
            .collect();
        let finished = Done(&done);
        for commit in commits.iter().skip(1) {
            go_to(site, commit);
            swapped(&server, commit);
        }
        drop(finished);
        let mut all = (0, BTreeSet::new());
        for visitor in visitors {
            let (requests, seen) = visitor.join().unwrap();
            all.0 += requests;
            all.1.extend(seen);
        }
        all
    });
    println!(
        "{requests} answers over {swaps} swaps, of {} instances",
        seen.len()
    );
    assert_eq!(
        server.log().matches("the new instance serves").count(),
        swaps
    );
    assert!(seen.len() > swaps / 2, "{seen:?}");
    server.stop();
}

#[test]
fn no_visitor_notices_a_hundred_swaps() {
    let _measuring = MEASURING.lock();
    let connect = |server: &Serving| Connection::open(server.address).unwrap();
    nobody_notices(connect, "behind_proxy = true\n", &Site::new(ONE));
}

#[test]
fn no_visitor_notices_a_hundred_swaps_over_https() {
    let _measuring = MEASURING.lock();
    let authority = TestAuthority::new().unwrap();
    let site = crate::serve_https::site_at(BASE);
    site.certificate("site", &authority.valid(&["example.com"]).unwrap());
    let client = { authority.client(rustls::ALL_VERSIONS, &["http/1.1"]) }.unwrap();
    let connect =
        |server: &Serving| Connection::encrypted(server.address, "example.com", &client).unwrap();
    nobody_notices(connect, OWN, &site);
}

/// SC-008.
#[test]
fn a_hundred_swaps_leave_no_memory_and_no_space_behind() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 1_000, 1);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 100 / SHARE.min(5), |number| {
        vec![titled(&format!("Title {number:03}"), "")]
    });
    let server = Serving::start(&site, &QUIETLY);
    let folder = site.work.join("site");
    let measured = || {
        for index in 0..100 {
            let page = server.get(&format!("/2026/01/01/p{index}/"));
            assert_eq!(page.status, 200);
        }
        thread::sleep(Duration::from_secs(1));
        let space = size(&folder.join("index")) + size(&folder.join("cache"));
        (memory(server.child.id()), space)
    };
    let mut first = (0, 0);
    for (number, commit) in commits.iter().enumerate() {
        go_to(&site, commit);
        swapped(&server, commit);
        if number == 0 {
            first = measured();
        }
    }
    let last = measured();
    println!(
        "{} swaps: from {first:?} to {last:?} (KB, bytes)",
        commits.len()
    );
    assert!(last.0 < first.0 * 11 / 10, "{first:?} {last:?}");
    assert!(last.1 < first.1 * 11 / 10, "{first:?} {last:?}");
}

/// SC-007.
#[test]
fn a_server_ended_at_a_hundred_points_of_a_swap_starts_normally() {
    let _measuring = MEASURING.lock();
    ended_at(100 / SHARE, Serving::kill);
}
