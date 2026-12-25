//! The built-in feeds of random sites, made by the real engine and read by a second reader
//! (specs/031-feeds SC-004, FR-008, and FR-009).

use adapter_templates::Templates;
use testkit::fakes::FakeFeedMarkup;
use testkit::random_feeds::{Compared, NoTheme, compare, no_theme};

/// The built-in templates of `whisper` that feeds are made of, and nothing for pages.
pub const SOURCES: [(&str, &str); 6] = [
    ("item", ""),
    ("listing", ""),
    ("search", ""),
    ("not-found", ""),
    (
        "feed.rss.xml",
        include_str!("../../../whisper/pages/feed.rss.xml"),
    ),
    (
        "feed.atom.xml",
        include_str!("../../../whisper/pages/feed.atom.xml"),
    ),
];

/// A site without a theme.
pub fn themes() -> NoTheme<Templates> {
    no_theme(Templates, &SOURCES)
}

#[test]
fn feeds_of_random_sites_have_what_a_look_at_every_item_says_and_nothing_hidden() {
    let found: Compared = compare(&themes(), &FakeFeedMarkup, 0..150).unwrap();
    assert!(
        found.feeds > 75 && found.entries > 75 && found.hidden > 150,
        "{found:?}"
    );
}
