//! Sample content items, for the conformance suites and the tests that run them.

use std::collections::BTreeMap;

use application::index::IndexedItem;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentItem, ContentPath, ContentStatus, ContentTitle, Dates, Details, Excerpt,
    FeaturedImage, MAX_PAGE_LEVELS, Page, Post, Slug, VisibleFrom, WrittenDate,
};
use domain::policy::IdentityName;

/// The time zone the sample items' dates are written for.
pub const SAMPLE_ZONE: &str = "Europe/London";

/// The number of items [`sample_items`] gives.
pub const SAMPLE_ITEMS: usize = 3;

/// Items that use every field, each default, and text that needs escaping: a post with every
/// field, a draft post with only the required ones, and a page below another. A sample that
/// broke a rule of the domain would be left out, which tests see by counting [`SAMPLE_ITEMS`].
#[must_use]
pub fn sample_items() -> Vec<ContentItem> {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).ok();
    let date = |text: &str| {
        let written = WrittenDate::parse(text).ok();
        written
            .zip(zone.as_ref())
            .and_then(|(written, zone)| ContentDate::new(written, zone).ok())
    };
    let dates = date("2026-12-17T09:30:00.5+05:45")
        .zip(date("2026-12-18"))
        .and_then(|(date, updated)| Dates::new(Some(date), Some(updated)).ok());
    let excerpt =
        Excerpt::new("Two \"quoted\" lines,\nwith a \\ and: a colon # not a comment").ok();
    let image = FeaturedImage::parse("2026/photo.jpg").ok();
    let full = details("Hello: \"world\" — 'quoted' & more", "hello-world")
        .zip(dates.zip(excerpt.zip(image)))
        .map(|(details, (dates, (excerpt, image)))| Details {
            status: ContentStatus::Published,
            dates,
            excerpt: Some(excerpt),
            featured_image: Some(image),
            ..details
        });
    let post = path("2026/hello")
        .zip(full)
        .and_then(|(path, details)| Post::new(path, details, true).ok());
    let draft = path("draft")
        .zip(details("true", "draft"))
        .and_then(|(path, details)| Post::new(path, details, false).ok());
    let page = path("about/team")
        .zip(details("2026-12-17", "équipe").zip(path("about")))
        .and_then(|(path, (details, parent))| Page::new(path, details, Some(parent)).ok());
    [
        post.map(ContentItem::Post),
        draft.map(ContentItem::Post),
        page.map(ContentItem::Page),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn path(text: &str) -> Option<ContentPath> {
    ContentPath::new(text).ok()
}

/// A draft by `ana` with only a title and a slug.
fn details(title: &str, slug: &str) -> Option<Details> {
    let author = IdentityName::new("ana").ok();
    ContentTitle::new(title)
        .ok()
        .zip(Slug::new(slug).ok().zip(author))
        .map(|(title, (slug, author))| Details {
            title,
            slug,
            status: ContentStatus::Draft,
            author,
            dates: Dates::default(),
            excerpt: None,
            featured_image: None,
        })
}

/// The number of items [`sample_indexed_items`] gives.
pub const SAMPLE_INDEXED_ITEMS: usize = 18;

/// A sample item: its slug, its path, its status, and its date.
type Sample<'a> = (&'a str, &'a str, ContentStatus, Option<&'a str>);

