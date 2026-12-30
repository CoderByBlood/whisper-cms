//! Random feeds of themes, most of them damaged, with random additions of plugins: what is sent of them is read
//! by a second reader of XML and by a parser of HTML as browsers have it (specs/031-feeds SC-009).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::{BTreeMap, BTreeSet};

use adapter_markup::Insertions;
use application::feeds::{
    Adding, CheckedFeed, FeedFault, FeedMarkup as _, FeedRule, FeedRules, Given, ItsPage,
};
use application::proposals::InsertionMarkup as _;
use domain::address::Address;
use domain::configuration::BaseAddress;
use domain::feed::{ELEMENTS, FeedFormat, Identity, escape_xml};
use domain::html::PermittedHtml;
use domain::proposal::{Decision, Insertion, Proposal, ProposalRules};
use domain::theme::PageKind;
use serde_json::{Map, Value, json};
use testkit::random_answers::{below, one};
use testkit::random_templates::HOSTILE;
use testkit::xml::{Element, Xml};

use testkit::tree::{self, Part};

const ATOM: &str = "http://www.w3.org/2005/Atom";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

/// Texts that feeds may have.
const GOOD: [&str; 6] = [
    "<p>Words &amp; more</p>",
    "Words",
    "<a href=\"https://example.com/b/\">b</a>",
    "<img src=\"https://example.com/c.png\" alt=\"c\">",
    "<ul><li>d</ul>",
    "a < b & c",
];

/// Texts that they may not have, besides those of `HOSTILE`.
const BAD: [&str; 6] = [
    "<p onclick=\"x\">a</p>",
    "<iframe src=\"https://evil.example/\"></iframe>",
    "<a href=\"/b/\">not whole</a>",
    "<svg><script>x</script></svg>",
    "<style>*{display:none}</style>",
    "]]><script>x</script>",
];

/// Markup that is put somewhere into a feed.
const MARKUP: [&str; 14] = [
    "<script>x</script>",
    "<x:script xmlns:x=\"http://www.w3.org/1999/xhtml\">x</x:script>",
    "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    "<!-- c -->",
    "<?xml-stylesheet href=\"/a.xsl\"?>",
    "<!DOCTYPE rss [<!ENTITY a \"b\">]>",
    "&a;",
    "<![CDATA[",
    "]]>",
    "<item>",
    "</item>",
    "<entry xmlns=\"http://www.w3.org/2005/Atom\"/>",
    "<own:a xmlns:own=\"https://own.example/\">b</own:a>",
    "\u{fffe}",
];

/// Values for the text and the attributes of elements.
const VALUES: [&str; 14] = [
    "https://example.com/a.png",
    "/a.mp3",
    "5",
    "audio/mpeg",
    "true",
    "yes",
    "no",
    "daily",
    "serial",
    "Leisure",
    "en",
    "guest",
    "related",
    "1:02:03",
];

/// A long text that WhisperCMS gave, which its check knows again.
fn long() -> String {
    "<p title=\"a\">It's <b>4 > 3</b> &amp; so on</p>\n".repeat(8)
}

/// What was found of all the feeds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Found {
    /// The feeds of themes that keep to the rules.
    pub good: usize,
    /// Those that do not.
    pub refused: usize,
    /// The additions that were applied.
    pub applied: usize,
    /// The entries of the feeds that are sent.
    pub entries: usize,
}

impl Found {
    /// Both together.
    pub const fn and(self, other: Self) -> Self {
        Self {
            good: self.good + other.good,
            refused: self.refused + other.refused,
            applied: self.applied + other.applied,
            entries: self.entries + other.entries,
        }
    }
}

/// A site with pages that a feed can have entries of.
struct Pages {
    base: BaseAddress,
    permitted: PermittedHtml,
    given: Given,
    /// The pages of the entries, by their identities.
    entries: BTreeMap<String, ItsPage>,
}

