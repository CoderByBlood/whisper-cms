//! The built-in feeds of random sites pass the check that every feed of a theme has to pass, made by the
//! real engine and read by the real check (specs/031-feeds SC-004).

use adapter_markup::Feeds;
use adapter_templates::Templates;
use testkit::random_feeds::{compare, no_theme};

const SOURCES: [(&str, &str); 6] = [
    ("item", ""),
    ("listing", ""),
    ("search", ""),
    ("not-found", ""),
    ("feed.rss.xml", include_str!("../../pages/feed.rss.xml")),
    ("feed.atom.xml", include_str!("../../pages/feed.atom.xml")),
];

#[test]
fn built_in_feeds_of_random_sites_pass_the_check_of_feeds() {
    let themes = no_theme(Templates, &SOURCES);
    let found = compare(&themes, &Feeds, 20_000..20_150).unwrap();
    assert!(found.feeds > 75 && found.entries > 75, "{found:?}");
}
