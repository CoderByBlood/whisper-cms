//! What a child theme costs (specs/033-child-themes SC-005). The bounds are the spec's in builds without debug
//! assertions and ten times them otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, add_to};
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors_of, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// How many posts the site has.
const POSTS: usize = 1_000;

/// The shortest of five starts of `site`.
fn start(site: &Site) -> Duration {
    let times = (0..5).map(|_| {
        let began = Instant::now();
        let server = Serving::start(site, &[]);
        let took = began.elapsed();
        drop(server);
        took
    });
    times.min().unwrap_or_default()
}

/// What 95 of 100 answers of `site` to fifty visitors take at most.
fn answers(site: &Site) -> Duration {
    let server = Serving::start(site, &[]);
    fifty_visitors_of(POSTS, |visitor| {
        over(Connection::open(server.address).unwrap(), visitor)
    })
}

/// Has `site` name `theme` as the one that shows it, in place of `other`.
fn turn(site: &Site, theme: &str, other: &str) {
    let toml = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let turned = toml.replace(other, theme);
    assert_ne!(toml, turned);
    site.commit("main", &[("site.toml", turned.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
}

/// Few posts, so that most of a start is about the theme. The two are measured in turns, and the first turn does
/// not count: the starts just after the site is made are quicker than all later ones.
#[test]
fn a_child_costs_visitors_and_a_start_next_to_nothing() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), POSTS, 10);
    add_to(&site);
    show(&site, child(""));
    start(&site);
    let (mut alone, mut both) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        turn(&site, DEFAULT, CHILD);
        alone.push((start(&site), answers(&site)));
        turn(&site, CHILD, DEFAULT);
        both.push((start(&site), answers(&site)));
    }
    eprintln!("the parent alone: {alone:?}; with a child: {both:?}");
    let least = |all: &[(Duration, Duration)]| all.iter().map(|(start, _)| *start).min().unwrap();
    assert!(
        least(&both) * 10 <= least(&alone) * 11,
        "{alone:?} {both:?}"
    );
    let visitors = both.iter().map(|(_, answer)| *answer).min().unwrap();
    assert!(visitors < Duration::from_millis(50) * SLACK, "{both:?}");
}
