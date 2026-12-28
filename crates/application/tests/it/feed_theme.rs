//! Feeds that a theme makes: what its handler is told, what is sent, and the built-in feed when it fails
//! (specs/031-feeds US8, FR-020, FR-023 to FR-026, research R9 and R11).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::fmt::Write as _;
use std::time::Duration;

use application::extensions::Invocation;
use application::places::Places as _;
use application::serving::Answer;
use application::themes::SitePage;
use domain::address::Address;
use domain::configuration::{BaseAddress, FeedEntries, FeedSettings, FeedText};
use domain::content::ContentKind;
use domain::extension::{Capability, Ending, Need};
use domain::feed::{FeedFormat, FeedOf, Identity};
use domain::template::TemplateName;
use domain::theme::PageKind;
use testkit::fakes::FakePlaces;
use testkit::fakes::{FakeSandbox, FakeTemplates};
use testkit::packages::Package;

use crate::served::themes;
use crate::served::{Served, ask, id};
use crate::themed::{PLAIN, activated, called, now, post, says, site, theme_module};
use std::sync::Arc;

pub const FEED: &str = r#"{"template":"feed.xml"}"#;

/// The routes of most tests.
pub const ROUTES: [&str; 4] = [
    "GET fallback",
    "GET feed:rss",
    "GET feed:atom /news/{name}/",
    "GET feed:rss /podcast/",
];

fn base() -> BaseAddress {
    BaseAddress::parse("https://example.com/").unwrap()
}

/// The identity of the post `name`.
pub fn of_post(name: &str) -> String {
    Identity::of_item(&base(), &id(ContentKind::Post, name)).to_string()
}

/// A correct RSS feed with an entry for each of `identities`.
pub fn rss(identities: &[&str]) -> String {
    let mut text = "<rss version=\"2.0\"><channel><title>T</title>\
                    <link>https://example.com/</link><description>D</description>"
        .to_owned();
    for one in identities {
        let guid = format!("<guid isPermaLink=\"false\">{one}</guid>");
        write!(text, "<item><title>E</title>{guid}</item>").unwrap();
    }
    text + "</channel></rss>"
}

/// The site with two posts of a term and one that has none, whose theme has `routes`, makes `xml` of the
/// template `feed.xml`, asks for `lookups`, and gives `results`.
pub fn feeding(routes: &[&str], xml: &str, lookups: &[&str], results: Vec<Invocation>) -> Served {
    let terms =
        "categories = [\"news\"]\nfeatured_image = { file = \"2026/cat.png\", alt = \"A cat\" }";
    let news = "[[terms]]\npath = \"news\"\nname = \"News\"\n";
    let mut served = site(&[
        ("content/taxonomies/categories.toml", news),
        ("content/posts/a.md", &post("A", 2, terms, "Hi [B](b.md)\n")),
        ("content/posts/b.md", &post("B", 3, terms, "Ho\n")),
        ("content/posts/other.md", &post("Other", 4, "", "Hey\n")),
        ("media/2026/cat.png", "picture"),
    ]);
    let name = TemplateName::new("feed.xml").unwrap();
    themes(&mut served).engine = FakeTemplates::default().rendering(&name, xml);
    let package = Package::theme(PLAIN, "1.0.0")
        .routing(routes, &theme_module())
        .manifest_with("\"^0.3\"", "\"^0.3.8\"")
        .requesting(Capability::Log, Need::Optional);
    let feeds = routes.iter().any(|route| route.contains("feed"));
    let package = if feeds {
        package.with("templates/feed.xml", b"feed")
    } else {
        package
    };
    let theme = activated(package, &served.themes.engine, served.site.base_address());
    themes(&mut served).active = Some(theme);
    themes(&mut served).sandbox = FakeSandbox::default()
        .asking(&theme_module(), lookups)
        .running(&theme_module(), results);
    served
}

/// As [`feeding`], with [`ROUTES`], no lookups, and always the answer `json`.
fn answering(xml: &str, json: &str) -> Served {
    feeding(&ROUTES, xml, &[], vec![says(json)])
}

fn feed(served: &Served, path: &str) -> SitePage {
    match ask(served, path, now()) {
        Ok(Answer::Page(page)) => page,
        other => panic!("{path}: {other:?}"),
    }
}

/// Whether the feed at `path` is the built-in one.
fn is_built_in(served: &Served, path: &str) -> bool {
    let page = feed(served, path);
    assert_eq!(page.status, 200);
    if page.route.is_none() {
        assert!(page.html.starts_with("built-in"), "{}", page.html);
    }
    page.route.is_none()
}