impl Pages {
    fn new() -> Self {
        let base = BaseAddress::parse("https://example.com/").unwrap();
        let mut given = Given::new(Identity::of_address(&base, &Address::home()));
        given.give_text(&long().into());
        let mut entries = BTreeMap::new();
        for (path, kind) in [
            ("a", PageKind::Post),
            ("b", PageKind::Page),
            ("c", PageKind::Post),
        ] {
            let identity = Identity::of_address(&base, &Address::new([path]).unwrap());
            let address = format!("https://example.com/{path}/");
            let page = ItsPage {
                kind: Some(kind),
                address,
            };
            entries.insert(identity.as_str().to_owned(), page);
            given.give_entry(identity);
        }
        Self {
            base,
            permitted: PermittedHtml::built_in(),
            given,
            entries,
        }
    }
}

/// A text of a feed: a bad one about once in `rare` times.
fn text(state: &mut u64, rare: usize) -> String {
    let long = long();
    let text = match below(state, 2 * rare) {
        0 => one(state, &HOSTILE),
        1 => one(state, &BAD),
        2..12 => &long,
        _ => one(state, &GOOD),
    };
    if below(state, 4) == 0 && !text.contains("]]>") {
        format!("<![CDATA[{text}]]>")
    } else {
        escape_xml(text)
    }
}

/// A feed as a theme makes one of `pages`, with a mistake now and then.
fn feed(state: &mut u64, pages: &Pages, format: FeedFormat) -> String {
    let known: Vec<&str> = pages.entries.keys().map(String::as_str).collect();
    let first = below(state, known.len());
    let entries = (0..below(state, 4)).map(|number| {
        let identity = match below(state, 40) {
            0 => "urn:uuid:00000000-0000-0000-0000-000000000000",
            1 => known.first().unwrap(),
            _ => known.get((first + number) % known.len()).unwrap(),
        };
        let (title, body) = (text(state, 40), text(state, 20));
        match format {
            FeedFormat::Rss => format!(
                "<item><title>{title}</title><guid isPermaLink=\"false\">{identity}</guid>\
                 <description>{body}</description><content:encoded>{body}</content:encoded></item>\n"
            ),
            FeedFormat::Atom => format!(
                "<entry><title type=\"html\">{title}</title><id>{identity}</id>\
                 <updated>2026-01-02T03:04:05Z</updated><content type=\"html\">{body}</content></entry>\n"
            ),
        }
    });
    let entries: String = entries.collect();
    let whole = match format {
        FeedFormat::Rss => format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss version=\"2.0\" xmlns:content=\"{CONTENT}\">\
             <channel><title>T</title><link>https://example.com/</link><description>D</description>\n\
             {entries}</channel></rss>"
        ),
        FeedFormat::Atom => format!(
            "<feed xmlns=\"{ATOM}\"><title>T</title><id>{}</id><updated>2026-01-02T03:04:05Z</updated>\
             <author><name>Ana</name></author>\n{entries}</feed>",
            pages.given.feed()
        ),
    };
    damaged(state, whole)
}

/// `text`, damaged in some place about once in three times.
fn damaged(state: &mut u64, mut text: String) -> String {
    let mut place = |text: &str| {
        let at = below(state, text.len() + 1);
        (0..=at)
            .rev()
            .find(|at| text.is_char_boundary(*at))
            .unwrap()
    };
    let (one_place, other) = (place(&text), place(&text));
    let (start, end) = (one_place.min(other), one_place.max(other));
    match below(state, 12) {
        0 => {
            let removed = text.get(start..end).unwrap().chars().take(9);
            let end = start + removed.map(char::len_utf8).sum::<usize>();
            text.replace_range(start..end, "");
        }
        1 => text.insert_str(start, one(state, &MARKUP)),
        2 => {
            let part = text.get(start..end).unwrap().to_owned();
            text.insert_str(end, &part);
        }
        3 => {
            // Between two elements, where more of it stays XML.
            let at = text
                .match_indices("><")
                .map(|(at, _)| at + 1)
                .collect::<Vec<_>>();
            let at = at.get(below(state, at.len())).copied().unwrap_or_default();
            text.insert_str(at, one(state, &MARKUP));
        }
        _ => {}
    }
    text
}