/// A valid set of items with bodies, for the index: the [`sample_items`]; the page `about` that
/// is the sample page's parent; posts of every status, sticky and not, two of them on the same
/// day and two without a date; and pages of every status three levels deep, including published
/// pages under a draft page, a scheduled page under one scheduled later, and an undated page
/// under a dated one. Each item is visible from its own value, and each page no earlier than
/// the pages above it (specs/011-publishing-states research R1). Bodies include an empty one,
/// front matter delimiters, and non-ASCII text. As with [`sample_items`], tests count them with
/// [`SAMPLE_INDEXED_ITEMS`].
#[must_use]
pub fn sample_indexed_items() -> Vec<IndexedItem> {
    use ContentStatus::{Draft, Private, Published, Scheduled};
    let zone = TimeZoneName::parse(SAMPLE_ZONE).ok();
    let details_of = |(slug, _, status, date): Sample<'_>| {
        let dates = match date {
            None => Some(Dates::default()),
            Some(text) => WrittenDate::parse(text)
                .ok()
                .zip(zone.as_ref())
                .and_then(|(written, zone)| ContentDate::new(written, zone).ok())
                .and_then(|date| Dates::new(Some(date), None).ok()),
        };
        details(slug, slug)
            .zip(dates)
            .map(|(details, dates)| Details {
                status,
                dates,
                ..details
            })
    };
    let post = |sample: Sample<'_>, sticky: bool| {
        path(sample.1)
            .zip(details_of(sample))
            .and_then(|(path, details)| Post::new(path, details, sticky).ok())
            .map(ContentItem::Post)
    };
    let page = |sample: Sample<'_>, parent: Option<&str>| {
        let parent = parent.and_then(path);
        path(sample.1)
            .zip(details_of(sample))
            .and_then(|(path, details)| Page::new(path, details, parent).ok())
            .map(ContentItem::Page)
    };
    let extra = [
        page(("about", "about", Published, None), None),
        post(
            (
                "same-day-b",
                "2026/same-day-b",
                Published,
                Some("2026-03-01"),
            ),
            true,
        ),
        post(
            (
                "same-day-a",
                "2026/same-day-a",
                Published,
                Some("2026-03-01"),
            ),
            false,
        ),
        post(("undated-z", "undated-z", Draft, None), false),
        post(("undated-a", "undated-a", Draft, None), true),
        post(
            (
                "coming",
                "2027/coming",
                Scheduled,
                Some("2027-02-01T08:00:00Z"),
            ),
            true,
        ),
        post(("soon", "2027/soon", Scheduled, Some("2027-01-15")), false),
        post(("notes", "2026/notes", Private, Some("2026-02-01")), false),
        page(("docs", "docs", Draft, None), None),
        page(("guide", "docs/guide", Published, None), Some("docs")),
        page(
            ("start", "docs/guide/start", Published, Some("2026-01-01")),
            Some("docs/guide"),
        ),
        page(("events", "events", Scheduled, Some("2027-03-01")), None),
        page(
            ("launch", "events/launch", Scheduled, Some("2027-01-01")),
            Some("events"),
        ),
        page(
            ("news", "news", Published, Some("2026-01-01T12:00:00Z")),
            None,
        ),
    ];
    let bodies = [
        "",
        "+++\nnot front matter\n+++\n",
        "Ünïcödé — 日本語\n",
        "# Heading\n\nA paragraph.\n",
    ];
    let items: Vec<IndexedItem> = sample_items()
        .into_iter()
        .map(Some)
        .chain(extra)
        .chain([page(
            ("archive", "news/archive", Published, None),
            Some("news"),
        )])
        .flatten()
        .zip(bodies.iter().cycle())
        .map(|(item, body)| IndexedItem::new(item, (*body).to_owned()))
        .collect();
    below_their_parents(items)
}

/// A generated post: its status, as a position in [`ContentStatus::ALL`] (taken modulo its
/// length), its date in hours after midnight UTC on 1 June 2026, and whether it is sticky.
pub type GeneratedPost = (u8, i16, bool);

/// Posts made from `posts`, with the pages of [`sample_indexed_items`], for property tests of the
/// listings at a moment: the posts are named by their position, and every one has a date, so
/// that drafts and private posts are dated too, and two may share an instant.
#[must_use]
pub fn generated_indexed_items(posts: &[GeneratedPost]) -> Vec<IndexedItem> {
    let zone = TimeZoneName::utc();
    let base = jiff::Timestamp::from_second(1_780_272_000).ok();
    let made = posts
        .iter()
        .enumerate()
        .filter_map(|(at, &(status, hours, sticky))| {
            let status = ContentStatus::ALL
                .get(usize::from(status) % ContentStatus::ALL.len())
                .copied();
            // Every generated hour is a valid instant, so the chain gives a date.
            let dates = base
                .and_then(|base| {
                    base.checked_add(jiff::SignedDuration::from_hours(i64::from(hours)))
                        .ok()
                })
                .and_then(|instant| {
                    WrittenDate::parse(&instant.to_string())
                        .and_then(|written| ContentDate::new(written, &zone))
                        .ok()
                })
                .and_then(|date| Dates::new(Some(date), None).ok());
            let slug = format!("p{at}");
            status
                .zip(dates)
                .zip(details(&slug, &slug))
                .zip(path(&format!("generated/{slug}")))
                .and_then(|(((status, dates), details), path)| {
                    let details = Details {
                        status,
                        dates,
                        ..details
                    };
                    Post::new(path, details, sticky).ok()
                })
        })
        .map(|post| IndexedItem::new(ContentItem::Post(post), String::new()));
    let pages = sample_indexed_items()
        .into_iter()
        .filter(|item| matches!(item.item, ContentItem::Page(_)));
    made.chain(pages).collect()
}

/// `items`, each page visible no earlier than the pages above it among `items`.
fn below_their_parents(items: Vec<IndexedItem>) -> Vec<IndexedItem> {
    let own: BTreeMap<ContentPath, (VisibleFrom, Option<ContentPath>)> = items
        .iter()
        .filter_map(|indexed| match &indexed.item {
            ContentItem::Page(page) => Some((
                page.path().clone(),
                (indexed.visible_from, page.parent().cloned()),
            )),
            ContentItem::Post(_) => None,
        })
        .collect();
    let above = |parent: Option<&ContentPath>| {
        std::iter::successors(parent.and_then(|path| own.get(path)), |(_, parent)| {
            parent.as_ref().and_then(|path| own.get(path))
        })
        .take(MAX_PAGE_LEVELS)
        .fold(VisibleFrom::Always, |visible, (own, _)| visible.later(*own))
    };
    items
        .into_iter()
        .map(|indexed| match &indexed.item {
            ContentItem::Page(page) => {
                let parent = above(page.parent());
                indexed.below(parent)
            }
            ContentItem::Post(_) => indexed,
        })
        .collect()
}
