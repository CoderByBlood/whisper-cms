//! No visitor notices a hundred swaps, and a server that ends during one starts normally (specs/040-blue-green-swaps
//! SC-002, SC-007). So many need a release build.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use testkit::certificates::TestAuthority;
use testkit::http::Connection;

use crate::living::{Done, QUIETLY, go_to, prepared, swapped, titled, versions};
use crate::measuring::over;
use crate::serve_https::{BASE, OWN};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};
use crate::swap_interrupt::ended_at;

/// So long a visitor waits before a new connection: a computer has only so many ports for those that it opened within a
/// minute.
const PAUSE: Duration = Duration::from_millis(50);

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
    let swaps = 100;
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
                    let mut one = over(connect(server), visitor);
                    while !done.load(Ordering::SeqCst) {
                        if visitor % 2 == 0 {
                            thread::sleep(PAUSE);
                            one = over(connect(server), visitor);
                        }
                        let is_post = requests % 2 == 1;
                        let target = if is_post { "/2026/01/02/one/" } else { "/" };
                        let reply = one.ask(target);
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
    let connect = |server: &Serving| Connection::open(server.address).unwrap();
    nobody_notices(connect, "behind_proxy = true\n", &Site::new(ONE));
}

#[test]
fn no_visitor_notices_a_hundred_swaps_over_https() {
    let authority = TestAuthority::new().unwrap();
    let site = crate::serve_https::site_at(BASE);
    site.certificate("site", &authority.valid(&["example.com"]).unwrap());
    let client = { authority.client(rustls::ALL_VERSIONS, &["http/1.1"]) }.unwrap();
    let connect =
        |server: &Serving| Connection::encrypted(server.address, "example.com", &client).unwrap();
    nobody_notices(connect, OWN, &site);
}

/// SC-007.
#[test]
fn a_server_ended_at_a_hundred_points_of_a_swap_starts_normally() {
    ended_at(100, Serving::kill);
}
