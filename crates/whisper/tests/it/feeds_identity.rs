//! Process tests that no change of a site makes readers show an entry twice (specs/031-feeds US4).

use std::collections::BTreeMap;

use crate::serving::Serving;
use crate::subscribing::{BASE, Shown, feeding, post, subscribed};

const FEEDS: [&str; 4] = [
    "/feed/",
    "/feed/atom/",
    "/author/ana/feed/",
    "/author/ana/feed/atom/",
];

/// The entries of every feed of a site whose post is `text`, by feed, with settings that begin with
/// `first` and end with `last`; and the identity of its feeds in Atom.
fn entries(first: &str, last: &str, text: &str) -> (Vec<Vec<Shown>>, Vec<String>) {
    let other = post(5, "Other", "", "x");
    let files = [
        ("content/posts/one.md", text),
        ("content/posts/other.md", &other),
    ];
    let server = Serving::start(&feeding(first, last, &files), &[]);
    let feeds: Vec<_> = FEEDS
        .iter()
        .map(|path| subscribed(&server.get(path)))
        .collect();
    let own = feeds.iter().map(|feed| feed.about.identity.clone());
    let own = own.filter(|identity| !identity.is_empty()).collect();
    (feeds.into_iter().map(|feed| feed.entries).collect(), own)
}

/// The identity of each entry of `feed`, by its position.
fn identities(feed: &[Shown]) -> BTreeMap<&str, &str> {
    let mut found = BTreeMap::new();
    for entry in feed {
        let which = if entry.title == "Other" {
            "other"
        } else {
            "one"
        };
        assert_eq!(found.insert(which, entry.identity.as_str()), None);
    }
    found
}

#[test]
fn an_entry_and_a_feed_have_the_same_identity_after_every_change() {
    let before = post(9, "One", "", "Words");
    let (feeds, own) = entries("", "", &before);
    let known = identities(&feeds[0]);
    assert_eq!(own.len(), 2);
    assert_ne!(own[0], own[1]);
    assert_ne!(known["one"], known["other"]);
    let permalinks = "\n[permalinks]\nposts = \"/{slug}/\"\n";
    for (last, text) in [
        ("", before.clone()),
        ("", post(9, "Changed", "", "Words")),
        ("", post(9, "One", "", "Other words")),
        ("", post(9, "One", "slug: two\n", "Words")),
        ("", post(3, "One", "", "Words")),
        (
            "",
            post(9, "One", "tags: [red]\nexcerpt: Short.\n", "Words"),
        ),
        (
            "",
            post(9, "One", "updated: 2025-12-12T00:00:00Z\n", "Words"),
        ),
        (permalinks, before.clone()),
    ] {
        let (changed, now) = entries("", last, &text);
        for feed in feeds.iter().chain(&changed) {
            assert_eq!(identities(feed), known, "{last}{text}");
        }
        assert_eq!(now, own, "{last}{text}");
    }
}

#[test]
fn an_update_is_told_and_moves_nothing() {
    let text = post(3, "One", "updated: 2025-12-12T00:00:00Z\n", "Words");
    let (feeds, _) = entries("", "", &text);
    let (rss, atom) = (&feeds[0], &feeds[1]);
    for feed in [rss, atom] {
        let titles: Vec<_> = feed.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, ["Other", "One"]);
        assert!(feed[1].address.starts_with(BASE));
    }
    assert_eq!(rss[1].updated, "Wed, 03 Dec 2025 00:00:00 +0000");
    assert_eq!(atom[1].updated, "2025-12-12T00:00:00Z");
    assert_eq!(atom[0].updated, "2025-12-05T00:00:00Z");
}
