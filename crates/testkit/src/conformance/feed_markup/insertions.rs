//! What plugins add to feeds: where each addition goes, and that the feed keeps to its rules with it.

use std::collections::BTreeMap;

use application::feeds::{Adding, FeedMarkup, FeedPlaces, FeedRules, Inserted, ItsPage};
use domain::feed::{FeedFormat, FeedLimits};
use domain::proposal::{Decision, Insertion, Proposal};
use domain::theme::PageKind;
use serde_json::{Value as Json, json};

use super::{ATOM, RSS, Setting};
use crate::fakes::written_proposal;

/// The namespace of `dc:creator`.
const DC: &str = "http://purl.org/dc/elements/1.1/";

/// One feed with what is added to it.
struct Case {
    what: &'static str,
    feed: (String, FeedFormat),
    /// Each addition, and what becomes of it.
    added: Vec<(Json, Decision)>,
    /// What stands before which part of the feed afterwards.
    before: Vec<(&'static str, String)>,
}

fn rss(what: &'static str, added: Vec<(Json, Decision)>, before: &[(&'static str, &str)]) -> Case {
    let before = before.iter().map(|(at, text)| (*at, (*text).to_owned()));
    Case {
        what,
        feed: (RSS.to_owned(), FeedFormat::Rss),
        added,
        before: before.collect(),
    }
}

fn atom(what: &'static str, added: Vec<(Json, Decision)>, before: &[(&'static str, &str)]) -> Case {
    Case {
        feed: (ATOM.to_owned(), FeedFormat::Atom),
        ..rss(what, added, before)
    }
}

impl Case {
    /// The same for a feed with `old` replaced by `new`.
    fn with(mut self, old: &str, new: &str) -> Self {
        self.feed.0 = self.feed.0.replacen(old, new, 1);
        self
    }
}

fn element(place: &str, name: &str, text: &str) -> Json {
    json!({"insert": place, "element": name, "text": text})
}

fn attributes(place: &str, name: &str, attributes: &Json) -> Json {
    json!({"insert": place, "element": name, "attributes": attributes})
}

fn html(place: &str, html: &str) -> Json {
    json!({"insert": place, "html": html})
}

fn when(mut json: Json, when: Json) -> Json {
    let when = ("when".to_owned(), when);
    let fields = json
        .as_object_mut()
        .map_or_else(serde_json::Map::new, std::mem::take);
    Json::Object(fields.into_iter().chain([when]).collect())
}

/// The start of the first entry, and the ends of both, as the feeds of the suite have them.
const FIRST: &str = "<item>\n<title>One";
const ENDS: [&str; 2] = [
    "</item>\n<item>\n<guid isPermaLink=\"false\">ID2",
    "</item>\n</channel>",
];
const ATOM_ENDS: [&str; 2] = ["</entry>\n<entry>\n<title>Two", "</entry>\n</feed>"];

fn of_the_feed() -> Vec<Case> {
    use Decision::{Applied, Conflict, NotHere};
    let image = || attributes("feed", "image", &json!({"url": "/i.png"}));
    let hub = || {
        attributes(
            "feed",
            "link",
            &json!({"rel": "hub", "href": "https://a.example/"}),
        )
    };
    let shown = "<image><url>https://example.com/i.png</url><title>A &amp; B</title>\
                 <link>https://example.com/</link></image>";
    vec![
        rss(
            "elements of the feed go before its first entry, in their order",
            vec![
                (element("feed", "category", "a"), Applied),
                (element("feed", "ttl", "5"), Applied),
                (element("feed", "ttl", "6"), Conflict),
                (element("feed", "category", "b"), Applied),
                (hub(), Applied),
            ],
            &[(
                FIRST,
                "<category>a</category><ttl>5</ttl><category>b</category>\
                 <atom:link rel=\"hub\" href=\"https://a.example/\"/>",
            )],
        ),
        rss(
            "the image has a title and a link",
            vec![(image(), Applied)],
            &[(FIRST, shown)],
        ),
        rss("the feed's own image stays", vec![(image(), Conflict)], &[]).with(
            "<!-- first -->",
            "<image><url>https://example.com/o.png</url></image>",
        ),
        rss(
            "elements of a feed without entries go to its end",
            vec![(element("feed", "ttl", "5"), Applied)],
            &[("</channel>", "<ttl>5</ttl>")],
        )
        .with(
            &RSS[RSS.find("<item>").unwrap_or_default()..],
            "</channel></rss>",
        ),
        atom(
            "Atom has names of its own",
            vec![
                (image(), Applied),
                (element("feed", "copyright", "me"), Applied),
                (element("feed", "category", "a"), Applied),
                (element("feed", "ttl", "5"), NotHere),
                (hub(), Applied),
            ],
            &[(
                "<entry>\n<title type",
                "<logo>https://example.com/i.png</logo><rights>me</rights>\
                 <category term=\"a\"/><link rel=\"hub\" href=\"https://a.example/\"/>",
            )],
        ),
        rss(
            "conditions of the feed are about the page that it belongs to",
            vec![
                (
                    when(element("feed", "category", "a"), json!({"kinds": ["home"]})),
                    Applied,
                ),
                (
                    when(element("feed", "category", "b"), json!({"kinds": ["post"]})),
                    NotHere,
                ),
                (
                    when(element("feed", "category", "c"), json!({"path": "/one/"})),
                    NotHere,
                ),
                (
                    when(element("feed", "category", "d"), json!({"format": "atom"})),
                    NotHere,
                ),
            ],
            &[(FIRST, "<category>a</category>")],
        ),
    ]
}

