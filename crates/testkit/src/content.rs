//! Sample content items, for the conformance suites and the tests that run them.

use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentItem, ContentPath, ContentStatus, ContentTitle, Dates, Details, Excerpt,
    FeaturedImage, Page, Post, Slug, WrittenDate,
};
use domain::policy::IdentityName;

/// The number of items [`sample_items`] gives.
pub const SAMPLE_ITEMS: usize = 3;

/// Items that use every field, each default, and text that needs escaping: a post with every
/// field, a draft post with only the required ones, and a page below another. A sample that
/// broke a rule of the domain would be left out, which tests see by counting [`SAMPLE_ITEMS`].
#[must_use]
pub fn sample_items() -> Vec<ContentItem> {
    let zone = TimeZoneName::parse("Europe/London").ok();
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