/// A value for what an element calls `name`.
fn value(state: &mut u64, name: &str) -> String {
    let value = match (below(state, 12), name) {
        (0, _) => one(state, &HOSTILE),
        (1 | 2, _) => one(state, &VALUES),
        (_, "url" | "href" | "img" | "uri") => one(state, &["/a.mp3", "https://example.com/a.png"]),
        (_, "type") => "audio/mpeg",
        (_, "rel") => "related",
        (_, "length" | "width" | "height") => "5",
        _ => one(state, &VALUES),
    };
    value.to_owned()
}

/// The JSON of what a plugin proposes to add to a feed.
fn addition(state: &mut u64) -> Value {
    let mut all = Map::new();
    if below(state, 3) == 0 {
        let place = one(state, &["entry-text-start", "entry-text-end", "feed"]);
        let html = one(state, &GOOD).to_owned()
            + if below(state, 3) == 0 {
                one(state, &BAD)
            } else {
                ""
            };
        all.insert("insert".to_owned(), json!(place));
        all.insert("html".to_owned(), json!(html));
    } else {
        let rule = ELEMENTS.get(below(state, ELEMENTS.len())).unwrap();
        let place = one(state, &["feed", "entry"]);
        all.insert("insert".to_owned(), json!(place));
        all.insert("element".to_owned(), json!(rule.name));
        let attributes = rule.attributes.iter();
        let attributes: Map<String, Value> = attributes
            .map(|one| (one.name.to_owned(), json!(value(state, one.name))))
            .collect();
        if attributes.is_empty() || below(state, 4) == 0 {
            all.insert("text".to_owned(), json!(value(state, "")));
        }
        if !attributes.is_empty() {
            all.insert("attributes".to_owned(), json!(attributes));
        }
    }
    let when = [
        json!({"format": "rss"}),
        json!({"kinds": ["post"]}),
        json!({"path": "/b/"}),
    ];
    if let Some(when) = when.get(below(state, 9)) {
        all.insert("when".to_owned(), when.clone());
    }
    Value::Object(all)
}

/// What the host takes of `count` random additions, each read as it is when a plugin makes it.
fn additions(state: &mut u64, pages: &Pages, count: usize) -> Vec<Insertion> {
    let rules = ProposalRules {
        base: &pages.base,
        path: "/feed/",
        made: false,
    };
    let clean = |html: &str| Insertions.snippet(html, &pages.permitted);
    let all = (0..count).filter_map(|_| {
        let json = addition(state).to_string();
        match Proposal::parse(json.as_bytes(), &rules, clean) {
            Ok(Proposal::Insertion(one)) => Some(one),
            _ => None,
        }
    });
    all.collect()
}

/// Why `part` of a text may not be in a feed.
fn problem(part: &Part) -> Option<String> {
    let Part::Element(_, attributes, parts) = part else {
        return None;
    };
    let never = [
        "script", "style", "iframe", "object", "embed", "form", "svg", "math", "base", "link",
        "meta", "template",
    ];
    if never.contains(&part.name()) {
        return Some(format!("the element {}", part.name()));
    }
    let bad = attributes.iter().find(|(name, value)| {
        let whole = ["https://", "http://", "mailto:"];
        let leads = name == "href" || name == "src";
        name.starts_with("on") || (leads && !whole.iter().any(|start| value.starts_with(start)))
    });
    let bad = bad.map(|(name, value)| format!("{name}={value:?}"));
    bad.or_else(|| parts.iter().find_map(problem))
}

/// Whether readers take the text of `element` for HTML.
fn is_html(element: &Element, format: FeedFormat) -> bool {
    match format {
        FeedFormat::Rss => element.is("", "description") || element.is(CONTENT, "encoded"),
        FeedFormat::Atom => element.attribute("type") == Some("html"),
    }
}