fn of_entries() -> Vec<Case> {
    use Decision::{Applied, Conflict, NotHere};
    let sound = || {
        attributes(
            "entry",
            "enclosure",
            &json!({"url": "/b.mp3", "length": "2", "type": "audio/mpeg"}),
        )
    };
    let creator = || element("entry", "dc:creator", "Ada");
    let declared = format!("<dc:creator xmlns:dc=\"{DC}\">Ada</dc:creator>");
    vec![
        rss(
            "elements of entries go to the end of each",
            vec![
                (element("entry", "category", "a"), Applied),
                (when(element("entry", "category", "b"), json!({"kinds": ["page"]})), Applied),
                (when(element("entry", "category", "c"), json!({"path": "/one/"})), Applied),
                (when(element("entry", "category", "d"), json!({"path": "/three/"})), NotHere),
            ],
            &[
                (ENDS[0], "<category>a</category><category>c</category>"),
                (ENDS[1], "<category>a</category><category>b</category>"),
            ],
        ),
        rss(
            "what is there once stays, entry by entry",
            vec![
                (when(sound(), json!({"kinds": ["post"]})), Conflict),
                (sound(), Applied),
                (sound(), Conflict),
            ],
            &[(
                ENDS[1],
                "<enclosure url=\"https://example.com/b.mp3\" length=\"2\" type=\"audio/mpeg\"/>",
            )],
        ),
        atom(
            "another link of Atom is no enclosure",
            vec![(sound(), Applied), (sound(), Conflict)],
            &[(
                ATOM_ENDS[1],
                "<link rel=\"enclosure\" href=\"https://example.com/b.mp3\" length=\"2\" type=\"audio/mpeg\"/>",
            ), (
                ATOM_ENDS[0],
                "<link rel=\"enclosure\" href=\"https://example.com/b.mp3\" length=\"2\" type=\"audio/mpeg\"/>",
            )],
        )
        .with(
            "<author><name>Bo",
            "<link href=\"https://example.com/two/\"/><author><name>Bo",
        ),
        rss(
            "a prefix that is not declared is declared",
            vec![(creator(), Applied)],
            &[(ENDS[0], &declared), (ENDS[1], &declared)],
        ),
        rss(
            "a prefix that stands for something else is declared",
            vec![(creator(), Applied)],
            &[(ENDS[0], &declared), (ENDS[1], &declared)],
        )
        .with("xmlns:x=", "xmlns:dc=\"https://dc.example/\" xmlns:x="),
        rss(
            "a prefix is used where an entry declares it",
            vec![(creator(), Applied)],
            &[(ENDS[0], "<dc:creator>Ada</dc:creator>"), (ENDS[1], &declared)],
        )
        .with("<item>", &format!("<item xmlns:dc=\"{DC}\">")),
        atom(
            "an element of Atom says so where nothing else does",
            vec![(element("entry", "category", "a"), Applied)],
            &[(
                "</a:entry></a:feed>",
                "<category xmlns=\"http://www.w3.org/2005/Atom\" term=\"a\"/>",
            )],
        )
        .with(
            ATOM,
            "<a:feed xmlns:a=\"http://www.w3.org/2005/Atom\"><a:title>A</a:title><a:id>ID0</a:id>\
             <a:updated>2026-12-20T08:00:00Z</a:updated><a:author><a:name>Ada</a:name></a:author>\
             <a:entry><a:title>One</a:title><a:id>ID1</a:id>\
             <a:updated>2026-12-20T08:00:00Z</a:updated></a:entry></a:feed>",
        ),
    ]
}

