//! Process tests of the feed of a site without a theme (specs/031-feeds US1 and US5,
//! contracts/http.md).

use testkit::http::{Reply, ask};

use crate::serving::Serving;
use crate::subscribing::{BASE, Subscribed, feeding, named, post, subscribed};

const POLICY: &str = "default-src 'none'; frame-ancestors 'none'; sandbox";
const RSS: &str = "application/rss+xml";
const ATOM: &str = "application/atom+xml";

/// Text that a page has with the address of another one and a picture.
const TEXT: &str = "Words of *mine* with [a link](/about/), [a place](#there), and ![a cat](/media/cat.png).\n\n\
    ## There\n";

fn site(last: &str) -> crate::site_repository::Site {
    let first = "description = \"Boats & <more>\"\nlanguage = \"en-GB\"\n";
    let mut files = vec![
        (
            "content/posts/first.md".to_owned(),
            post(1, "R&D <now>", "tags: [red]\n", TEXT),
        ),
        (
            "content/posts/second.md".to_owned(),
            post(2, "Second", "excerpt: In short.\n", "Longer."),
        ),
        (
            "content/pages/about.md".to_owned(),
            post(3, "About", "", "Us."),
        ),
    ];
    // Enough for a second page, all of them older.
    files.extend((0..10).map(|at| {
        let text = post(1, &format!("Old {at}"), "", "x").replace("2025-", "2024-");
        (format!("content/posts/old{at}.md"), text)
    }));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    feeding(first, last, &files)
}

fn feed(server: &Serving, path: &str) -> Subscribed {
    subscribed(&server.get(path))
}

#[test]
fn a_reader_gets_the_newest_posts_in_both_formats() {
    let server = Serving::start(&site(""), &[]);
    let (rss, atom) = (feed(&server, "/feed/"), feed(&server, "/feed/atom/"));
    assert_eq!(rss.titles()[..3], ["Second", "R&D <now>", "Old 0"]);
    assert_eq!(rss.entries.len(), 10);
    assert_eq!(atom.titles(), rss.titles());
    for feed in [&rss, &atom] {
        assert_eq!(feed.about.title, "Pulled");
        assert_eq!(feed.about.summary, "Boats &amp; &lt;more&gt;");
        assert_eq!(feed.about.address, format!("{BASE}/"));
        assert_eq!(feed.entries[0].summary, "<p>In short.</p>");
        let first = &feed.entries[1];
        assert_eq!(first.address, format!("{BASE}/2025/12/01/first/"));
        assert!(first.identity.starts_with("urn:uuid:"), "{first:?}");
        for part in [
            format!("<a href=\"{BASE}/about/\""),
            format!("href=\"{}#there\"", first.address),
            format!("src=\"{BASE}/media/cat.png\""),
            "<em>mine</em>".to_owned(),
        ] {
            assert!(first.body.contains(&part), "{part}: {}", first.body);
        }
        assert!(first.summary.starts_with("<p>Words of mine"), "{first:?}");
    }
    assert_eq!(rss.about.updated, "Tue, 02 Dec 2025 00:00:00 +0000");
    assert_eq!(atom.about.updated, "2025-12-02T00:00:00Z");
    for (one, other) in rss.entries.iter().zip(&atom.entries) {
        assert_eq!(one.identity, other.identity);
        assert_eq!(one.body, other.body);
    }
}

/// The headers of `reply` that say how to treat it.
fn headers(reply: &Reply) -> [Option<&str>; 5] {
    [
        "content-type",
        "cache-control",
        "content-security-policy",
        "x-content-type-options",
        "allow",
    ]
    .map(|name| reply.header(name))
}

