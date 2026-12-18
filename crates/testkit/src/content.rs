//! Sample content items, for the conformance suites and the tests that run them.

use application::index::IndexedItem;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentItem, ContentPath, ContentStatus, ContentTitle, Dates, Details, Excerpt,
    FeaturedImage, Page, Post, Slug, WrittenDate,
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
        .map(|(path, (details, parent))| Page::new(path, details, Some(parent)));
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
pub const SAMPLE_INDEXED_ITEMS: usize = 11;

/// A valid set of items with bodies, for the index: the [`sample_items`]; the page `about` that
/// is the sample page's parent; two posts on the same day and two without a date; and pages three
/// levels deep. Bodies include an empty one, front matter delimiters, and non-ASCII text. As with
/// [`sample_items`], tests count them with [`SAMPLE_INDEXED_ITEMS`].
#[must_use]
pub fn sample_indexed_items() -> Vec<IndexedItem> {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).ok();
    let dated = |text: &str| {
        let written = WrittenDate::parse(text).ok();
        written
            .zip(zone.as_ref())
            .and_then(|(written, zone)| ContentDate::new(written, zone).ok())
            .and_then(|date| Dates::new(Some(date), None).ok())
    };
    let post = |at: &str, slug: &str, date: Option<&str>| {
        let written = date.map_or(Some(Dates::default()), dated);
        let status = if date.is_some() {
            ContentStatus::Published
        } else {
            ContentStatus::Draft
        };
        path(at)
            .zip(details(slug, slug).zip(written))
            .and_then(|(path, (details, dates))| {
                let details = Details {
                    status,
                    dates,
                    ..details
                };
                Post::new(path, details, false).ok()
            })
            .map(ContentItem::Post)
    };
    let page = |at: &str, slug: &str, parent: Option<&str>| {
        let parent = parent.and_then(path);
        path(at)
            .zip(details(slug, slug))
            .map(|(path, details)| Page::new(path, details, parent))
            .map(ContentItem::Page)
    };
    let extra = [
        page("about", "about", None),
        post("2026/same-day-b", "same-day-b", Some("2026-03-01")),
        post("2026/same-day-a", "same-day-a", Some("2026-03-01")),
        post("undated-z", "undated-z", None),
        post("undated-a", "undated-a", None),
        page("docs", "docs", None),
        page("docs/guide", "guide", Some("docs")),
        page("docs/guide/start", "start", Some("docs/guide")),
    ];
    let bodies = [
        "",
        "+++\nnot front matter\n+++\n",
        "Ünïcödé — 日本語\n",
        "# Heading\n\nA paragraph.\n",
    ];
    sample_items()
        .into_iter()
        .map(Some)
        .chain(extra)
        .flatten()
        .zip(bodies.iter().cycle())
        .map(|(item, body)| IndexedItem {
            item,
            body: (*body).to_owned(),
        })
        .collect()
}
