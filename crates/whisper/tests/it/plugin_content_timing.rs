//! What a plugin that reads the item of every page costs visitors, and one that reads every item of the site for its
//! sitemap (specs/038-sitemaps-discovery SC-011, SC-012). The bounds are the spec's in builds without debug assertions and ten times them otherwise. Unix only, as the site is that of
//! `serve_timing`.
#![cfg(unix)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::crawling::{crawled, start, writings};
use crate::plugin_content::{ID, NEEDS, theme};
use crate::sdk_serve::built;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};
use crate::theme_parity::extend;
use crate::themes::THEME;
use testkit::packages::Package;

/// A site of 10,000 posts with the plugin `id`, which is `package` and is granted `grants`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn with_plugin(id: &str, package: &Package, grants: &str) -> Site {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    // The posts were imported past the working copy, whose files the next commit has.
    let reset = ["reset", "--hard", "--quiet"];
    site.git.run(&site.origin, &reset).unwrap();
    let theme = theme();
    let extensions = [(THEME, &theme, "\"log\""), (id, package, grants)];
    let settings = vec![("site.toml".to_owned(), site_toml(ONE).into_bytes())];
    extend(&site, settings, THEME, &extensions);
    site
}

/// Asserts that the plugin on `server` ran for every page: one in quarantine costs nothing.
fn never_rested(server: &Serving) {
    let log = server.log();
    let failed = log.matches("an invocation of an extension failed").count();
    println!("{failed} calls failed");
    for told in log.lines().filter(|line| line.contains("by the clock")) {
        println!("{told}");
    }
    assert_eq!(failed, 0, "{log}");
    assert!(!log.contains("quarantine"), "{log}");
}

/// SC-011. The first server indexes the content, as without a plugin; the second starts as every one does.
#[test]
fn a_filter_that_reads_ten_thousand_items_is_done_within_a_minute() {
    let _measuring = MEASURING.lock();
    let grants = "\"log\", \"observe-requests\", \"propose-responses\", \"read-content\", \"read-settings\", \
                  \"guide-crawlers\"";
    let site = with_plugin("fixtures/seo", &built("rust", "seo"), grants);
    let began = Instant::now();
    let server = start(&site);
    let started = began.elapsed();
    let mut slowest = Duration::ZERO;
    let mut rounds = 0;
    // Visitors read pages until the sitemap is there.
    while writings(&server) == 0 && began.elapsed() < Duration::from_mins(1) * SLACK {
        // Others each time, as the server limits how much one asks.
        let more = rounds * 50;
        let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor + more);
        slowest = slowest.max(fifty_visitors(connect));
        rounds += 1;
    }
    let ready = began.elapsed();
    println!(
        "started in {started:?}, ready in {ready:?}; {rounds} rounds, the slowest {slowest:?}"
    );
    assert!(ready < Duration::from_mins(1) * SLACK, "{ready:?}");
    assert!(slowest < Duration::from_millis(50) * SLACK, "{slowest:?}");
    let log = server.log_with(&["an extension decided about the sitemap"]);
    // Every tag has 200 posts, and every post has a text.
    assert!(log.contains("left_out=0"), "{log}");
    assert_eq!(crawled(&server, "/sitemap.xml").status, 200);
    never_rested(&server);
}

#[test]
fn fifty_visitors_get_pages_that_a_plugin_describes_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let grants = format!("{NEEDS}, \"read-content\"");
    let site = with_plugin(ID, &built("rust", "content"), &grants);
    let server = Serving::start(&site, &[]);
    // It reads the text in each of three phases, and proposes a description in each.
    let page = server.get("/2026/01/01/p1/").text();
    for phase in ["resolved", "answering"] {
        let told = format!("<meta name=\"{phase}\" content=\"Post 1: A line of the body");
        assert!(page.contains(&told), "{page}");
    }
    let without = AtomicUsize::new(0);
    let slow = fifty_visitors(|visitor| {
        let mut ask = over(Connection::open(server.address).unwrap(), visitor);
        let without = &without;
        move |target: &str| {
            let reply = ask(target);
            // Every page of a post has all that the plugin says of it, however busy the computer is.
            if target.contains("/p") && target.starts_with("/2026") {
                let page = reply.text();
                let told =
                    |phase: &str| page.contains(&format!("<meta name=\"{phase}\" content=\"Post"));
                let complete = told("resolved") && told("answering");
                without.fetch_add(usize::from(!complete), Ordering::Relaxed);
            }
            reply
        }
    });
    let without = without.into_inner();
    println!("{without} pages came without what the plugin says");
    assert_eq!(without, 0);
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
    never_rested(&server);
}
