//! Sample content items, for the conformance suites and the tests that run them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use application::configuration::{Key, Node, Position, Value};
use application::content::FrontMatterFormat;
use application::index::{IndexedItem, IndexedTerm};
use domain::configuration::TimeZoneName;
use domain::content::{
    Assignments, ContentDate, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle,
    Dates, Details, Excerpt, FeaturedImage, MAX_PAGE_LEVELS, Page, Post, Slug, Taxonomies,
    Taxonomy, TaxonomySlug, Term, TermDescription, TermId, TermName, TermPath, VisibleFrom,
    WrittenDate,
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
            terms: Assignments::default(),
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
        .map(|(item, body)| with_sample_terms(IndexedItem::new(item, (*body).to_owned())))
        .collect();
    below_their_parents(items)
}

/// A term an item lists: its taxonomy, the reference as written, and the term it names.
type Listed = (&'static str, &'static str, &'static str);

/// The terms of sample items: the item (a page's path starts with `page:`), and each term it
/// lists, as written and resolved.
const ASSIGNED: &[(&str, &[Listed])] = &[
    (
        "2026/hello",
        &[
            ("categories", "rust", "guides/rust"),
            ("tags", "release", "release"),
            ("audience", "beginners", "beginners"),
            ("series", "intro/part-1", "intro/part-1"),
        ],
    ),
    (
        "2026/same-day-b",
        &[("categories", "guides", "guides"), ("tags", "rust", "rust")],
    ),
    (
        "2026/same-day-a",
        &[
            ("categories", "guides/rust", "guides/rust"),
            ("categories", "news", "news"),
            ("tags", "release", "release"),
            ("tags", "rust", "rust"),
        ],
    ),
    ("draft", &[("categories", "hidden", "hidden")]),
    (
        "2027/coming",
        &[
            ("categories", "guides/rust", "guides/rust"),
            ("tags", "launch", "launch"),
        ],
    ),
    (
        "2027/soon",
        &[("categories", "news", "news"), ("series", "intro", "intro")],
    ),
    (
        "2026/notes",
        &[("categories", "hidden", "hidden"), ("tags", "rust", "rust")],
    ),
    ("page:about", &[("audience", "beginners", "beginners")]),
    ("page:docs/guide", &[("audience", "beginners", "beginners")]),
    (
        "page:events/launch",
        &[("audience", "beginners", "beginners")],
    ),
];

/// The defined terms of the samples: taxonomy, path, name, and description.
const DEFINED: &[(&str, &str, &str, Option<&str>)] = &[
    ("categories", "guides", "Guides", Some("How to do things.")),
    (
        "categories",
        "guides/rust",
        "Rust",
        Some("All about Rust,\nin two lines."),
    ),
    ("categories", "guides/rust/async", "Async", None),
    ("categories", "hidden", "Hidden", None),
    ("categories", "news", "News", None),
    ("categories", "unused", "Unused", None),
    ("tags", "release", "Release", Some("A new release.")),
    ("audience", "beginners", "Beginners", None),
    ("series", "intro", "Introduction", None),
    ("series", "intro/part-1", "Part 1", None),
];

/// The term files of the samples' definitions, as `content/taxonomies/<taxonomy>.toml` and their
/// TOML text, in taxonomy order; each document is registered with `front_matter`, so a check
/// through the fake reads it.
#[must_use]
pub fn sample_term_files(front_matter: &crate::fakes::FakeFrontMatter) -> Vec<(String, Vec<u8>)> {
    let mut files: BTreeMap<&str, (String, Vec<Node>)> = BTreeMap::new();
    for (taxonomy, path, name, description) in DEFINED {
        let (text, tables) = files.entry(taxonomy).or_default();
        let line = |offset: usize| {
            let lines = text.lines().count() + offset;
            Position::new(u32::try_from(lines).unwrap_or(u32::MAX), 1)
        };
        let mut entries = vec![("path", *path, line(2)), ("name", *name, line(3))];
        entries.extend(description.map(|d| ("description", d, line(4))));
        let table = entries
            .iter()
            .map(|(key, value, at)| {
                let key = Key {
                    name: (*key).to_owned(),
                    position: *at,
                };
                let node = Node {
                    position: *at,
                    value: Value::String((*value).to_owned()),
                };
                (key, node)
            })
            .collect();
        tables.push(Node {
            position: line(1),
            value: Value::Table(table),
        });
        text.push_str("[[terms]]\n");
        for (key, value, _) in &entries {
            let _ = writeln!(text, "{key} = {}", toml_string(value));
        }
    }
    files
        .into_iter()
        .map(|(taxonomy, (text, tables))| {
            let root = Node {
                position: Position::new(1, 1),
                value: Value::Table(vec![(
                    Key {
                        name: "terms".to_owned(),
                        position: Position::new(1, 3),
                    },
                    Node {
                        position: Position::new(1, 1),
                        value: Value::Array(tables),
                    },
                )]),
            };
            front_matter.register(FrontMatterFormat::Toml, &text, root);
            (
                format!("content/taxonomies/{taxonomy}.toml"),
                text.into_bytes(),
            )
        })
        .collect()
}

/// `text` as a TOML basic string.
fn toml_string(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn term_id(taxonomy: &str, path: &str) -> Option<TermId> {
    TaxonomySlug::new(taxonomy)
        .ok()
        .zip(TermPath::new(path).ok())
        .map(|(taxonomy, path)| TermId::new(taxonomy, path))
}

/// `indexed` with the terms [`ASSIGNED`] gives it.
fn with_sample_terms(indexed: IndexedItem) -> IndexedItem {
    let key = match indexed.item.kind() {
        ContentKind::Post => indexed.item.path().as_str().to_owned(),
        ContentKind::Page => format!("page:{}", indexed.item.path()),
    };
    let assigned = ASSIGNED
        .iter()
        .find(|(item, _)| *item == key)
        .map_or(&[][..], |(_, terms)| *terms);
    let mut listed: BTreeMap<&str, Vec<TermPath>> = BTreeMap::new();
    for (taxonomy, written, _) in assigned {
        listed
            .entry(taxonomy)
            .or_default()
            .extend(TermPath::new(written).ok());
    }
    let listed = listed
        .into_iter()
        .try_fold(Assignments::default(), |terms, (taxonomy, paths)| {
            TaxonomySlug::new(taxonomy)
                .ok()
                .and_then(|taxonomy| terms.with(taxonomy, paths).ok())
        });
    let held = assigned
        .iter()
        .filter_map(|(taxonomy, _, resolved)| term_id(taxonomy, resolved))
        .collect();
    IndexedItem {
        item: indexed.item.with_terms(listed.unwrap_or_default()),
        ..indexed
    }
    .with_terms(held)
}

/// The taxonomies of the samples: the built-ins, `audience` (flat, for posts and pages), and
/// `series` (hierarchical, for posts); no default category.
#[must_use]
pub fn sample_taxonomies() -> Taxonomies {
    let declared = |slug: &str, name: &str, hierarchical: bool, kinds: &[ContentKind]| {
        TaxonomySlug::new(slug)
            .ok()
            .zip(TermName::new(name).ok())
            .and_then(|(slug, name)| {
                Taxonomy::new(slug, name, hierarchical, kinds.iter().copied().collect()).ok()
            })
    };
    let declared: Vec<Taxonomy> = [
        declared(
            "audience",
            "Audience",
            false,
            &[ContentKind::Post, ContentKind::Page],
        ),
        declared("series", "Series", true, &[ContentKind::Post]),
    ]
    .into_iter()
    .flatten()
    .collect();
    Taxonomies::new(declared, None).unwrap_or_default()
}

/// The number of terms [`sample_indexed_terms`] gives.
pub const SAMPLE_INDEXED_TERMS: usize = 12;

/// The terms of [`sample_indexed_items`], as [`indexed_terms`] gives them: nested categories, one
/// with a description, one with no items and one holding only hidden items; a defined and two
/// undefined tags; and terms of both declared taxonomies, one holding posts and pages.
#[must_use]
pub fn sample_indexed_terms() -> Vec<IndexedTerm> {
    indexed_terms(&sample_indexed_items())
}

/// The sample term definitions, and a term for each undefined term `items` hold, each with the
/// numbers of posts and pages of `items` holding it or a term below it, by identity.
#[must_use]
pub fn indexed_terms(items: &[IndexedItem]) -> Vec<IndexedTerm> {
    let defined = DEFINED
        .iter()
        .filter_map(|(taxonomy, path, name, description)| {
            let description = description.and_then(|text| TermDescription::new(text).ok());
            term_id(taxonomy, path)
                .zip(TermName::new(*name).ok())
                .map(|(id, name)| Term::defined(id, name, description))
        });
    let mut terms: BTreeMap<TermId, Term> = defined.map(|term| (term.id().clone(), term)).collect();
    for id in items.iter().flat_map(|item| &item.terms) {
        terms
            .entry(id.clone())
            .or_insert_with(|| Term::undefined(id.clone()));
    }
    terms
        .into_values()
        .map(|term| {
            let count = |kind: ContentKind| {
                let holding = items
                    .iter()
                    .filter(|item| item.item.kind() == kind)
                    .filter(|item| {
                        item.terms.iter().any(|held| {
                            held.taxonomy() == term.id().taxonomy()
                                && held.path().is_within(term.id().path())
                        })
                    })
                    .count();
                u64::try_from(holding).unwrap_or(u64::MAX)
            };
            IndexedTerm {
                posts: count(ContentKind::Post),
                pages: count(ContentKind::Page),
                term,
            }
        })
        .collect()
}

/// The terms a generated post may hold, by bit of its terms byte.
const GENERATED_TERMS: [(&str, &str); 8] = [
    ("categories", "guides"),
    ("categories", "guides/rust"),
    ("categories", "guides/rust/async"),
    ("categories", "news"),
    ("tags", "release"),
    ("tags", "rust"),
    ("tags", "launch"),
    ("series", "intro/part-1"),
];

/// A generated post: its status, as a position in [`ContentStatus::ALL`] (taken modulo its
/// length), its date in hours after midnight UTC on 1 June 2026, whether it is sticky, and the
/// terms it holds, one bit for each of eight sample terms.
pub type GeneratedPost = (u8, i16, bool, u8);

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
        .filter_map(|(at, &(status, hours, sticky, bits))| {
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
                .map(|post| {
                    let held: BTreeSet<TermId> = GENERATED_TERMS
                        .iter()
                        .enumerate()
                        .filter(|(bit, _)| bits & (1 << bit) != 0)
                        .filter_map(|(_, (taxonomy, path))| term_id(taxonomy, path))
                        .collect();
                    IndexedItem::new(ContentItem::Post(post), String::new())
                        .with_terms(held.into_iter().collect())
                })
        });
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
