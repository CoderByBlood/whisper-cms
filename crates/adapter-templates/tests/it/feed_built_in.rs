//! The built-in feeds as the real engine writes them, read by a second reader (specs/031-feeds
//! research R5 and R10).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use adapter_templates::Templates;
use application::themes::BuiltInPages;
use domain::configuration::TimeZoneName;
use domain::feed::{FeedFormat, FeedLimits, FeedOf, xml_length};
use domain::template::{CleanedHtml, Value};
use domain::theme::PageKind;
use testkit::fakes::FakeMetrics;
use testkit::random_feeds::FeedSite;
use testkit::xml::{Element, Xml, read};

use crate::random_feeds::{SOURCES, themes};

const ATOM: &str = "http://www.w3.org/2005/Atom";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

fn text(text: &str) -> Value {
    Value::text(text)
}

fn html(text: &str) -> Value {
    Value::Html(CleanedHtml::paragraph(text))
}

/// A site with every part of `about`.
fn site() -> Value {
    Value::fields([
        ("title", text("Tom & <Jerry>")),
        ("description", text("Cats")),
        ("language", text("en-GB")),
    ])
}

/// What an entry has at least.
fn least() -> Vec<(&'static str, Value)> {
    vec![
        ("title", text("One <b> & \u{1}two")),
        ("address", text("https://example.com/one/?a=1&b=2")),
        ("identity", text("urn:uuid:1")),
        ("date", text("2026-01-02T03:04:05Z")),
        ("author", text("ana")),
        ("summary", html("In ]]> short")),
    ]
}

/// A feed of a term with `parts` besides what it always has, and an entry of `entry`.
fn found(parts: Vec<(&'static str, Value)>, entry: Vec<(&'static str, Value)>) -> Value {
    let always = [
        ("kind", text("feed")),
        ("of", text("term")),
        ("title", text("Sea & sand")),
        ("address", text("https://example.com/sea/")),
        ("self", text("https://example.com/sea/feed/?a&b")),
        ("identity", text("urn:uuid:0")),
        ("items", Value::list([Value::fields(entry)])),
    ];
    Value::fields(always.into_iter().chain(parts))
}

/// The built-in feed of `format` that the engine makes of `site` and `found`.
fn written(format: FeedFormat, site: &Value, found: &Value) -> String {
    let pages = BuiltInPages::compile(&Templates, &SOURCES).unwrap();
    let zone = TimeZoneName::utc();
    let metrics = FakeMetrics::default();
    let kind = PageKind::Feed(format);
    let values = (found, site, [("menu", None), ("discovery", None)]);
    pages
        .render(&Templates, &metrics, &kind, values, &zone)
        .unwrap()
}

fn document(format: FeedFormat, site: &Value, found: &Value) -> Xml {
    let written = written(format, site, found);
    read(&written).unwrap_or_else(|place| panic!("{place:?}: {written}"))
}

/// The texts of the elements `name` of `space` in the one at `parent`.
fn texts(xml: &Xml, parent: usize, space: &str, name: &str) -> Vec<String> {
    let inside = xml.inside(parent, space, name);
    inside.map(|(_, one)| xml.text(one).unwrap()).collect()
}

fn only<'a>(xml: &'a Xml, parent: usize, space: &'a str, name: &'a str) -> (usize, &'a Element) {
    let mut found = xml.inside(parent, space, name);
    let one = found.next().unwrap_or_else(|| panic!("no {name}"));
    assert!(found.next().is_none(), "{name} twice");
    one
}

