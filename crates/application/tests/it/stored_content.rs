//! Contract tests of the HTML that a rebuild stores (specs/030-site-search research R17): it is what
//! rendering gives, once its moment has come, and then no Markdown is read.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use application::content::{Formats, SiteRules};
use application::index::{
    ContentIndex, IndexError, IndexStore as _, RebuildError, StoredContent, index_files,
};
use application::markup::{ContentMarkup, Excess, MarkupReport, MarkupRules, Rendered, Source};
use application::places::Places as _;
use application::serving::{AboutSite, AnswerError, Reader, SiteView};
use application::visibility::Visitors;
use domain::component::Components;
use domain::content::{ContentId, ContentKind, VisibleFrom};
use domain::html::RenderedContent;
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::components::of_plugins;
use testkit::fakes::FakePlaces;
use testkit::fakes::{
    FakeContentFiles, FakeIndex, FakeIndexStore, FakeMarkup, FakeMetrics, FakeRenderedItems,
};

use crate::history::{History, SITE, settings};
use crate::nth::Nth;
use crate::served::id;
use std::sync::Arc;

/// The components of the site.
static SHOP: LazyLock<Components> = LazyLock::new(|| of_plugins(&["acme/shop"]));

/// Where the site is.
const TOP: &str = "/work/example";

/// Markdown whose renderings are counted.
#[derive(Default)]
struct Counting(AtomicUsize);

impl ContentMarkup for Counting {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        FakeMarkup.inspect(body, rules)
    }

    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        source: impl Source,
    ) -> Result<Rendered, Excess> {
        self.0.fetch_add(1, Ordering::Relaxed);
        FakeMarkup.render(body, rules, source)
    }
}

/// Builds the index of `files`, whose `site.toml` is `site`, in `store`.
fn build(
    site: &str,
    files: &[(String, String)],
    store: &FakeIndexStore,
) -> Result<(), RebuildError> {
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let history = History::of(&[&borrowed]);
    let folder = files
        .iter()
        .fold(FakeContentFiles::default(), |folder, (path, text)| {
            folder.with_file(&Path::new(TOP).join(path), text.as_bytes())
        });
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    index_files(
        (&folder, Path::new(TOP)),
        &CommitId::from_bytes([0; 20]),
        formats,
        store,
        &FakeMetrics::default(),
        SiteRules::of(&settings(site)).with_components(&SHOP),
    )
    .map(drop)
}

fn built(files: &[(String, String)]) -> FakeIndex {
    built_with(SITE, files)
}

fn built_with(site: &str, files: &[(String, String)]) -> FakeIndex {
    let store = FakeIndexStore::default();
    build(site, files, &store).unwrap();
    store.open().unwrap()
}

/// What visitors of `index` get for the item `of` at `moment`, with nothing kept in memory, and how
/// often Markdown was rendered for it.
fn shown(
    index: &impl ContentIndex,
    of: &ContentId,
    moment: Timestamp,
) -> (Result<Option<RenderedContent>, AnswerError>, usize) {
    let markup = Counting::default();
    let site = settings(SITE);
    let places = Arc::new(FakePlaces::one());
    let view = SiteView {
        index,
        site: &site,
        components: &SHOP,
        library: domain::media::Library::NONE,
        about: &AboutSite::default(),
        rendered: &FakeRenderedItems::new(0),
        markup: &markup,
        metrics: &FakeMetrics::default(),
        turn: places.turn(),
        moment,
        reader: Reader::Visitor,
        kept_out: false,
        icon: None,
    };
    let content = view.rendered(of).map(|found| found.as_deref().cloned());
    (content, markup.0.into_inner())
}

/// Who sees an item, and from when.
#[derive(Clone, Copy, Debug)]
enum Seen {
    /// Everyone from noon on this day of January 2025.
    From(u8),
    Draft,
    Private,
}