fn of_texts() -> Vec<Case> {
    use Decision::{Applied, NoPlace, NotHere};
    let start = |text| html("entry-text-start", text);
    let end = |text| html("entry-text-end", text);
    let none = || vec![(start("<p>a</p>"), NoPlace), (end("<p>a</p>"), NoPlace)];
    let link = |page| {
        format!(
            "&lt;p&gt;&lt;a href=&quot;https://example.com/x/&quot;&gt;a&lt;/a&gt;\
             &lt;a href=&quot;https://example.com/{page}/#n&quot;&gt;b&lt;/a&gt;&lt;/p&gt;"
        )
    };
    let (one, two) = (link("one"), link("two"));
    let links = "<p><a href=\"/x/\">a</a><a href=\"#n\">b</a></p>";
    let whole = "<![CDATA[<p>Whole";
    let page = json!({"kinds": ["page"]});
    vec![
        rss(
            "the whole text comes before the summary, and addresses are whole",
            vec![
                (start(links), Applied),
                (start("<p>c</p>"), Applied),
                (end("<p>d</p>"), Applied),
                (when(end("<p>e</p>"), page.clone()), Applied),
            ],
            &[
                (whole, &format!("{one}&lt;p&gt;c&lt;/p&gt;")),
                ("</content:encoded>", "&lt;p&gt;d&lt;/p&gt;"),
                ("Two</description>", &format!("{two}&lt;p&gt;c&lt;/p&gt;")),
                (
                    "</description>\n</item>\n</channel>",
                    "&lt;p&gt;d&lt;/p&gt;&lt;p&gt;e&lt;/p&gt;",
                ),
            ],
        ),
        atom(
            "only a text of Atom that is HTML gets any",
            vec![
                (start("<b>a</b>"), Applied),
                (when(end("<b>a</b>"), page.clone()), NoPlace),
            ],
            &[("&lt;p&gt;One&lt;/p&gt;</content>", "&lt;b&gt;a&lt;/b&gt;")],
        ),
        atom(
            "without a whole text, the summary gets it",
            vec![(end("<b>a</b>"), Applied)],
            &[("</summary>", "&lt;b&gt;a&lt;/b&gt;")],
        )
        .with(
            "<content type=\"html\">&lt;p&gt;One&lt;/p&gt;</content>",
            "",
        )
        .with(
            "<summary type=\"text\">",
            "<summary a='\">\"' type=\"html\">",
        ),
        rss(
            "a text without an end tag has no place",
            none()
                .into_iter()
                .map(|(one, gave)| (when(one, page.clone()), gave))
                .collect(),
            &[],
        )
        .with(
            "<description>Two</description>",
            "<title>Two</title><description/>",
        ),
        rss(
            "an entry without a text has no place",
            none()
                .into_iter()
                .map(|(one, gave)| (when(one, page.clone()), gave))
                .collect(),
            &[],
        )
        .with("<description>Two</description>", "<title>Two</title>"),
        rss(
            "an empty text gets it",
            vec![(when(start("<p>a</p>"), page.clone()), Applied)],
            &[(
                "</description>\n</item>\n</channel>",
                "&lt;p&gt;a&lt;/p&gt;",
            )],
        )
        .with(
            "<description>Two</description>",
            "<description></description>",
        ),
        rss(
            "nothing is for an entry elsewhere, and nothing for pages is for a feed",
            vec![
                (when(start("<p>a</p>"), json!({"path": "/three/"})), NotHere),
                (html("body-end", "<p>a</p>"), NotHere),
            ],
            &[],
        ),
    ]
}

