//! Process tests of feeds that a theme makes, in both languages, and of the built-in feed whenever it
//! cannot (specs/031-feeds US8, SC-010).

#![expect(
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use crate::extensions::Shop;
use crate::sdk::{build, fixture};
use crate::sdk_serve::signed;
use crate::serving::Serving;
use crate::subscribing::{Subscribed, subscribed};
use crate::theme_parity::{example, site_of};

/// Serves the example site through the fixture theme `name` of `language`.
fn serving(shop: &Shop, language: &str, name: &str) -> Serving {
    let out = format!("{name}-{language}");
    build(shop, &fixture(language, name), &out, 0);
    let package = signed(&shop.work().join(out));
    let site = site_of(
        &example(),
        &format!("fixtures/{name}"),
        &package,
        "\"log\", \"read-content\"",
    );
    let server = Serving::start(&site, &[]);
    let state = &server.report["theme"]["state"];
    assert_eq!(state, "active", "{}", server.report);
    server
}

fn feed(server: &Serving, path: &str) -> Subscribed {
    subscribed(&server.get(path))
}

/// Whether the theme made `feed`.
fn is_mine(feed: &Subscribed) -> bool {
    feed.about.title.starts_with("Mine: ")
}

/// The identities of the entries of `feed`.
fn identities(feed: &Subscribed) -> Vec<&str> {
    let entries = feed.entries.iter();
    entries.map(|one| one.identity.as_str()).collect()
}

#[test]
fn a_theme_in_rust_makes_its_feeds() {
    makes_its_feeds("rust");
}

#[test]
fn a_theme_in_assemblyscript_makes_its_feeds() {
    makes_its_feeds("assemblyscript");
}

fn makes_its_feeds(language: &str) {
    let shop = Shop::new();
    let server = serving(&shop, language, "theme-feeds");
    let (rss, atom) = (feed(&server, "/feed/"), feed(&server, "/feed/atom/"));
    assert!(is_mine(&rss) && is_mine(&atom), "{rss:?} {atom:?}");
    assert_ne!(rss.entries.len(), 0);
    assert_eq!(identities(&rss), identities(&atom));
    let term = feed(&server, "/category/guides/feed/");
    assert!(is_mine(&term) && !term.entries.is_empty(), "{term:?}");
    let podcast = feed(&server, "/podcast/");
    assert_eq!(podcast.about.title, "Mine: podcast");
    // A lookup has the sticky ones first, a feed the newest; the entries are the same.
    assert_eq!(podcast.entries.len(), rss.entries.len());
    for one in &podcast.entries {
        assert!(!one.body.is_empty() && rss.entries.contains(one), "{one:?}");
    }

    // Whatever goes wrong, a reader gets a whole feed with the same entries.
    for mistake in ["trap", "slow", "page", "lie"] {
        let built_in = feed(&server, &format!("/feed/?do={mistake}"));
        assert!(!is_mine(&built_in), "{mistake}");
        assert_eq!(identities(&built_in), identities(&rss), "{mistake}");
        assert!(is_mine(&feed(&server, "/feed/")), "{mistake}");
    }
    let log = server.log_with(&["a theme failed to answer", "line 10, column"]);
    let told = log
        .lines()
        .filter(|line| line.contains("a theme failed to answer"));
    let told: Vec<_> = told.collect();
    assert_eq!(told.len(), 4, "{log}");
    assert!(
        told[3].contains("feed:rss") && told[3].contains("line 10, column"),
        "{told:?}"
    );
    let own = server.get("/podcast/?do=nothing");
    assert_eq!(own.status, 500);
    assert_eq!(own.header("content-type"), Some("text/html; charset=utf-8"));

    // That was its fifth failure, so it is stopped for a while.
    let resting = feed(&server, "/feed/");
    assert!(!is_mine(&resting));
    assert_eq!(identities(&resting), identities(&rss));
    assert_eq!(server.get("/podcast/").status, 503);

    // And with one that makes none, which is what readers get after a change of the theme.
    let other = serving(&shop, language, "theme-small");
    for path in ["/feed/", "/feed/atom/"] {
        let built_in = feed(&other, path);
        assert!(!is_mine(&built_in));
        assert_eq!(identities(&built_in), identities(&rss));
    }
    assert_eq!(other.get("/podcast/").status, 404);
}