#[test]
fn a_feed_says_what_it_is_and_is_sent_once() {
    let server = Serving::start(&site(""), &[]);
    for (path, media) in [("/feed/", RSS), ("/feed/atom/", ATOM)] {
        let reply = server.get(path);
        let media = format!("{media}; charset=utf-8");
        let expected = [
            Some(media.as_str()),
            Some("no-cache"),
            Some(POLICY),
            Some("nosniff"),
            None,
        ];
        assert_eq!((reply.status, headers(&reply)), (200, expected));
        let head = ask(server.address, "HEAD", path, &[]).unwrap();
        assert_eq!((head.status, headers(&head)), (200, expected));
        assert_eq!(head.body.len(), 0);
        assert_eq!(
            head.header("content-length"),
            reply.header("content-length")
        );
        let version = reply.header("etag").unwrap();
        assert_eq!(head.header("etag"), Some(version));
        let known = format!("If-None-Match: {version}");
        let again = ask(server.address, "GET", path, &[&known]).unwrap();
        assert_eq!((again.status, again.body.len()), (304, 0));
        // SC-003: with its headers, below 1 KB.
        let size: usize = again
            .headers
            .iter()
            .map(|(name, value)| name.len() + value.len() + 4)
            .sum();
        assert!(size < 900, "{size}");
        let post = ask(server.address, "POST", path, &[]).unwrap();
        assert_eq!(
            (post.status, post.header("allow")),
            (405, Some("GET, HEAD"))
        );
    }
}

#[test]
fn a_feed_is_only_where_a_list_of_items_is() {
    let server = Serving::start(&site(""), &[]);
    for (path, to) in [
        ("/feed", "/feed/"),
        ("/feed/atom", "/feed/atom/"),
        ("/feed/rss2/", "/feed/"),
        ("/feed/rss/", "/feed/"),
        ("/feed/rdf/", "/feed/"),
        ("/?feed=rss2", "/feed/"),
        ("/?feed=atom&a=1", "/feed/atom/?a=1"),
    ] {
        let reply = server.get(path);
        let location = reply.header("location").unwrap_or_default();
        let location = location.strip_prefix(BASE).unwrap_or(location);
        assert_eq!((reply.status, location), (301, to), "{path}");
    }
    for path in [
        "/about/feed/",
        "/2025/12/01/first/feed/",
        "/2025/feed/",
        "/2025/12/feed/atom/",
        "/search/feed/",
        "/page/2/feed/",
        "/feed/page/2/",
        "/feed/json/",
        "/nothing/feed/",
        "/author/nobody/feed/",
    ] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
    assert_eq!(server.get("/page/2/").status, 200);
}

#[test]
fn every_built_in_page_names_the_feeds() {
    let server = Serving::start(&site(""), &[]);
    let site = [[RSS, "Pulled", "/feed/"], [ATOM, "Pulled", "/feed/atom/"]]
        .map(|parts| parts.map(str::to_owned));
    for path in [
        "/",
        "/page/2/",
        "/about/",
        "/2025/12/01/first/",
        "/2025/",
        "/search/?q=words",
        "/nothing/",
    ] {
        assert_eq!(named(&server.get(path)), site, "{path}");
    }
    let tag = named(&server.get("/tag/red/"));
    assert_eq!(tag[..2], site);
    assert_eq!(
        tag[2..],
        [
            [RSS, "red – Pulled", "/tag/red/feed/"],
            [ATOM, "red – Pulled", "/tag/red/feed/atom/"]
        ]
        .map(|parts| parts.map(str::to_owned))
    );
}

/// Scenario 5: a new site can be subscribed to at once.
#[test]
fn a_site_without_posts_has_a_feed_without_entries() {
    let about = post(3, "About", "", "Us.");
    let server = Serving::start(&feeding("", "", &[("content/pages/about.md", &about)]), &[]);
    for (path, updated) in [("/feed/", ""), ("/feed/atom/", "1970-01-01T00:00:00Z")] {
        let feed = feed(&server, path);
        assert_eq!(feed.titles(), [""; 0]);
        assert_eq!(feed.about.updated, updated);
    }
    assert_eq!(named(&server.get("/about/")).len(), 2);
}