/// Checks `sent`, a feed that visitors get, without the code that made it, and gives its entries.
fn is_valid(sent: &str, format: FeedFormat, pages: &Pages) -> Result<usize, String> {
    let xml: Xml = testkit::xml::read(sent).map_err(|at| format!("no XML at {at:?}"))?;
    if xml.instruction.is_some() {
        return Err("an instruction".to_owned());
    }
    let foreign = |element: &&Element| {
        let (space, name) = (element.name.0.as_str(), element.name.1.as_str());
        name.eq_ignore_ascii_case("script")
            || space.starts_with("http://www.w3.org/1999/xhtml")
            || space.starts_with("http://www.w3.org/2000/svg")
            || space.starts_with("http://www.w3.org/1998/Math")
    };
    if let Some(element) = xml.elements.iter().find(foreign) {
        return Err(format!("the element {:?}", element.name));
    }
    for element in xml.elements.iter().filter(|one| is_html(one, format)) {
        let text = xml.text(element).ok_or("elements in a text")?;
        let body = tree::read(&text);
        if let Some(problem) = tree::element(&body, "body").and_then(problem) {
            return Err(format!("{problem} in {text}"));
        }
    }
    let (space, root, entry, identity) = match format {
        FeedFormat::Rss => ("", "rss", "item", "guid"),
        FeedFormat::Atom => (ATOM, "feed", "entry", "id"),
    };
    if !xml.elements.first().is_some_and(|one| one.is(space, root)) {
        return Err("another root".to_owned());
    }
    let mut seen = BTreeSet::new();
    let entries = (0..)
        .zip(&xml.elements)
        .filter(|(_, one)| one.is(space, entry));
    for (at, _) in entries {
        let own: Vec<_> = xml.inside(at, space, identity).collect();
        let [(_, own)] = own.as_slice() else {
            return Err("not one identity".to_owned());
        };
        let own = xml.text(own).ok_or("elements in an identity")?;
        if !pages.entries.contains_key(&own) || !seen.insert(own.clone()) {
            return Err(format!("the identity {own}"));
        }
    }
    Ok(seen.len())
}

/// Makes the feeds `first` to `last`, as a theme does, adds what plugins propose, and checks what is sent.
pub fn check(first: u64, last: u64) -> Found {
    let pages = Pages::new();
    let own = ItsPage {
        kind: None,
        address: "https://example.com/".to_owned(),
    };
    let mut found = Found::default();
    for seed in first..last {
        let state = &mut { seed };
        let format = if below(state, 2) == 0 {
            FeedFormat::Rss
        } else {
            FeedFormat::Atom
        };
        let made = feed(state, &pages, format);
        let rules = FeedRules {
            format,
            given: &pages.given,
            permitted: &pages.permitted,
        };
        let checked = Insertions.check(made.clone(), &rules);
        // With a comment at its end, a feed is read as a whole, which must find the same.
        let whole = Insertions.check(made.clone() + "<!-- -->", &rules);
        let found_in = |checked: &Result<CheckedFeed, FeedFault>| {
            let checked = checked.as_ref();
            checked
                .map(|one| (one.entries().to_vec(), one.places().clone()))
                .map_err(|fault| *fault)
        };
        assert_eq!(
            found_in(&checked).ok(),
            found_in(&whole).ok(),
            "{seed}: {made}"
        );
        // Who needs nothing else about it learns the same.
        let alone = Insertions.check_rest(&made, &rules);
        assert_eq!(
            alone.err(),
            checked.as_ref().err().copied(),
            "{seed}: {made}"
        );
        let Ok(checked) = checked else {
            found.refused += 1;
            continue;
        };
        found.good += 1;
        let places = checked.places().clone();
        let made = checked.into_text();
        let adding = Adding {
            format,
            origin: "https://example.com",
            page: &own,
            entries: &pages.entries,
            places: Some(&places),
        };
        let insertions = additions(state, &pages, 6);
        let insertions: Vec<_> = insertions.iter().collect();
        let added = Insertions.insert(&made, &adding, &insertions);
        let count = |all: &[Decision]| all.iter().filter(|one| **one == Decision::Applied).count();
        let unknown = Adding {
            places: None,
            ..adding
        };
        let again = Insertions.insert(&made, &unknown, &insertions);
        assert_eq!(again, added, "{seed}: other places: {made}");
        // As `application` does: with the additions if the feed still keeps to its rules, else without.
        let mut given = pages.given.clone();
        for text in added.texts {
            given.give_text(&text.into());
        }
        let rules = FeedRules {
            given: &given,
            ..rules
        };
        // Only the rest is checked in service: the whole must be as good.
        let kept = Insertions.check_rest(&added.rest, &rules);
        let whole = Insertions.check(added.text.clone(), &rules).map(drop);
        for checked in [kept, whole] {
            checked.unwrap_or_else(|fault| panic!("{seed}: {fault}: {made}\n{insertions:?}"));
        }
        let sent = added.text;
        found.applied += count(&added.decisions);
        for text in [made.as_str(), sent.as_str()] {
            let entries = is_valid(text, format, &pages);
            found.entries += entries.unwrap_or_else(|problem| panic!("{seed}: {problem}: {text}"));
        }
    }
    found
}

