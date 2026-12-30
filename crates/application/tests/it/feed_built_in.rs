//! What the built-in templates get to make a feed of (specs/031-feeds research R5, R7, R8, and R10).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::fmt::Write as _;
use std::sync::atomic::Ordering;
use std::time::Duration;

use application::places::Places as _;
use application::serving::{Answer, AnswerError};
use application::themes::{BuiltInPages, SitePage};
use domain::configuration::{FeedEntries, FeedSettings, FeedText};
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::feed::{FeedFormat, FeedLimits, FeedOf, Identity, xml_length};
use domain::template::{RenderReason, TemplateName, Value};
use domain::theme::PageKind;
use testkit::fakes::FakePlaces;
use testkit::fakes::FakeTemplates;

use crate::history::SITE;
use crate::nth::Nth;
use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{now, post, site, site_at, site_with};
use std::sync::Arc;

/// The answer to a request for `path`, which is a built-in feed.
fn feed(served: &Served, path: &str) -> SitePage {
    match ask(served, path, now()) {
        Ok(Answer::Page(page)) => page,
        other => panic!("{path}: {other:?}"),
    }
}

/// What the template of the feed at `path` got: `site` and `found`.
fn given(served: &Served, path: &str) -> (Value, Value) {
    let page = feed(served, path);
    assert_eq!((page.status, page.route.as_deref()), (200, None));
    let (template, context) = served.themes.engine.rendered().pop().unwrap();
    assert!(template.as_str().starts_with("feed."), "{template}");
    let part = |name| context.part(name).unwrap().clone();
    (part("site"), part("found"))
}

/// The text at `path`, names with points between them, in `value`; empty if there is none.
fn at(value: &Value, path: &str) -> String {
    let found = path
        .split('.')
        .try_fold(value, |value, name| value.part(name));
    match found {
        Some(Value::Text(text)) => text.to_string(),
        Some(Value::Html(html)) => html.as_str().to_owned(),
        None => String::new(),
        other => format!("{other:?}"),
    }
}

/// The parts of the list `name` in `value`.
fn list(value: &Value, name: &str) -> Vec<Value> {
    match value.part(name) {
        Some(Value::List(all)) => all.to_vec(),
        _ => Vec::new(),
    }
}

/// `served`, whose feeds have at most `entries` with `text`.
fn feeding(mut served: Served, entries: u64, text: FeedText) -> Served {
    let entries = FeedEntries::new(entries).unwrap();
    served.site = served.site.with_feeds(FeedSettings { entries, text });
    served
}

const BODY: &str = "Hello & welcome\n[About](/about/)\n![A cat](/media/cat.png)\n[Up](#top)\n";

#[test]
fn a_feed_of_the_site_has_its_newest_posts_with_whole_addresses() {
    let cat = "featured_image = { file = \"2026/cat.png\", decorative = true }";
    let served = site_at(
        "https://example.com/blog/",
        &[
            ("content/posts/one.md", &post("One <1>", 2, cat, BODY)),
            (
                "content/posts/two.md",
                &post(
                    "Two",
                    3,
                    "updated = 2026-02-01T00:00:00Z\nexcerpt = \"Short & sweet\"",
                    "x\n",
                ),
            ),
            ("content/pages/about.md", &post("About", 4, "", "x\n")),
            ("media/2026/cat.png", "picture"),
        ],
    );
    let (about, found) = given(&served, "/blog/feed/");
    let at = |path: &str| at(&found, path);
    assert_eq!(at("kind"), "feed");
    assert_eq!(at("format"), "rss");
    assert_eq!(at("of"), "site");
    assert_eq!(at("title"), served.site.title().as_str());
    assert_eq!(at("address"), "https://example.com/blog/");
    assert_eq!(at("self"), "https://example.com/blog/feed/");
    assert_eq!(at("feeds.rss"), "https://example.com/blog/feed/");
    assert_eq!(at("feeds.atom"), "https://example.com/blog/feed/atom/");
    assert_eq!(at("updated"), "2026-02-01T00:00:00Z");
    let base = served.site.base_address();
    assert_eq!(
        at("identity"),
        Identity::of_feed(base, &FeedOf::Posts).as_str()
    );
    assert_eq!(
        crate::feed_built_in::at(&about, "home"),
        "https://example.com/blog/"
    );
    let items = list(&found, "items");
    let titles: Vec<_> = items.iter().map(|item| self::at(item, "title")).collect();
    assert_eq!(titles, ["Two", "One <1>"]);
    let [two, one] = <[Value; 2]>::try_from(items).unwrap();
    let at = self::at;
    assert_eq!(at(&two, "summary"), "<p>Short &amp; sweet</p>");
    let id = ContentId::new(ContentKind::Post, ContentPath::new("one").unwrap());
    assert_eq!(at(&one, "identity"), Identity::of_item(base, &id).as_str());
    let own = at(&one, "address");
    assert!(own.starts_with("https://example.com/blog/"), "{own}");
    let body = at(&one, "body");
    for part in [
        "Hello &amp; welcome",
        "href=\"https://example.com/",
        "src=\"https://example.com/",
        &format!("href=\"{own}#top\""),
    ] {
        assert!(body.contains(part), "{part} is not in {body}");
    }
    // Without an excerpt, its first words are the summary.
    let summary = at(&one, "summary");
    assert!(summary.starts_with("<p>Hello &amp; welcome"), "{summary}");
    // Only what the templates show.
    assert_eq!(one.part("image"), None);
    assert_eq!(at(&one, "date"), "2026-01-02T00:00:00Z");
    assert_eq!(one.part("fields"), None);
    // The other format has the same.
    let atom = given(&served, "/blog/feed/atom/").1;
    assert_eq!(at(&atom, "format"), "atom");
    assert_eq!(atom.part("items"), found.part("items"));
    assert_eq!(atom.part("identity"), found.part("identity"));
}

