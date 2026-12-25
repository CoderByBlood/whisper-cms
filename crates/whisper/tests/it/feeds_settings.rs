//! What the owner of a site decides of its feeds (specs/031-feeds US6, contracts/configuration.md).

use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};
use crate::subscribing::{feeding, named, post, subscribed};

const TYPES: &str = "\n[types.docs]\nname = \"Docs\"\n";

/// A site with 101 posts, of which only the newest has an excerpt, a document, `more` files, and `last`
/// at the end of its settings.
fn site(last: &str, more: &[(&str, &str)]) -> Site {
    let mut files: Vec<(String, String)> = (0..100)
        .map(|at| {
            let text = post(1, &format!("Old {at}"), "", "The whole of it.");
            (format!("content/posts/old{at}.md"), text)
        })
        .collect();
    let newest = post(
        2,
        "Newest",
        "excerpt: In short.\ntags: [red]\n",
        "At length.",
    );
    files.push(("content/posts/newest.md".to_owned(), newest));
    files.push(("content/docs/one.md".to_owned(), post(2, "One", "", "x")));
    let mut files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    files.extend(more);
    feeding("language = \"en\"\n", &format!("{TYPES}{last}"), &files)
}

/// Scenarios 1 and 2, and FR-014: a reader gets a feed anew when it changed.
#[test]
fn the_owner_decides_how_much_a_feed_has() {
    let server = Serving::start(&site("", &[]), &[]);
    let usual = server.get("/feed/");
    let feed = subscribed(&usual);
    assert_eq!(feed.entries.len(), 10);
    assert!(feed.entries[0].body.contains("At length."));
    let version = usual.header("etag").unwrap();

    for (entries, whole) in [(1, false), (100, true)] {
        let word = if whole { "full" } else { "summary" };
        let last = format!("\n[feeds]\nentries = {entries}\ntext = \"{word}\"\n");
        let server = Serving::start(&site(&last, &[]), &[]);
        for path in ["/feed/", "/feed/atom/"] {
            let reply = testkit::http::ask(
                server.address,
                "GET",
                path,
                &[&format!("If-None-Match: {version}")],
            )
            .unwrap();
            assert_eq!(reply.text().contains("At length."), whole, "{path}");
            let feed = subscribed(&reply);
            assert_eq!(feed.entries.len(), entries, "{path}");
            assert_eq!(feed.entries[0].title, "Newest", "{path}");
            assert!(feed.entries[0].summary.contains("In short."), "{path}");
            assert_eq!(feed.entries[0].body.is_empty(), !whole, "{path}");
        }
    }
}

/// Scenario 3.
#[test]
fn the_owner_chooses_the_word_in_the_addresses() {
    let server = Serving::start(&site("\n[feeds]\nbase = \"news\"\n", &[]), &[]);
    for path in ["/news/", "/tag/red/news/atom/", "/docs/news/"] {
        assert_eq!(server.get(path).status, 200, "{path}");
    }
    for path in ["/feed/", "/tag/red/feed/atom/"] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
    let links = named(&server.get("/tag/red/"));
    let addresses: Vec<_> = links.iter().map(|[_, _, address]| address).collect();
    let expected = [
        "/news/",
        "/news/atom/",
        "/tag/red/news/",
        "/tag/red/news/atom/",
    ];
    assert_eq!(addresses, expected);
    let old = server.get("/?feed=rss2");
    assert!(old.header("location").unwrap().ends_with("/news/"));
}

/// Scenario 4: without feeds, a page may have their address.
#[test]
fn a_site_can_have_no_feeds() {
    let own = post(3, "Ours", "slug: feed\n", "Own");
    let pages = [("content/pages/feed.md", own.as_str())];
    let server = Serving::start(&site("\n[feeds]\nenabled = false\n", &pages), &[]);
    let page = server.get("/feed/");
    assert_eq!(page.status, 200);
    assert!(page.text().contains("Own"));
    for path in ["/feed/atom/", "/tag/red/feed/", "/docs/feed/"] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
    let home = server.get("/?feed=rss2");
    assert_eq!((home.status, home.header("location")), (200, None));
    for path in ["/", "/tag/red/", "/feed/", "/nothing/"] {
        assert_eq!(named(&server.get(path)), [[""; 3]; 0], "{path}");
    }
}

/// Scenario 5: what is in the way is named, with the setting that gives another way out.
#[test]
fn what_has_the_address_of_a_feed_is_reported() {
    let own = post(3, "Ours", "slug: feed\n", "Own");
    let below = post(3, "Below", "slug: atom\nparent: feed\n", "Own");
    let pages = [
        ("content/pages/feed.md", own.as_str()),
        ("content/pages/feed/atom.md", &below),
        ("content/docs/feed.md", &own),
    ];
    let redirect = "\n[[redirects]]\nfrom = \"/tag/red/feed/\"\nto = \"/docs/\"\n";
    let validated = |last: &str, status| {
        let site = site(last, &pages);
        assert_status(&site.pull(&[]), 0);
        let output = site.whisper(&["validate"], &[], None);
        assert_status(&output, status);
        text(&output.stderr)
    };
    let told = validated(redirect, 78);
    for part in [
        "error[reserved-address]: `/feed/` is the address of a feed (`feeds.base`)\n",
        "error[reserved-address]: `/feed/atom/` is the address of a feed (`feeds.base`)\n",
        "error[reserved-address]: `/docs/feed/` is the address of a feed (`feeds.base`)\n",
        "error[redirect-hides-content]: `/tag/red/feed/` is a feed of the archive of the tag `red` (`feeds.base`)\n",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let moved = format!("{redirect}\n[feeds]\nbase = \"news\"\n");
    assert_eq!(validated(&moved, 0), "");
}
