//! What a child theme costs (specs/033-child-themes SC-005). Unix only, as `measuring` is.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::time::Duration;

use testkit::http::Connection;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, add_to};
use crate::many_extensions::start;
use crate::measuring::{fifty_visitors_of, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// How many posts the site has.
const POSTS: usize = 1_000;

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

/// A site that has a theme and its child, and shows the child.
fn with_child() -> Site {
    let site = site_with(&site_toml(ONE), POSTS, 10);
    add_to(&site);
    show(&site, child(""));
    site
}

#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn a_child_costs_visitors_next_to_nothing() {
    let visitors = answers(&with_child());
    assert!(visitors < Duration::from_millis(50), "{visitors:?}");
}

/// Few posts, so that most of a start is about the theme.
#[test]
fn a_child_costs_a_start_next_to_nothing() {
    let site = with_child();
    // The index of each is there before its start is measured.
    turn(&site, DEFAULT, CHILD);
    start(&site);
    let alone = start(&site);
    turn(&site, CHILD, DEFAULT);
    start(&site);
    let both = start(&site);
    println!("a start: {alone:?} with the parent alone, and {both:?} with a child");
    assert!(both * 10 <= alone * 11, "{alone:?} {both:?}");
}