impl Seen {
    /// The lines of front matter that say so.
    fn lines(self) -> String {
        match self {
            Self::From(day) => {
                format!("status = \"published\"\ndate = 2025-01-{day:02}T12:00:00Z\n")
            }
            Self::Draft => "status = \"draft\"\n".to_owned(),
            Self::Private => "status = \"private\"\ndate = 2025-01-03T12:00:00Z\n".to_owned(),
        }
    }
}

fn seen() -> impl Strategy<Value = Seen> {
    prop_oneof![
        5 => (1_u8..9).prop_map(Seen::From),
        1 => Just(Seen::Draft),
        1 => Just(Seen::Private),
    ]
}

/// The path of the `n`-th page: every other one is below the page before it.
fn page(n: usize) -> String {
    if n % 2 == 1 {
        format!("p{}/p{n}", n - 1)
    } else {
        format!("p{n}")
    }
}

/// The files of a site of `posts` and `pages`, each with links to the items that its numbers choose
/// among all of them.
fn files(posts: &[(Seen, Vec<usize>)], pages: &[(Seen, Vec<usize>)]) -> Vec<(String, String)> {
    let paths: Vec<String> = (0..posts.len())
        .map(|n| format!("posts/i{n}.md"))
        .chain((0..pages.len()).map(|n| format!("pages/{}.md", page(n))))
        .collect();
    let parents = (0..pages.len()).map(|n| (n % 2 == 1).then(|| page(n - 1)));
    let parents = std::iter::repeat_n(None, posts.len()).chain(parents);
    let items = posts.iter().chain(pages);
    items
        .zip(&paths)
        .zip(parents)
        .map(|(((seen, links), path), parent)| {
            let up = "../".repeat(path.matches('/').count());
            let body: Vec<String> = links
                .iter()
                .filter_map(|to| paths.get(to % paths.len()))
                .map(|to| format!("[to]({up}{to}#part)\n"))
                .collect();
            let body = body.concat();
            let parent = parent.map_or_default(|parent| format!("parent = \"{parent}\"\n"));
            let text = format!(
                "+++\ntitle = \"T\"\nauthor = \"ana\"\n{}{parent}+++\n# Part\n{body}",
                seen.lines()
            );
            (format!("content/{path}"), text)
        })
        .collect()
}

fn items() -> impl Strategy<Value = Vec<(Seen, Vec<usize>)>> {
    prop::collection::vec((seen(), prop::collection::vec(0_usize..64, 0..5)), 0..6)
}

/// Noon on each day of January 2025 that an item may appear, with the nanosecond before it, and the
/// ends of time.
fn moments() -> impl Iterator<Item = Timestamp> {
    (1..9)
        .map(noon)
        .flat_map(|noon| [noon - SignedDuration::from_nanos(1), noon])
        .chain([Timestamp::MIN, Timestamp::MAX])
}

fn noon(day: u8) -> Timestamp {
    format!("2025-01-{day:02}T12:00:00Z").parse().unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// At every moment, visitors get the bytes of a new rendering, and once everything that an item
    /// links to has appeared, no Markdown is rendered for it.
    #[test]
    fn stored_content_is_that_of_a_new_rendering(
        posts in items(),
        pages in items(),
        front in 0_usize..12,
    ) {
        let files = files(&posts, &pages);
        // Half of the sites with six pages have one of them at the home address.
        let front = (front < pages.len()).then(|| page(front));
        let front = front.map_or_default(|page| format!("[front_page]\npage = \"{page}\"\n"));
        let text = format!("{SITE}{front}");
        let index = built_with(&text, &files);
        let site = settings(&text);
        for (path, _) in &files {
            let (folder, path) = path
                .trim_start_matches("content/")
                .trim_end_matches(".md")
                .split_once('/')
                .unwrap();
            let kind = if folder == "posts" { ContentKind::Post } else { ContentKind::Page };
            let of = id(kind, path);
            let item = index.get(&of).unwrap().unwrap();
            let stored = index.content(&of).unwrap().unwrap();
            for moment in moments() {
                let fresh = Visitors::new(&index, moment)
                    .render(&FakeMarkup, SiteRules::of(&site).with_components(&SHOP), &item)
                    .unwrap()
                    .unwrap();
                let come = stored.from.is_none_or(|from| from <= moment);
                // Also for an item that visitors do not see.
                if come {
                    prop_assert_eq!(&stored.content, &fresh, "{} at {}", of, moment);
                }
                let visible = item.visible_from.at(moment);
                let (given, rendered) = shown(&index, &of, moment);
                prop_assert_eq!(given.unwrap(), visible.then_some(fresh), "{} at {}", of, moment);
                prop_assert_eq!(rendered, usize::from(visible && !come), "{} at {}", of, moment);
            }
        }
    }
}