#[test]
fn an_rss_feed_has_every_part() {
    let entry = least()
        .into_iter()
        .chain([
            ("body", html("All & <more>")),
            (
                "terms",
                Value::fields([(
                    "topics",
                    Value::list([Value::fields([("name", text("Fish & chips"))])]),
                )]),
            ),
        ])
        .collect();
    let parts = vec![
        (
            "description",
            Value::Html(CleanedHtml::plain("Salt & more")),
        ),
        ("updated", text("2026-01-03T00:00:00Z")),
    ];
    let xml = document(FeedFormat::Rss, &site(), &found(parts, entry));
    assert_eq!(xml.elements[0].attribute("version"), Some("2.0"));
    let (channel, _) = only(&xml, 0, "", "channel");
    let of_channel = |name| texts(&xml, channel, "", name);
    assert_eq!(of_channel("title"), ["Sea & sand – Tom & <Jerry>"]);
    assert_eq!(of_channel("link"), ["https://example.com/sea/"]);
    assert_eq!(of_channel("description"), ["Salt &amp; more"]);
    assert_eq!(of_channel("language"), ["en-GB"]);
    assert_eq!(
        of_channel("lastBuildDate"),
        ["Sat, 03 Jan 2026 00:00:00 +0000"]
    );
    let (_, own) = only(&xml, channel, ATOM, "link");
    assert_eq!(own.attribute("rel"), Some("self"));
    assert_eq!(own.attribute("type"), Some("application/rss+xml"));
    assert_eq!(
        own.attribute("href"),
        Some("https://example.com/sea/feed/?a&b")
    );
    let (item, _) = only(&xml, channel, "", "item");
    let of_item = |space, name| texts(&xml, item, space, name);
    assert_eq!(of_item("", "title"), ["One <b> & two"]);
    assert_eq!(of_item("", "link"), ["https://example.com/one/?a=1&b=2"]);
    assert_eq!(of_item("", "guid"), ["urn:uuid:1"]);
    let (_, guid) = only(&xml, item, "", "guid");
    assert_eq!(guid.attribute("isPermaLink"), Some("false"));
    assert_eq!(of_item("", "pubDate"), ["Fri, 02 Jan 2026 03:04:05 +0000"]);
    assert_eq!(of_item(DC, "creator"), ["ana"]);
    assert_eq!(of_item("", "category"), ["Fish & chips"]);
    assert_eq!(of_item("", "description"), ["<p>In ]]&gt; short</p>"]);
    assert_eq!(
        of_item(CONTENT, "encoded"),
        ["<p>All &amp; &lt;more&gt;</p>"]
    );
}

#[test]
fn an_atom_feed_has_every_part() {
    let entry = least()
        .into_iter()
        .chain([
            ("body", html("All & <more>")),
            ("updated", text("2026-01-05T00:00:00Z")),
            (
                "terms",
                Value::fields([(
                    "topics",
                    Value::list([Value::fields([("name", text("Fish & \"chips\""))])]),
                )]),
            ),
        ])
        .collect();
    let parts = vec![
        (
            "description",
            Value::Html(CleanedHtml::plain("Salt & more")),
        ),
        ("updated", text("2026-01-05T00:00:00Z")),
    ];
    let xml = document(FeedFormat::Atom, &site(), &found(parts, entry));
    let root = &xml.elements[0];
    assert!(root.is(ATOM, "feed"));
    let of_feed = |name| texts(&xml, 0, ATOM, name);
    assert_eq!(of_feed("title"), ["Sea & sand – Tom & <Jerry>"]);
    assert_eq!(of_feed("subtitle"), ["Salt &amp; more"]);
    assert_eq!(of_feed("id"), ["urn:uuid:0"]);
    assert_eq!(of_feed("updated"), ["2026-01-05T00:00:00Z"]);
    let links = |parent| -> Vec<_> {
        let links = xml.inside(parent, ATOM, "link");
        let parts = |link: &Element| {
            ["rel", "type", "href"].map(|name| link.attribute(name).unwrap().to_owned())
        };
        links.map(|(_, link)| parts(link)).collect()
    };
    assert_eq!(
        links(0),
        [
            [
                "self",
                "application/atom+xml",
                "https://example.com/sea/feed/?a&b"
            ],
            ["alternate", "text/html", "https://example.com/sea/"]
        ]
    );
    let (entry, _) = only(&xml, 0, ATOM, "entry");
    let of_entry = |name| texts(&xml, entry, ATOM, name);
    assert_eq!(of_entry("id"), ["urn:uuid:1"]);
    assert_eq!(of_entry("title"), ["One <b> & two"]);
    assert_eq!(of_entry("published"), ["2026-01-02T03:04:05Z"]);
    assert_eq!(of_entry("updated"), ["2026-01-05T00:00:00Z"]);
    assert_eq!(
        links(entry),
        [["alternate", "text/html", "https://example.com/one/?a=1&b=2"]]
    );
    let (author, _) = only(&xml, entry, ATOM, "author");
    assert_eq!(texts(&xml, author, ATOM, "name"), ["ana"]);
    let (_, category) = only(&xml, entry, ATOM, "category");
    assert_eq!(category.attribute("term"), Some("Fish & \"chips\""));
    for (name, expected) in [
        ("summary", "<p>In ]]&gt; short</p>"),
        ("content", "<p>All &amp; &lt;more&gt;</p>"),
    ] {
        assert_eq!(of_entry(name), [expected]);
        let (_, element) = only(&xml, entry, ATOM, name);
        assert_eq!(element.attribute("type"), Some("html"));
    }
}