#[test]
fn a_handler_gets_the_feed_with_whole_addresses_and_identities() {
    let lookups = [
        r#"{"items":"post","bodies":true}"#,
        r#"{"item":"/2026/01/04/other/"}"#,
    ];
    let own = of_post("a");
    let served = feeding(&ROUTES, &rss(&[&own]), &lookups, vec![says(FEED)]);
    let page = feed(&served, "/category/news/feed/");
    assert_eq!(page.route.as_deref(), Some("feed:rss"));
    assert_eq!(page.kind, Some(PageKind::Feed(FeedFormat::Rss)));
    assert_eq!((page.status, page.html), (200, rss(&[&own])));

    let (number, request, found) = called(&served);
    assert_eq!(number, 1);
    assert!(request.contains(r#""found":"feed:rss""#), "{request}");
    for part in [
        r#""kind":"feed""#,
        r#""format":"rss""#,
        r#""of":"term""#,
        r#""title":"News""#,
        r#""self":"https://example.com/category/news/feed/""#,
        r#""atom":"https://example.com/category/news/feed/atom/""#,
        &format!(r#""identity":"{own}""#),
        r#""body":{"$value":"found.items.1.body"}"#,
        r#""summary":{"$value":"found.items.0.summary"}"#,
    ] {
        assert!(found.contains(part), "{part}: {found}");
    }
    let replies = served.themes.sandbox.replies();
    let [listed, other] = <[_; 2]>::try_from(replies).unwrap();
    let (listed, other) = (listed.unwrap(), other.unwrap());
    assert!(listed.contains(r#""body":{"$value":"lookup.1.items.0.body"}"#));
    assert!(other.contains(&of_post("other")), "{other}");
    // Nothing leads to a place that depends on where it is read.
    for text in [&request, &found, &listed, &other] {
        for name in ["address", "home", "image", "rss", "atom", "self"] {
            assert!(!text.contains(&format!("\"{name}\":\"/")), "{name}: {text}");
        }
    }
}

/// An owner who chose summaries decided it for the theme too.
#[test]
fn no_text_is_there_where_the_owner_chose_summaries() {
    let lookups = [r#"{"items":"post","bodies":true}"#];
    let mut served = feeding(&ROUTES, &rss(&[]), &lookups, vec![says(FEED)]);
    served.site = served.site.with_feeds(FeedSettings {
        entries: FeedEntries::new(10).unwrap(),
        text: FeedText::Summary,
    });
    assert!(!is_built_in(&served, "/feed/"));
    let found = called(&served).2;
    let listed = served.themes.sandbox.replies().pop().unwrap().unwrap();
    for text in [found, listed] {
        assert!(!text.contains("\"body\""), "{text}");
        assert!(text.contains("\"summary\""), "{text}");
    }
}

#[test]
fn a_theme_makes_only_the_feeds_that_it_has_a_route_for() {
    let xml = rss(&[]);
    let served = answering(&xml, FEED);
    for path in ["/feed/", "/author/ana/feed/", "/category/news/feed/"] {
        assert!(!is_built_in(&served, path), "{path}");
    }
    for path in ["/feed/atom/", "/category/news/feed/atom/"] {
        assert!(is_built_in(&served, path), "{path}");
    }
    let both = ["GET feed", "GET fallback", "GET feed:rss"];
    let served = feeding(&both, &xml, &[], vec![says(FEED)]);
    assert!(!is_built_in(&served, "/feed/"));
    assert_eq!(called(&served).0, 2);
    // This one is RSS, which is no answer to who asks for Atom.
    assert!(is_built_in(&served, "/feed/atom/"));
    assert_eq!(called(&served).0, 0);
}

#[test]
fn a_feed_has_the_status_and_the_headers_that_the_theme_gives() {
    let json = r#"{"template":"feed.xml","status":203,
        "headers":[["Cache-Control","max-age=60"]]}"#;
    let page = feed(&answering(&rss(&[]), json), "/feed/");
    assert_eq!(page.status, 203);
    let sent: Vec<_> = page.sent_headers().collect();
    assert!(sent.contains(&("cache-control", "max-age=60")), "{sent:?}");
    let own = answering("", r#"{"redirect":"/category/news/feed/"}"#);
    let answer = ask(&own, "/feed/", now()).unwrap();
    assert!(matches!(answer, Answer::Detour { .. }), "{answer:?}");
}

/// Entries may be left out, and added from what a lookup of the same answer found; nothing else is an
/// entry.
#[test]
fn an_entry_is_one_that_was_given_for_this_answer() {
    let (a, b, other) = (of_post("a"), of_post("b"), of_post("other"));
    let path = "/category/news/feed/";
    let lookup = [r#"{"item":"/2026/01/04/other/"}"#];
    let of_feed = Identity::of_feed(&base(), &FeedOf::Posts).to_string();
    for (entries, lookups, good) in [
        (vec![&a, &b], &[][..], true),
        (vec![&b], &[], true),
        (vec![], &[], true),
        (vec![&a, &other], &lookup, true),
        (vec![&a, &other], &[], false),
        (vec![&a, &a], &[], false),
        (vec![&of_feed], &[], false),
    ] {
        let entries: Vec<&str> = entries.into_iter().map(String::as_str).collect();
        let served = feeding(&ROUTES, &rss(&entries), lookups, vec![says(FEED)]);
        assert_eq!(!is_built_in(&served, path), good, "{entries:?} {lookups:?}");
    }
    // What another request was given does not count.
    let served = feeding(&ROUTES, &rss(&[&other]), &[], vec![says(FEED)]);
    assert!(!is_built_in(&served, "/feed/"));
    assert!(is_built_in(&served, path));
}

/// Every way to fail, with a part of the reason that the log gets.
fn failures() -> Vec<(String, Invocation, &'static str)> {
    let good = rss(&[]);
    let large = good.replace("<title>T", &format!("<title>{}", "x".repeat(4 << 20)));
    let fault = Ending::Fault {
        reason: "out of memory".to_owned(),
    };
    vec![
        (good.clone(), Invocation::ended(fault), "out of memory"),
        (
            good.clone(),
            Invocation::ended(Ending::OutOfWork),
            "more work",
        ),
        (good.clone(), Invocation::ended(Ending::OutOfTime), "longer"),
        (good.clone(), says("nonsense"), "not an object of JSON"),
        (good.clone(), says(r#"{"template":"none.xml"}"#), "none.xml"),
        (good, says(r#"{"template":"post"}"#), "ends in `.xml`"),
        (
            large,
            says(FEED),
            "line 1, column 1: a feed has at most 4 MiB",
        ),
        ("\n <rss>".to_owned(), says(FEED), "not well-formed"),
        ("<html/>".to_owned(), says(FEED), "the root of an RSS feed"),
    ]
}

#[test]
fn every_failure_gives_the_built_in_feed_or_none_at_an_address_of_its_own() {
    for (xml, result, reason) in failures() {
        let served = feeding(&ROUTES, &xml, &[], vec![result]);
        assert!(is_built_in(&served, "/feed/"), "{reason}");
        let own = ask(&served, "/podcast/", now()).unwrap();
        let good = matches!(&own, Answer::ThemeFailed { reason: said } if said.contains(reason));
        assert!(good, "{reason}: {own:?}");
        // After enough failures it is in quarantine, which changes nothing for readers.
        for _ in 0..10 {
            assert!(is_built_in(&served, "/feed/"), "{reason}");
        }
        let own = ask(&served, "/podcast/", now()).unwrap();
        assert!(matches!(own, Answer::ThemeUnavailable { .. }), "{own:?}");
    }
}

#[test]
fn a_page_is_not_made_of_a_template_of_xml() {
    let served = answering(&rss(&[]), FEED);
    let page = ask(&served, "/2026/01/02/a/", now()).unwrap();
    assert!(matches!(page, Answer::BuiltIn(_)), "{page:?}");
}

#[test]
fn a_theme_has_feeds_at_addresses_of_its_own() {
    let lookups = [r#"{"items":"post"}"#];
    let entry = of_post("a");
    let served = feeding(&ROUTES, &rss(&[&entry]), &lookups, vec![says(FEED)]);
    let page = feed(&served, "/podcast/");
    assert_eq!(page.route.as_deref(), Some("feed:rss /podcast/"));
    assert_eq!(page.kind, Some(PageKind::Feed(FeedFormat::Rss)));
    let (number, request, found) = called(&served);
    assert_eq!(number, 3);
    assert!(request.contains(r#""found":"feed:rss""#), "{request}");
    let podcast = Identity::of_address(&base(), &Address::new(["podcast"]).unwrap());
    let expected = format!(
        r#"{{"format":"rss","identity":"{podcast}","kind":"feed","of":"address","self":"https://example.com/podcast/"}}"#
    );
    assert_eq!(found, expected);

    let moved = ask(&served, "/Podcast?a=b", now()).unwrap();
    let there = matches!(&moved, Answer::Redirect { location, permanent: true }
        if location == "/podcast/?a=b");
    assert!(there, "{moved:?}");
    // The one with a name is Atom, so RSS is no answer.
    let named = ask(&served, "/news/boats/", now()).unwrap();
    assert!(matches!(named, Answer::ThemeFailed { .. }), "{named:?}");
    let (_, request, found) = called(&served);
    assert!(request.contains(r#""name":"boats""#), "{request}");
    assert!(found.contains("https://example.com/news/boats/"), "{found}");
}

#[test]
fn feeds_of_the_theme_share_the_places_of_all_feeds() {
    let mut served = answering(&rss(&[]), FEED);
    served.places = Arc::new(FakePlaces::one());
    let held = served.places.turn().take(Duration::ZERO).unwrap();
    for path in ["/feed/", "/podcast/"] {
        let answer = ask(&served, path, now()).unwrap();
        assert!(matches!(answer, Answer::FeedBusy { .. }), "{answer:?}");
    }
    drop(held);
    assert_eq!(feed(&served, "/podcast/").status, 200);
}