#[test]
fn a_feed_without_entries_is_whole_and_every_page_names_it() {
    let served = site(&[("content/pages/about.md", &post("About", 4, "", "x\n"))]);
    let (about, found) = given(&served, "/feed/");
    assert_eq!(found.part("updated"), None);
    assert_eq!(list(&found, "items"), []);
    let host = "https://example.com";
    assert_eq!(at(&about, "feeds.rss"), format!("{host}/feed/"));
    let with_a_post = site(&[("content/posts/a.md", &post("A", 4, "", "x\n"))]);
    ask(&with_a_post, "/nothing/", now()).unwrap();
    let (_, context) = with_a_post.themes.engine.rendered().pop().unwrap();
    // Pages have addresses of the site, as always.
    assert_eq!(at(&context, "site.feeds.rss"), "/feed/");
    assert_eq!(at(&context, "site.feeds.atom"), "/feed/atom/");
    assert_eq!(at(&context, "site.home"), "/");
}

#[test]
fn what_a_feed_lists_is_told_with_its_name() {
    let files = [
        (
            "content/taxonomies/topics.toml",
            "[[terms]]\npath = \"sea\"\nname = \"The sea\"\ndescription = \"Salt & more\"\n",
        ),
        (
            "content/posts/a.md",
            &post("A", 2, "topics = [\"sea\"]", "x\n"),
        ),
        ("content/recipes/soup.md", &post("Soup", 3, "", "x\n")),
    ];
    let served = site(&files);
    let sea = given(&served, "/topics/sea/feed/").1;
    let parts = |found: &Value, names: [&str; 5]| names.map(|name| at(found, name));
    let names = ["of", "title", "description", "address", "self"];
    let host = "https://example.com";
    assert_eq!(
        parts(&sea, names),
        [
            "term",
            "The sea",
            "Salt &amp; more",
            &format!("{host}/topics/sea/"),
            &format!("{host}/topics/sea/feed/")
        ]
    );
    assert_eq!(at(&sea, "term.name"), "The sea");
    let recipes = given(&served, "/recipes/feed/atom/").1;
    assert_eq!(
        parts(&recipes, names),
        [
            "type",
            "Recipes",
            "Recipes",
            &format!("{host}/recipes/"),
            &format!("{host}/recipes/feed/atom/")
        ]
    );
    assert_eq!(at(&recipes, "type"), "recipes");
    let ana = given(&served, "/author/ana/feed/").1;
    assert_eq!(
        parts(&ana, names),
        [
            "author",
            "ana",
            "ana",
            &format!("{host}/author/ana/"),
            &format!("{host}/author/ana/feed/")
        ]
    );
    assert_eq!(at(&ana, "author"), "ana");
    // The pages of archives name them too.
    ask(&served, "/topics/sea/", now()).unwrap();
    let (_, context) = served.themes.engine.rendered().pop().unwrap();
    assert_eq!(at(&context, "found.feeds.rss"), "/topics/sea/feed/");
}