#[test]
fn a_feed_of_a_site_that_says_little_has_what_its_format_needs() {
    let site = Value::fields([("title", text("Plain"))]);
    let parts = vec![
        ("of", text("site")),
        ("title", text("Plain")),
        ("description", text("Plain")),
    ];
    let found = found(parts, least());
    let rss = document(FeedFormat::Rss, &site, &found);
    let (channel, _) = only(&rss, 0, "", "channel");
    assert_eq!(texts(&rss, channel, "", "title"), ["Plain"]);
    assert_eq!(texts(&rss, channel, "", "description"), ["Plain"]);
    for name in ["language", "lastBuildDate"] {
        assert_eq!(rss.inside(channel, "", name).count(), 0, "{name}");
    }
    let (item, _) = only(&rss, channel, "", "item");
    assert_eq!(rss.inside(item, CONTENT, "encoded").count(), 0);
    let atom = document(FeedFormat::Atom, &site, &found);
    assert_eq!(texts(&atom, 0, ATOM, "title"), ["Plain"]);
    assert_eq!(texts(&atom, 0, ATOM, "updated"), ["1970-01-01T00:00:00Z"]);
    assert_eq!(texts(&atom, 0, ATOM, "subtitle"), ["Plain"]);
    let (entry, _) = only(&atom, 0, ATOM, "entry");
    assert_eq!(
        texts(&atom, entry, ATOM, "updated"),
        ["2026-01-02T03:04:05Z"]
    );
    assert_eq!(atom.inside(entry, ATOM, "content").count(), 0);
}

/// The largest feed that the settings allow stays below the limit of a feed by itself, so that it is
/// always sent.
#[test]
fn the_largest_built_in_feed_is_within_the_limits() {
    let name = text(&"&".repeat(200));
    let terms = Value::list(vec![Value::fields([("name", name.clone())]); 100]);
    let taxonomies = ["a", "b", "c", "d", "e"].map(|taxonomy| (taxonomy, terms.clone()));
    let address = text(&format!("https://example.com/{}", "&".repeat(1_000)));
    let entry = Value::fields([
        ("title", text(&"\"".repeat(200))),
        ("address", address),
        ("identity", text(&"0".repeat(45))),
        ("date", text("2026-01-02T03:04:05Z")),
        ("updated", text("2026-01-02T03:04:05Z")),
        ("author", name.clone()),
        ("summary", html(&"&".repeat(FeedLimits::SUMMARY))),
        ("terms", Value::fields(taxonomies)),
    ]);
    let mut found = found(Vec::new(), Vec::new());
    if let Value::Fields(parts) = &mut found {
        let mut all = parts.as_ref().clone();
        all.insert("items".to_owned(), Value::list(vec![entry; 100]));
        *parts = all.into();
    }
    for format in FeedFormat::ALL {
        let feed = written(format, &site(), &found);
        read(&feed).unwrap();
        let largest = 100 * FeedLimits::ENTRY + 64 * 1_024;
        assert!(feed.len() <= largest, "{format:?}: {}", feed.len());
        assert!(largest + FeedLimits::TEXTS <= FeedLimits::FEED);
    }
}

/// What the budget of texts counts is what the engine writes.
#[test]
fn a_text_is_as_long_in_the_feed_as_it_was_counted() {
    let all: String = (0..0x300).filter_map(char::from_u32).collect();
    for part in [all.as_str(), "\u{fffe}\u{ffff}😀", "<&>\"'\r\n\t", ""] {
        let entry = |title: &str| {
            let title = [("title", text(title))];
            found(Vec::new(), least().into_iter().chain(title).collect())
        };
        let length = |title: &str| written(FeedFormat::Rss, &site(), &entry(title)).len();
        assert_eq!(length(part) - length(""), xml_length(part), "{part:?}");
    }
}

/// The bytes of a feed are the same on every platform and at any time, as `ETag` needs.
#[test]
fn a_feed_of_the_same_content_has_always_the_same_bytes() {
    let site = FeedSite::random(5);
    let moment = *site.moments().last().unwrap();
    let sums = FeedFormat::ALL.map(|format| {
        let feed = domain::feed::Feed {
            of: FeedOf::Posts,
            format,
        };
        let feed = site.feed(&themes(), &feed, moment).unwrap().unwrap();
        let sum = feed.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
            (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        (feed.len(), format!("{sum:016x}"))
    });
    assert_eq!(
        sums,
        [
            (2_324, "5533b523ddbadff2".to_owned()),
            (2_386, "ecda95e1c669cb28".to_owned())
        ]
    );
}