/// A post that is seen from the first day, with `body`, and the posts `b`, `c`, and `d`, which appear
/// on the third day, on the fifth, and never.
fn linking(body: &str) -> Vec<(String, String)> {
    let item = |name: &str, seen: Seen, body: &str| {
        let text = format!(
            "+++\ntitle = \"T\"\nauthor = \"ana\"\n{}+++\n{body}",
            seen.lines()
        );
        (format!("content/posts/{name}.md"), text)
    };
    vec![
        item("a", Seen::From(1), body),
        item("b", Seen::From(3), ""),
        item("c", Seen::From(5), ""),
        item("d", Seen::Draft, ""),
        (
            "content/patterns/c.md".to_owned(),
            "[c](../posts/c.md)\n".to_owned(),
        ),
    ]
}

/// What the index of [`linking`] stores for its first post.
fn stored(body: &str) -> StoredContent {
    let index = built(&linking(body));
    let stored = index.content(&id(ContentKind::Post, "a")).unwrap();
    stored.unwrap()
}

#[test]
fn stored_content_is_right_from_the_last_moment_that_a_linked_item_appears() {
    for (body, from) in [
        ("Text\n", None),
        ("[draft](d.md)\n", None),
        ("[this](a.md#part)\n", None),
        ("[away](https://example.org/)\n", None),
        ("[b](b.md)\n", Some(3)),
        ("[c](c.md)\n[d](d.md)\n[b](b.md)\n", Some(5)),
        // A value that is an address, and a pattern, whose links lead from its own place.
        ("<acme-shop-button to=\"b.md\" label=\"b\" />\n", Some(3)),
        ("<acme-shop-button to=\"d.md\" label=\"d\" />\n", None),
        ("<use-pattern name=\"c\" />\n", Some(5)),
        ("<use-pattern name=\"none\" />\n", None),
    ] {
        assert_eq!(stored(body).from, from.map(noon), "{body}");
    }
    let button = stored("<acme-shop-button to=\"c.md\" label=\"c\" />\n").content;
    assert!(
        button.html.contains("href=\"/2025/01/05/c/\""),
        "{button:?}"
    );
    assert_eq!(button.uses.len(), 1);
    let html = stored("[c](c.md)\n[d](d.md)\n").content.html;
    assert_eq!(html, "<a href=\"/2025/01/05/c/\">c</a>\n<p>d</p>\n");
}

#[test]
fn an_item_that_visitors_do_not_see_has_stored_content_that_they_do_not_get() {
    let index = built(&linking("Text\n"));
    let draft = id(ContentKind::Post, "d");
    assert_eq!(
        index.get(&draft).unwrap().unwrap().visible_from,
        VisibleFrom::Never
    );
    assert!(index.content(&draft).unwrap().is_some());
    assert_eq!(shown(&index, &draft, Timestamp::MAX), (Ok(None), 0));
}

