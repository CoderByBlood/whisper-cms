//! No visitor sees two commits at once, and a server that ends while it takes one up serves a whole one afterwards
//! (specs/039-live-content-updates SC-004, SC-006). So many answers and ends need a release build.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::live_interrupt::ended_at;
use crate::living::{go_to, prepared, versions};
use crate::measuring::over;
use crate::menu_pages::change;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// SC-004: every commit changes all that names its version, so an answer with two of them mixes two commits.
#[test]
fn no_answer_of_a_hundred_thousand_mixes_two_commits() {
    let requests = 100_000;
    let site = Site::new(ONE);
    add_to(&site);
    let regions =
        "\n[regions]\nsidebar = [{ widget = \"recent-posts\" }, { widget = \"categories\" }]\n";
    change(&site, |settings| format!("{settings}{regions}"));
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 1_000, |number| {
        let post = |at: usize| {
            let text = format!(
                "---\ntitle: Post {at} version{number}\nauthor: ana\nstatus: published\ndate: 2026-01-0{}T00:00:00Z\n\
                 categories: [c]\nexcerpt: In short version{number}\n---\nIt is version{number}.\n",
                at + 1
            );
            (format!("content/posts/p{at}.md"), text)
        };
        let term = format!("[[terms]]\npath = \"c\"\nname = \"Name version{number}\"\n");
        let terms = ("content/taxonomies/categories.toml".to_owned(), term);
        let file = (
            "media/a.txt".to_owned(),
            format!("version{number} ").repeat(1_000),
        );
        (0..5).map(post).chain([terms, file]).collect()
    });
    go_to(&site, &commits[0]);
    let server = Serving::start(&site, &["--log", "info", "--minute", "20"]);
    let targets = [
        "/",
        "/2026/01/02/p1/",
        "/feed/",
        "/category/c/",
        "/media/a.txt",
        "/search/?q=version",
        "/2026/01/",
    ];
    let (done, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
    let seen = thread::scope(|scope| {
        let visitors: Vec<_> = (0..8)
            .map(|visitor| {
                let (server, done) = (&server, &done);
                scope.spawn(move || {
                    let mut seen = std::collections::BTreeSet::new();
                    let mut at = 0;
                    while done.fetch_add(100, Ordering::SeqCst) < requests {
                        // No visitor asks more than is allowed.
                        at += 1;
                        let mut one = over(
                            Connection::open(server.address).unwrap(),
                            visitor * 100_000 + at,
                        );
                        for request in 0..100 {
                            let target = targets[(request + visitor) % targets.len()];
                            let reply = one.ask(target);
                            let text = reply.text();
                            let versions = versions(&text);
                            assert_eq!(reply.status, 200, "{target}: {text}");
                            assert_eq!(versions.len(), 1, "{target} has {versions:?}: {text}");
                            seen.extend(versions.into_iter().map(str::to_owned));
                        }
                    }
                    seen
                })
            })
            .collect();
        scope.spawn(|| {
            for commit in commits.iter().skip(1) {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                go_to(&site, commit);
                thread::sleep(Duration::from_millis(50));
            }
        });
        let seen = visitors
            .into_iter()
            .flat_map(|visitor| visitor.join().unwrap());
        let seen: std::collections::BTreeSet<_> = seen.collect();
        stopped.store(true, Ordering::SeqCst);
        seen
    });
    println!("{requests} answers of {} commits", seen.len());
    assert!(seen.len() >= 20, "{seen:?}");
}

/// SC-006.
#[test]
fn a_server_ended_at_a_hundred_points_serves_a_whole_commit_afterwards() {
    ended_at(100);
}