/// The limits of all copies together, and of the feed.
fn of_sizes() -> Vec<Case> {
    use Decision::{Applied, TooLarge};
    let large = html("entry-text-end", &"a".repeat(13_000));
    let small = element("feed", "ttl", "5");
    let long = "a".repeat(13_000 * 5);
    let full = |added| {
        let length = RSS.len() + 200;
        rss("a feed that is almost as large as one can be", added, &[]).with(
            "<!-- first -->",
            &format!("<!--{}-->", " ".repeat(FeedLimits::FEED - length)),
        )
    };
    vec![
        rss(
            "every copy counts",
            vec![
                (large.clone(), Applied),
                (large.clone(), Applied),
                (large.clone(), Applied),
                (large.clone(), Applied),
                (large.clone(), Applied),
                (large.clone(), TooLarge),
                (element("entry", "dc:rights", &"\"".repeat(2_700)), TooLarge),
                (small, Applied),
            ],
            &[
                (FIRST, "<ttl>5</ttl>"),
                ("</content:encoded>", &long),
                ("</description>\n</item>\n</channel>", &long),
            ],
        ),
        full(vec![
            (large, TooLarge),
            (element("feed", "dc:rights", &"a".repeat(1_000)), TooLarge),
            (element("entry", "dc:rights", &"a".repeat(1_000)), TooLarge),
        ]),
    ]
}

/// Checks each addition.
pub(super) fn checks<F: FeedMarkup>(markup: &F, setting: &Setting) -> Vec<(bool, String)> {
    let nothing = ["", "<rss", "<rss/>", "<a>b</a>"]
        .iter()
        .all(|text| markup.feed_places(text, FeedFormat::Rss) == FeedPlaces::default());
    let others = [json!({"status": 410}), json!({"insert": "feed"})];
    let only = others.iter().all(|json| insertion(json).is_none());
    let cases = [of_the_feed(), of_entries(), of_texts(), of_sizes()];
    let cases = cases.into_iter().flatten();
    cases
        .map(|case| holds(markup, setting, &case))
        .chain([(nothing, "what is no feed has no places".to_owned())])
        .chain([(only, "only insertions are inserted".to_owned())])
        .collect()
}

/// The insertion that `json` proposes, if it is one.
fn insertion(json: &Json) -> Option<Insertion> {
    match written_proposal(&json.to_string(), "/")? {
        Proposal::Insertion(one) => Some(one),
        _ => None,
    }
}

fn holds<F: FeedMarkup>(markup: &F, setting: &Setting, case: &Case) -> (bool, String) {
    let (feed, format) = (setting.written(&case.feed.0), case.feed.1);
    let added = case.added.iter();
    let insertions: Vec<_> = added.filter_map(|(json, _)| insertion(json)).collect();
    let page = |kind, path: &str| ItsPage {
        kind: Some(kind),
        address: format!("https://example.com{path}"),
    };
    let [one, two] = &setting.entries;
    let entries = BTreeMap::from([
        (one.as_str().to_owned(), page(PageKind::Post, "/one/")),
        (two.as_str().to_owned(), page(PageKind::Page, "/two/")),
    ]);
    let adding = Adding {
        format,
        origin: "https://example.com",
        page: &page(PageKind::Home, "/"),
        entries: &entries,
        places: None,
    };
    let wanted: Vec<_> = insertions.iter().collect();
    let gave = markup.insert(&feed, &adding, &wanted);
    let Inserted {
        text,
        decisions,
        rest,
        texts,
    } = &gave;
    let mut expected = feed.clone();
    for (at, added) in &case.before {
        let at = setting.written(at);
        expected = expected.replacen(&at, &format!("{added}{at}"), 1);
    }
    let mut given = setting.given.clone();
    for text in texts {
        given.give_text(&text.as_str().into());
    }
    let rules = FeedRules {
        format,
        given: &given,
        permitted: &setting.permitted,
    };
    // What is checked in service, and the whole, which must be as good.
    let kept = markup.check_rest(rest, &rules);
    let same = kept.is_ok() == markup.check(rest.clone(), &rules).is_ok();
    let whole = markup.check(text.clone(), &rules);
    let before = FeedRules {
        given: &setting.given,
        ..rules
    };
    // The places that the check found are as good as those found by themselves.
    let checked = markup.check(feed.clone(), &before);
    let known = checked.is_ok_and(|checked| {
        let known = Adding {
            places: Some(checked.places()),
            ..adding
        };
        markup.insert(&feed, &known, &wanted) == gave
    });
    let decided = decisions.iter().eq(case.added.iter().map(|(_, one)| one));
    let again = markup.insert(&feed, &adding, &wanted) == gave;
    let good = insertions.len() == case.added.len() && again && decided;
    let shown = text.get(..4_000).unwrap_or(text);
    (
        good && known && same && *text == expected && kept.is_ok() && whole.is_ok(),
        format!(
            "{}: gave {decisions:?}, {kept:?}, {whole:?}, {known}, {shown}",
            case.what
        ),
    )
}