#[test]
fn content_that_cannot_be_read_is_an_error_and_not_a_missing_page() {
    let store = FakeIndexStore::default();
    build(SITE, &linking("Text\n"), &store).unwrap();
    let post = id(ContentKind::Post, "a");
    let index = store.failing_content(post.clone()).open().unwrap();
    let (error, rendered) = shown(&index, &post, Timestamp::MAX);
    assert!(
        matches!(error, Err(AnswerError::Index(IndexError::Damaged { .. }))),
        "{error:?}"
    );
    assert_eq!(rendered, 0);
}

/// A pattern that a later item changes is rendered at the moment, as the item is.
/// What is stored is not right yet, as the linked item appears later. The item is rendered then, and every read for that
/// may fail.
#[test]
fn an_item_that_is_rendered_anew_fails_when_any_read_of_the_index_does() {
    let post = id(ContentKind::Post, "a");
    let files = linking("[b](b.md)\n");
    let failed = (0..100)
        .take_while(|left| {
            let index = Nth::failing(built(&files), *left);
            let (answer, _) = shown(&index, &post, noon(2));
            answer == Err(AnswerError::Index(Nth::<()>::failure()))
        })
        .count();
    // The item without its body, what is stored, the item with its body, and the linked item.
    assert!(failed >= 4, "{failed}");
    let (content, rendered) = shown(&Nth::never(built(&files)), &post, noon(2));
    assert_eq!(content.unwrap().unwrap().html, "<p>b</p>\n");
    assert_eq!(rendered, 1);
}

#[test]
fn a_pattern_is_shown_as_visitors_see_it_at_the_moment() {
    let mut files = linking("<use-pattern name=\"next\" />\n");
    let (link, _) = files.iter().find(|(path, _)| path.contains("/b")).unwrap();
    let link = link.trim_start_matches("content/").to_owned();
    files.push((
        "content/patterns/next.md".to_owned(),
        format!("[then](../{link})\n"),
    ));
    let store = FakeIndexStore::default();
    build(SITE, &files, &store).unwrap();
    let index = store.open().unwrap();
    let post = id(ContentKind::Post, "a");
    let at = |moment| shown(&index, &post, moment).0.unwrap().unwrap().html;
    let first: Timestamp = "2025-01-01T12:00:00Z".parse().unwrap();
    assert!(!at(first).contains("href"), "{}", at(first));
    assert!(at(first).contains("then"), "{}", at(first));
    assert!(
        at(Timestamp::MAX).contains("href"),
        "{}",
        at(Timestamp::MAX)
    );
}

#[test]
fn a_pattern_that_cannot_be_stored_fails_the_rebuild() {
    let store = FakeIndexStore::default().failing_put_pattern();
    let mut files = linking("Text\n");
    files.push(("content/patterns/one.md".to_owned(), "One\n".to_owned()));
    let error = build(SITE, &files, &store).unwrap_err();
    assert!(
        matches!(error, RebuildError::Index(IndexError::Unwritable { .. })),
        "{error:?}"
    );
    assert_eq!(store.commits(), 0);
}

#[test]
fn content_that_cannot_be_stored_fails_the_rebuild() {
    let store = FakeIndexStore::default().failing_put_content();
    let error = build(SITE, &linking("Text\n"), &store).unwrap_err();
    assert!(
        matches!(error, RebuildError::Index(IndexError::Unwritable { .. })),
        "{error:?}"
    );
    assert_eq!(store.commits(), 0);
}

#[test]
fn the_digest_of_an_index_changes_with_its_html_alone() {
    // Below another path, every record is the same but the HTML of what has a link on the site.
    let digest = |base: &str, body: &str| {
        let store = FakeIndexStore::default();
        let site = SITE.replace("https://example.com/", base);
        build(&site, &linking(body), &store).unwrap();
        store.open().unwrap().build().digest
    };
    let (top, below) = ("https://example.com/", "https://example.com/blog/");
    assert_eq!(digest(top, "Text\n"), digest(below, "Text\n"));
    assert_ne!(digest(top, "[c](c.md)\n"), digest(below, "[c](c.md)\n"));
}