#[test]
fn whatever_themes_and_plugins_make_only_valid_harmless_feeds_are_sent() {
    let found = check(0, 1_000);
    assert!(
        found.good > 400 && found.refused > 200 && found.applied > 400 && found.entries > 1_000,
        "{found:?}"
    );
}

/// Texts that are left out when a feed is read are found again only as templates write them, and in any other way
/// they are read.
#[test]
fn a_long_text_that_was_given_is_good_however_it_is_written() {
    let pages = Pages::new();
    let (long, escaped) = (long(), escape_xml(&long()));
    let written = [
        escaped.clone(),
        escaped.replace("&gt;", ">"),
        escaped.replace("&lt;", "&#60;"),
        escaped.replace('\n', "\r\n"),
        format!("<![CDATA[{long}]]>"),
    ];
    for body in &written {
        let feed = format!(
            "<feed xmlns=\"{ATOM}\"><title>T</title><id>{}</id><updated>2026-01-02T03:04:05Z</updated>\
             <author><name>Ana</name></author><rights type=\"html\">{body}</rights>\
             <subtitle type=\"html\">{body}</subtitle>\
             <entry><title>No text</title><id>{}</id><updated>2026-01-02T03:04:05Z</updated></entry></feed>",
            pages.given.feed(),
            pages.entries.keys().next().unwrap()
        );
        let summary = feed.replace("subtitle", "summary");
        let rules = FeedRules {
            format: FeedFormat::Atom,
            given: &pages.given,
            permitted: &pages.permitted,
        };
        for feed in [feed, summary.clone()] {
            let checked = Insertions.check(feed.clone(), &rules);
            // With a comment at its end, it is read as a whole.
            let whole = Insertions.check(feed.clone() + "<!-- -->", &rules);
            let places =
                |checked: Result<CheckedFeed, FeedFault>| checked.unwrap().places().clone();
            assert_eq!(places(checked), places(whole), "{feed}");
        }
        // The same with what no text of XML may have, whether the text with it was given or not.
        for wrong in ["&nope;", "]]>"] {
            let mut given = pages.given.clone();
            given.give_text(&(long.clone() + "]]>").into());
            let rules = FeedRules {
                given: &given,
                ..rules
            };
            // Only the last text may be left out.
            let feed = summary.replace(
                &format!("{body}</summary>"),
                &format!("{escaped}{wrong}</summary>"),
            );
            let checked = Insertions.check(feed.clone(), &rules);
            assert_eq!(checked.unwrap_err().rule, FeedRule::Xml, "{feed}");
        }
    }
}
