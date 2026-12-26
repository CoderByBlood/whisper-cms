//! Process tests that a feed tells nothing of what visitors do not see (specs/031-feeds US2).

use crate::moment::before_and_after;
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::subscribing::{feeding, post, subscribed};

const FEEDS: [&str; 6] = [
    "/feed/",
    "/feed/atom/",
    "/category/water/feed/",
    "/category/water/feed/atom/",
    "/author/ana/feed/",
    "/docs/feed/",
];

/// A site with two posts, one of which names `linked`, a document, and `files`.
fn site(linked: &str, files: &[(&str, &str)]) -> Site {
    let text = format!("See [this]({linked}) and [that](/about/).");
    let open = [
        (
            "content/taxonomies/categories.toml",
            "[[terms]]\npath = \"water\"\nname = \"Water\"\n".to_owned(),
        ),
        (
            "content/posts/one.md",
            post(1, "One", "categories: [water]\n", &text),
        ),
        ("content/posts/two.md", post(2, "Two", "", "Words")),
        ("content/docs/open.md", post(2, "Open", "", "Words")),
        ("content/pages/about.md", post(2, "About", "", "Us")),
    ];
    let mut all: Vec<_> = open
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    all.extend(files);
    let types = "\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n";
    feeding("", types, &all)
}

/// The status, the headers but the moment, and the body of an answer.
type Told = (u16, Vec<(String, String)>, Vec<u8>);

/// The answer at each of [`FEEDS`].
fn answers(site: &Site) -> Vec<Told> {
    let server = Serving::start(site, &[]);
    let replies = FEEDS.map(|path| server.get(path));
    let shown = replies.into_iter().map(|reply| {
        let headers = reply.headers.into_iter().filter(|(name, _)| name != "date");
        (reply.status, headers.collect::<Vec<_>>(), reply.body)
    });
    shown.collect()
}

/// Scenarios 1 to 4.
#[test]
fn a_site_with_hidden_items_has_the_same_feeds_as_the_site_without_them() {
    let without = answers(&site("/2025/12/09/nothing/", &[]));
    assert!(without.iter().all(|(status, ..)| *status == 200));
    let text = post(9, "The merger", "categories: [water]\n", "The merger");
    let below = post(9, "Below", "parent: above\n", "The merger");
    let hidden = [
        ("content/posts/draft.md", text.replace("published", "draft")),
        (
            "content/posts/private.md",
            text.replace("published", "private"),
        ),
        (
            "content/posts/later.md",
            text.replace("published", "scheduled")
                .replace("2025-", "2999-"),
        ),
        (
            "content/docs/above.md",
            text.replace("published", "private")
                .replace("categories: [water]\n", ""),
        ),
        ("content/docs/below.md", below),
    ];
    let hidden = hidden.each_ref().map(|(path, text)| (*path, text.as_str()));
    assert_eq!(answers(&site("/2025/12/09/nothing/", &hidden)), without);
    // The comparison sees a visible one.
    let open = [("content/posts/open.md", text.as_str())];
    assert_ne!(answers(&site("/2025/12/09/nothing/", &open)), without);
}

/// A text never leads to an item that visitors cannot open, whether it is hidden or not there yet.
#[test]
fn a_link_to_a_hidden_item_is_only_its_words() {
    let hidden = post(9, "The merger", "", "x").replace("published", "draft");
    let files = [("content/posts/secret.md", hidden.as_str())];
    let server = Serving::start(&site("secret.md", &files), &[]);
    for path in ["/feed/", "/feed/atom/"] {
        let feed = subscribed(&server.get(path));
        let body = &feed.entries[1].body;
        assert!(body.contains("See this and <a href"), "{body}");
        assert!(!server.get(path).text().contains("secret"), "{body}");
    }
}

/// Without anything being done, a scheduled post is in the feed from its moment on, and readers that
/// had the feed before get it anew.
#[test]
fn a_scheduled_post_is_in_the_feed_from_its_moment_on() {
    let mut versions = Vec::new();
    before_and_after(
        |moment| {
            let text = post(9, "The merger", "", "Words").replace("published", "scheduled");
            let text = text.replace("2025-12-09T00:00:00Z", &moment.to_string());
            Serving::start(&site("/about/", &[("content/posts/later.md", &text)]), &[])
        },
        |server| server.get("/feed/"),
        |reply, come| {
            let version = reply.header("etag").unwrap().to_owned();
            let feed = subscribed(&reply);
            if come {
                assert_eq!(feed.titles(), ["The merger", "Two", "One"]);
                assert!(!versions.contains(&version));
            } else {
                assert_eq!(feed.titles(), ["Two", "One"]);
                versions.push(version);
            }
        },
    );
    versions.dedup();
    assert_eq!(versions.len(), 1, "the version changed");
}