#[test]
fn a_feed_has_only_summaries_when_the_site_says_so() {
    let posts = [("content/posts/a.md", post("A", 2, "", BODY))];
    let posts = posts.each_ref().map(|(path, text)| (*path, text.as_str()));
    let served = feeding(site(&posts), 10, FeedText::Summary);
    let items = list(&given(&served, "/feed/").1, "items");
    assert_eq!(items[0].part("body"), None);
    assert!(at(&items[0], "summary").contains("Hello"));
}

#[test]
fn a_summary_that_whispercms_makes_is_never_long() {
    let words = |count: usize| "ü".repeat(count);
    let limit = FeedLimits::SUMMARY;
    for (written, expected) in [
        (limit - 1, words(limit - 1)),
        (limit, words(limit)),
        (limit + 1, words(limit - 1) + "…"),
    ] {
        let served = site(&[("content/posts/a.md", &post("A", 2, "", &words(written)))]);
        let items = list(&given(&served, "/feed/").1, "items");
        assert_eq!(at(&items[0], "summary"), format!("<p>{expected}</p>"));
    }
}

#[test]
fn texts_fill_a_feed_from_the_newest_and_only_what_fits_is_in() {
    // In XML, each `&` of the text takes nine bytes: `&amp;amp;`.
    let large = "&".repeat(FeedLimits::TEXTS / 9 / 2);
    let files = [
        ("content/posts/a.md", post("Oldest", 1, "", "small\n")),
        ("content/posts/b.md", post("Old", 2, "", &large)),
        ("content/posts/c.md", post("New", 3, "", &large)),
        ("content/posts/d.md", post("Newest", 4, "", "small\n")),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let items = list(&given(&site(&files), "/feed/").1, "items");
    let there: Vec<_> = items
        .iter()
        .map(|item| (at(item, "title"), item.part("body").is_some()))
        .collect();
    let there: Vec<_> = there
        .iter()
        .map(|(title, there)| (title.as_str(), *there))
        .collect();
    assert_eq!(
        there,
        [
            ("Newest", true),
            ("New", true),
            ("Old", false),
            ("Oldest", true)
        ]
    );
    let bytes: usize = items.iter().map(|item| xml_length(&at(item, "body"))).sum();
    assert!(bytes <= FeedLimits::TEXTS && bytes > FeedLimits::TEXTS / 2);
    // Everyone has a summary.
    assert!(items.iter().all(|item| item.part("summary").is_some()));
}

#[test]
fn an_entry_names_only_as_many_terms_as_there_is_room_for() {
    let taxonomies = 8;
    let (mut settings, mut fields) = (String::new(), String::new());
    let mut files = Vec::new();
    for taxonomy in 0..taxonomies {
        let name = format!("many{taxonomy}");
        write!(
            settings,
            "[taxonomies.{name}]\nname = \"M\"\nhierarchical = false\nkinds = [\"posts\"]\n"
        )
        .unwrap();
        let paths: Vec<_> = (0..100).map(|term| format!("t{term}")).collect();
        writeln!(fields, "{name} = {paths:?}").unwrap();
        let terms = paths.iter().map(|path| {
            format!(
                "[[terms]]\npath = \"{path}\"\nname = \"{}\"\n",
                "&".repeat(90)
            )
        });
        files.push((
            format!("content/taxonomies/{name}.toml"),
            terms.collect::<String>(),
        ));
    }
    files.push((
        "content/posts/a.md".to_owned(),
        post(&"\"".repeat(200).replace('"', "'"), 2, &fields, "x\n"),
    ));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let served = site_with(crate::history::SITE, &settings, &files);
    let items = list(&given(&served, "/feed/").1, "items");
    let categories = list(&items[0], "categories");
    let bytes: usize = categories
        .iter()
        .map(|name| match name {
            Value::Text(name) => xml_length(name),
            _ => usize::MAX,
        })
        .sum();
    assert!(categories.len() < 100, "{}", categories.len());
    assert!(
        bytes < FeedLimits::ENTRY && bytes > FeedLimits::ENTRY / 2,
        "{bytes}"
    );
    // One with few has all of them.
    let few = site(&[(
        "content/posts/a.md",
        &post("A", 2, "tags = [\"red\", \"blue\"]", "x\n"),
    )]);
    let items = list(&given(&few, "/feed/").1, "items");
    let categories = list(&items[0], "categories");
    assert_eq!(categories.len(), 2);
}

#[test]
fn as_many_entries_as_the_site_says_are_in() {
    let files: Vec<_> = (1..=12)
        .map(|day| {
            let path = format!("content/posts/p{day}.md");
            (path, post(&format!("P{day}"), day, "", "x\n"))
        })
        .collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let served = site(&files);
    assert_eq!(list(&given(&served, "/feed/").1, "items").len(), 10);
    let served = feeding(served, 3, FeedText::Full);
    let items = list(&given(&served, "/feed/").1, "items");
    let titles: Vec<_> = items.iter().map(|item| at(item, "title")).collect();
    assert_eq!(titles, ["P12", "P11", "P10"]);
}

#[test]
fn a_feed_waits_for_one_of_the_places_of_searches() {
    let files = [("content/posts/a.md", post("A", 2, "", "x\n"))];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let mut served = site(&files);
    served.places = Arc::new(FakePlaces::one());
    let held = served.places.take(Duration::ZERO).unwrap();
    let retry = Duration::from_secs(1);
    for path in ["/feed/", "/feed/atom/"] {
        assert_eq!(ask(&served, path, now()), Ok(Answer::FeedBusy { retry }));
    }
    // Pages do not wait for it.
    assert!(matches!(ask(&served, "/", now()), Ok(Answer::BuiltIn(_))));
    drop(held);
    assert_eq!(feed(&served, "/feed/").status, 200);
    assert_eq!(served.places.busy(), (0, 0));
}

const NEWS: &str = "[[redirects]]\nfrom = \"/news/\"\nto = \"/tag/red/\"\n";

#[test]
fn a_feed_that_cannot_be_made_is_not_sent() {
    let text = post("A", 2, "tags = [\"red\"]", "x\n");
    let files = [("content/posts/a.md", text.as_str())];
    // Whichever read of the index fails, there is an error instead of half a feed.
    // The last leads to the feed of its page.
    for path in [
        "/feed/",
        "/tag/red/feed/",
        "/author/ana/feed/atom/",
        "/news/feed/",
    ] {
        let mut failures = 0;
        loop {
            let served = site_with(SITE, NEWS, &files);
            served.index.left.store(failures, Ordering::Relaxed);
            match ask(&served, path, now()) {
                Err(failed) => assert_eq!(failed, AnswerError::Index(Nth::<()>::failure())),
                Ok(Answer::Page(_) | Answer::Redirect { .. }) => break,
                Ok(other) => panic!("{path}: {other:?}"),
            }
            failures += 1;
        }
        assert!(failures > 1, "{path}: {failures}");
    }
    let mut served = site(&files);
    let name = TemplateName::new("feed.rss.xml").unwrap();
    let engine = FakeTemplates::default().failing(&name, RenderReason::TooMuchWork);
    let sources = crate::served::SOURCES;
    themes(&mut served).built_in = BuiltInPages::compile(&engine, &sources);
    themes(&mut served).engine = engine;
    let failed = ask(&served, "/feed/", now());
    assert!(
        matches!(failed, Ok(Answer::ThemeFailed { .. })),
        "{failed:?}"
    );
    assert_eq!(
        feed(&served, "/feed/atom/").kind,
        Some(PageKind::Feed(FeedFormat::Atom))
    );
}

/// The full text is read of the entries only (specs/089-page-feed-repairs FR-019).
#[test]
fn a_feed_of_items_with_parents_reads_the_texts_that_it_shows() {
    let files: Vec<(String, String)> = (1..=28)
        .map(|day| (format!("content/docs/d{day}.md"), post("T", day, "", "x\n")))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let served = feeding(site(&files), 5, FeedText::Full);
    let before = served.index.index.texts_read();
    let (_, found) = given(&served, "/docs/feed/");
    let items = list(&found, "items");
    assert_eq!(items.len(), 5);
    assert!(items.iter().all(|item| at(item, "body").contains('x')));
    let read = served.index.index.texts_read() - before;
    assert_eq!(read, 5);
}
