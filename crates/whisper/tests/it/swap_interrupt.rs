//! A server that is stopped or ends while it makes another instance starts normally afterwards
//! (specs/040-blue-green-swaps US6; FR-022, SC-007).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use crate::living::{go_to, prepared, swapped};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

const POSTS: usize = 100;

/// What the commit `number` has: another title, posts that all differ, and a file.
fn files(number: usize) -> Vec<(String, String)> {
    let post = |post: usize| {
        let text = format!(
            "---\ntitle: Post {post} of v{number}\nauthor: ana\nstatus: published\n\
             date: 2026-01-02T00:00:00Z\ntags: [t]\n---\nIt is v{number}.\n"
        );
        (format!("content/posts/p{post}.md"), text)
    };
    let title = site_toml(ONE).replace("Pulled", &format!("Site v{number}"));
    let more = [
        ("site.toml".to_owned(), title),
        ("media/a.txt".to_owned(), format!("v{number}")),
    ];
    (0..POSTS).map(post).chain(more).collect()
}

/// Ends servers of a site at `points` points of a swap, spread over the whole time that it takes, each by `end`.
pub fn ended_at(points: usize, end: impl Fn(Serving)) {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, points + 2, files);
    let start = || Serving::start(&site, &["--log", "info", "--minute", "20"]);
    let [first, second, others @ ..] = commits.as_slice() else {
        return;
    };
    go_to(&site, first);
    let server = start();
    let began = Instant::now();
    go_to(&site, second);
    swapped(&server, second);
    // Until the former instance has ended too.
    let whole = began.elapsed() + Duration::from_millis(50);
    server.kill();
    for (point, commit) in (2..).zip(others) {
        let server = start();
        let after = whole * u32::try_from(point - 2).unwrap() / u32::try_from(points).unwrap();
        go_to(&site, commit);
        thread::sleep(after);
        end(server);
        let server = start();
        let report = &server.report;
        assert_eq!(report["commit"], commit.as_str(), "after {after:?}");
        assert!(report["held_back"].is_null(), "after {after:?}: {report}");
        let version = format!("v{point}");
        assert!(server.get("/").text().contains(&format!("Site {version}")));
        for post in (0..POSTS).step_by(11) {
            let page = server.get(&format!("/2026/01/02/p{post}/")).text();
            assert!(
                page.contains(&format!("It is {version}.")),
                "after {after:?}: {page}"
            );
        }
        assert_eq!(server.get("/media/a.txt").text(), version);
        assert!(!server.log().contains("ERROR"), "{}", server.log());
        let folder = site.work.join("site/index");
        let left = || {
            let entries = fs::read_dir(&folder).unwrap();
            let folders = entries.filter(|entry| entry.as_ref().unwrap().path().is_dir());
            folders.count()
        };
        server.log_when(|_| left() == 1);
        assert_eq!(left(), 1, "after {after:?}");
        server.kill();
    }
}

#[test]
fn a_server_ended_during_a_swap_starts_normally() {
    ended_at(8, Serving::kill);
}

#[test]
fn a_server_stopped_during_a_swap_ends_in_time_and_starts_normally() {
    ended_at(8, |server| {
        let began = Instant::now();
        server.stop();
        assert!(began.elapsed() < Duration::from_secs(30));
    });
}
