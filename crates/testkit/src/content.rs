//! Sample content items, for the conformance suites and the tests that run them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use application::configuration::{Key, Node, Position, Value};
use application::content::FrontMatterFormat;
use application::index::{IndexedItem, IndexedTerm};
use domain::configuration::TimeZoneName;
use domain::content::{
    Assignments, ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
    ContentTitle, ContentType, ContentTypes, Dates, Decimal, Details, Excerpt, FieldDeclaration,
    FieldName, FieldOptions, FieldRules, FieldText, FieldType, FieldValue, Fields, MAX_PAGE_LEVELS,
    Page, Post, Slug, Taxonomies, Taxonomy, TaxonomySlug, Term, TermDescription, TermId, TermName,
    TermPath, TypeSlug, VisibleFrom, WrittenDate,
};
use domain::media::{
    Alt, Attachments, Gallery, Library, LibraryName, LibrarySource, LibrarySources, LocalFacts,
    MediaReference, MediaText, Medium, PictureSize,
};
use domain::policy::{ExtensionId, IdentityName};
use domain::template::TemplateName;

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
    let image = medium("2026/photo.jpg", "A \"photo\",\nof: rice")
        .zip(MediaText::new("# Rice").ok())
        .map(|(image, caption)| image.with_caption(caption));
    let full = details("Hello: \"world\" — 'quoted' & more", "hello-world")
        .zip(dates.zip(excerpt.zip(image)))
        .map(|(details, (dates, (excerpt, image)))| Details {
            status: ContentStatus::Published,
            dates,
            excerpt: Some(excerpt),
            featured_image: Some(image),
            gallery: gallery(),
            attachments: attachments(),
            template: TemplateName::new("landing").ok(),
            ..details
        });
    let post = path("2026/hello")
        .zip(full)
        .and_then(|(path, details)| Post::new(ContentKind::Post, path, details, true).ok());
    let draft = path("draft")
        .zip(details("true", "draft"))
        .and_then(|(path, details)| Post::new(ContentKind::Post, path, details, false).ok());
    let page = path("about/team")
        .zip(details("2026-12-17", "équipe").zip(path("about")))
        .and_then(|(path, (details, parent))| {
            Page::new(ContentKind::Page, path, details, Some(parent)).ok()
        });
    [
        post.map(ContentItem::Post),
        draft.map(ContentItem::Post),
        page.map(ContentItem::Page),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What the files of [`SAMPLE_MEDIA`] have, which is no picture.
pub const MEDIUM: &[u8] = b"medium";

/// The files in `media/` that the samples of this module name.
pub const SAMPLE_MEDIA: [&str; 3] = [
    "media/2026/soup.jpg",
    "media/2026/photo.jpg",
    "media/2026/route.pdf",
];

/// The medium at `file` with the text `alt`.
#[must_use]
pub fn medium(file: &str, alt: &str) -> Option<Medium> {
    let reference = MediaReference::parse(file).ok();
    let medium = reference.zip(MediaText::new(alt).ok());
    medium.map(|(reference, alt)| Medium::new(reference).with_alt(Alt::Text(alt)))
}

/// A gallery with a picture of each sort of place.
fn gallery() -> Gallery {
    let decorative = MediaReference::parse("library:photos/2026/line {1}, 'é'")
        .map(|reference| Medium::new(reference).with_alt(Alt::Decorative));
    let sized = medium("https://example.com/a.png", "}")
        .zip(PictureSize::new(4000, 3000))
        .and_then(|(picture, pixels)| picture.with_pixels(pixels).ok());
    let pictures = [medium("2026/photo.jpg", "true"), decorative.ok(), sized];
    Gallery::new(pictures.into_iter().flatten().collect()).unwrap_or_default()
}

/// Attachments with a name and without.
fn attachments() -> Attachments {
    let file = |file| MediaReference::parse(file).map(Medium::new).ok();
    let named = { file("library:sounds/talk.mp3").zip(ContentTitle::new("The talk").ok()) }
        .map(|(file, name)| file.with_name(name));
    let files = [file("2026/route.pdf"), named];
    Attachments::new(files.into_iter().flatten().collect()).unwrap_or_default()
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
            fields: domain::content::Fields::default(),
            title,
            slug,
            status: ContentStatus::Draft,
            author,
            dates: Dates::default(),
            excerpt: None,
            featured_image: None,
            gallery: Gallery::default(),
            attachments: Attachments::default(),
            template: None,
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
            .and_then(|(path, details)| Post::new(ContentKind::Post, path, details, sticky).ok())
            .map(ContentItem::Post)
    };
    let page = |sample: Sample<'_>, parent: Option<&str>| {
        let parent = parent.and_then(path);
        path(sample.1)
            .zip(details_of(sample))
            .and_then(|(path, details)| Page::new(ContentKind::Page, path, details, parent).ok())
            .map(ContentItem::Page)
    };
    let same_day = Some("2026-03-01");
    let extra = [
        page(("about", "about", Published, None), None),
        post(("same-day-b", "2026/same-day-b", Published, same_day), true),
        post(
            ("same-day-a", "2026/same-day-a", Published, same_day),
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
        .map(|(item, body)| {
            let indexed = IndexedItem::new(item, (*body).to_owned());
            with_sample_media(with_sample_terms(indexed))
        })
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

/// The sources of media that the samples reference, of a plugin that is not there.
#[must_use]
pub fn sample_library() -> Library {
    let source = |name: &str| {
        let plugin = ExtensionId::parse("acme/photocloud").ok();
        let source = plugin.map(|plugin| LibrarySource {
            plugin,
            values: BTreeMap::new(),
        });
        LibraryName::new(name).ok().zip(source)
    };
    let sources = ["photos", "sounds"].into_iter().filter_map(source);
    let sources = LibrarySources::new(sources.collect(), None).unwrap_or_default();
    Library::new(&sources, &BTreeMap::new())
}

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

pub(crate) fn term_id(taxonomy: &str, path: &str) -> Option<TermId> {
    TaxonomySlug::new(taxonomy)
        .ok()
        .zip(TermPath::new(path).ok())
        .map(|(taxonomy, path)| TermId::new(taxonomy, path))
}

/// `indexed` with what is known of the files that its featured image, gallery, and attachments name, on a site where
/// each of them has [`MEDIUM`]. No sample has a medium in a field.
#[must_use]
pub fn with_sample_media(indexed: IndexedItem) -> IndexedItem {
    let details = indexed.item.details();
    let media = { details.featured_image.iter() }
        .chain(details.gallery.media())
        .chain(details.attachments.media());
    let paths: BTreeSet<_> = media
        .filter_map(|medium| medium.reference().file())
        .collect();
    let facts = paths.into_iter().map(|path| LocalFacts {
        path,
        bytes: MEDIUM.len().try_into().unwrap_or(u64::MAX),
        pixels: None,
    });
    IndexedItem {
        media: facts.collect(),
        ..indexed
    }
}

/// `indexed` with the terms [`ASSIGNED`] gives it.
fn with_sample_terms(indexed: IndexedItem) -> IndexedItem {
    // Only posts and pages are given terms here; custom items are made from them.
    let key = if indexed.item.kind() == ContentKind::Page {
        format!("page:{}", indexed.item.path())
    } else {
        indexed.item.path().as_str().to_owned()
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

/// The items of the kinds of [`sample_types`]: each sample post as a `recipes` item and each
/// sample page as a `docs` item, with their sticky flags, parents, terms, bodies, and visibility,
/// so every status and the page hierarchy occur in a custom kind of each shape.
#[must_use]
pub fn sample_custom_items() -> Vec<IndexedItem> {
    let kind = |slug: &str| TypeSlug::new(slug).ok().map(ContentKind::Custom);
    let kinds = kind("recipes").zip(kind("docs"));
    kinds.map_or_else(Vec::new, |(recipes, docs)| {
        sample_indexed_items()
            .into_iter()
            .filter_map(|indexed| {
                let item = match &indexed.item {
                    ContentItem::Post(post) => Post::new(
                        recipes,
                        post.path().clone(),
                        post.details().clone(),
                        post.sticky(),
                    )
                    .map(ContentItem::Post),
                    ContentItem::Page(page) => Page::new(
                        docs,
                        page.path().clone(),
                        page.details().clone(),
                        page.parent().cloned(),
                    )
                    .map(ContentItem::Page),
                };
                item.ok().map(|item| IndexedItem { item, ..indexed })
            })
            .collect()
    })
}

/// The kinds of the custom samples: `recipes`, dated, and `docs`, hierarchical
/// (specs/013-custom-content-types quickstart).
#[must_use]
pub fn sample_types() -> ContentTypes {
    let declared = [("recipes", "Recipes", false), ("docs", "Docs", true)]
        .into_iter()
        .filter_map(|(slug, name, hierarchical)| {
            TypeSlug::new(slug)
                .ok()
                .zip(TermName::new(name).ok())
                .map(|(slug, name)| ContentType::new(ContentKind::Custom(slug), name, hierarchical))
        })
        .collect();
    ContentTypes::new(declared).unwrap_or_default()
}

/// Items giving custom fields of [`sample_field_types`]: the first two recipes of
/// [`sample_custom_items`], without terms, with a value of every type, including text that needs escaping and
/// decimals without a short form, and the first post of [`sample_items`] with its `subtitle`.
#[must_use]
pub fn sample_field_items() -> Vec<ContentItem> {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).ok();
    let date = |text: &str| {
        WrittenDate::parse(text)
            .ok()
            .zip(zone.as_ref())
            .and_then(|(written, zone)| ContentDate::new(written, zone).ok())
            .map(FieldValue::Date)
    };
    let text = |text: &str| FieldText::new(text).ok().map(FieldValue::Text);
    let decimal = |number: f64| Decimal::new(number).ok().map(FieldValue::Decimal);
    let list = |values: Vec<Option<FieldValue>>| {
        values
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .map(FieldValue::List)
    };
    let reference = |path: &str| {
        TypeSlug::new("recipes")
            .ok()
            .zip(ContentPath::new(path).ok())
            .map(|(slug, path)| {
                FieldValue::Reference(ContentId::new(ContentKind::Custom(slug), path))
            })
    };
    let fields = |values: Vec<(&str, Option<FieldValue>)>| -> Fields {
        values
            .into_iter()
            .filter_map(|(name, value)| FieldName::new(name).ok().zip(value))
            .collect()
    };
    let every = fields(vec![
        ("servings", Some(FieldValue::Integer(4))),
        ("rating", decimal(0.1)),
        ("cooked_on", date("2026-12-17T09:30:00+01:00")),
        ("cuisine", Some(FieldValue::Choice("thai".to_owned()))),
        ("vegan", Some(FieldValue::Boolean(true))),
        (
            "ingredients",
            list(vec![text("salt"), text("rice \"jasmine\" \\ é")]),
        ),
        ("related", list(vec![reference("2026/stew")])),
        (
            "notes",
            FieldText::new("Stir.\r\nServe: hot # now")
                .ok()
                .map(FieldValue::LongText),
        ),
        (
            "source",
            FieldValue::address("https://example.com/soup?a=1").ok(),
        ),
        (
            "photo",
            medium("2026/soup.jpg", "Soup: hot").map(FieldValue::Media),
        ),
    ]);
    let extremes = fields(vec![
        ("servings", Some(FieldValue::Integer(50))),
        ("rating", decimal(1e300)),
        ("cooked_on", date("2026-12-17")),
        ("ingredients", list(vec![text("ab")])),
    ]);
    let subtitle = fields(vec![("subtitle", text("A greeting"))]);
    let recipes = sample_custom_items()
        .into_iter()
        .filter_map(|indexed| match indexed.item {
            // Without terms: no sample taxonomy classifies recipes.
            ContentItem::Post(post) => Post::new(
                post.kind(),
                post.path().clone(),
                Details {
                    terms: Assignments::default(),
                    ..post.details().clone()
                },
                post.sticky(),
            )
            .ok()
            .map(ContentItem::Post),
            ContentItem::Page(_) => None,
        })
        .zip([every, extremes])
        .map(|(item, fields)| item.with_fields(fields));
    let post = sample_items()
        .into_iter()
        .find(|item| item.kind() == ContentKind::Post)
        .map(|item| item.with_fields(subtitle));
    recipes.chain(post).collect()
}

/// A field `name` of `field_type` with `options`, if they are valid.
fn sample_field(
    name: &str,
    field_type: FieldType,
    options: FieldOptions,
) -> Option<FieldDeclaration> {
    FieldName::new(name)
        .ok()
        .and_then(|name| FieldDeclaration::new(name, field_type, options).ok())
}

/// The fields of the sample recipes (see [`sample_field_types`]).
fn sample_recipe_fields() -> Vec<FieldDeclaration> {
    let declare = sample_field;
    let queryable = |rules: FieldRules, list: bool| FieldOptions {
        list,
        queryable: true,
        rules,
        ..FieldOptions::default()
    };
    let recipes = TypeSlug::new("recipes").map(ContentKind::Custom);
    let earliest = WrittenDate::parse("2020-01-01")
        .ok()
        .zip(TimeZoneName::parse(SAMPLE_ZONE).ok())
        .and_then(|(written, zone)| ContentDate::new(written, &zone).ok())
        .map(FieldValue::Date);
    [
        declare(
            "servings",
            FieldType::Integer,
            FieldOptions {
                label: TermName::new("Servings").ok(),
                ..queryable(
                    FieldRules {
                        min: Some(FieldValue::Integer(1)),
                        max: Some(FieldValue::Integer(50)),
                        ..FieldRules::default()
                    },
                    false,
                )
            },
        ),
        declare(
            "rating",
            FieldType::Decimal,
            queryable(FieldRules::default(), false),
        ),
        declare(
            "cooked_on",
            FieldType::Date,
            queryable(
                FieldRules {
                    min: earliest,
                    ..FieldRules::default()
                },
                false,
            ),
        ),
        declare(
            "cuisine",
            FieldType::Choice,
            FieldOptions {
                default: Some(FieldValue::Choice("thai".to_owned())),
                ..queryable(
                    FieldRules {
                        values: vec!["thai".to_owned(), "french".to_owned()],
                        ..FieldRules::default()
                    },
                    false,
                )
            },
        ),
        declare(
            "vegan",
            FieldType::Boolean,
            queryable(FieldRules::default(), false),
        ),
        declare(
            "ingredients",
            FieldType::Text,
            queryable(
                FieldRules {
                    min_length: Some(2),
                    max_length: Some(200),
                    min_count: Some(1),
                    max_count: Some(100),
                    ..FieldRules::default()
                },
                true,
            ),
        ),
        declare(
            "related",
            FieldType::Reference,
            queryable(
                FieldRules {
                    kinds: recipes.iter().copied().collect(),
                    ..FieldRules::default()
                },
                true,
            ),
        ),
        declare("notes", FieldType::LongText, FieldOptions::default()),
        declare("source", FieldType::Address, FieldOptions::default()),
        declare("photo", FieldType::Media, FieldOptions::default()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// [`sample_types`] with custom fields (specs/013-custom-content-types quickstart): `recipes`
/// declare a field of every type, and posts a `subtitle`. None is required, so every sample item
/// stays valid; `servings` (1–50, labelled), `rating`, `cooked_on` (from 2020), `cuisine` (`thai`
/// or `french`, `thai` by default), `vegan`, `ingredients` (a list of 1–100 texts of 2–200
/// characters), and `related` (a list of recipes) are queryable, in that order.
#[must_use]
pub fn sample_field_types() -> ContentTypes {
    let recipes = TypeSlug::new("recipes").map(ContentKind::Custom);
    let recipe_fields = sample_recipe_fields();
    let subtitle = sample_field("subtitle", FieldType::Text, FieldOptions::default());
    recipes
        .ok()
        .and_then(|recipes| sample_types().with_fields(recipes, recipe_fields).ok())
        .and_then(|types| {
            types
                .with_fields(ContentKind::Post, subtitle.into_iter().collect())
                .ok()
        })
        .unwrap_or_default()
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

/// Permalink settings worth building with, by name: each of WordPress's common structures
/// (specs/014-permalinks-url-resolution SC-005), and one with every base of its own and date
/// archives under `archive/`, 20 items a page. [`sample_types`] gives a dated and a
/// hierarchical type to build them with.
///
/// # Panics
///
/// Never: every structure and base is valid.
#[must_use]
#[expect(
    clippy::unwrap_used,
    reason = "fixed sample values, each valid; a failure is a bug in this function"
)]
pub fn sample_permalinks() -> Vec<(&'static str, domain::address::Permalinks)> {
    use domain::address::{PerPage, Permalinks, Segment, Structure};
    let posts = |structure: &str| Permalinks {
        posts: Structure::parse(structure).unwrap(),
        ..Permalinks::default()
    };
    let segment = |text: &str| Segment::new(text).unwrap();
    vec![
        ("day and name", posts("/{year}/{month}/{day}/{slug}/")),
        ("month and name", posts("/{year}/{month}/{slug}/")),
        ("post name", posts("/{slug}/")),
        ("category and name", posts("/{category}/{slug}/")),
        (
            "own bases",
            Permalinks {
                category_base: segment("topics"),
                tag_base: segment("labels"),
                author_base: segment("by"),
                page_base: segment("p"),
                date_base: Some(segment("archive")),
                per_page: PerPage::new(20).unwrap(),
                ..posts("/news/{year}/{slug}/")
            },
        ),
    ]
}

/// The default permalink settings, for rules that must outlive a call.
#[must_use]
pub fn default_permalinks() -> &'static domain::address::Permalinks {
    static DEFAULT: std::sync::LazyLock<domain::address::Permalinks> =
        std::sync::LazyLock::new(domain::address::Permalinks::default);
    &DEFAULT
}

/// The settings of a site without redirects of its own, for rules that must outlive a call.
#[must_use]
pub fn default_redirects() -> &'static domain::redirect::Redirects {
    static DEFAULT: std::sync::LazyLock<domain::redirect::Redirects> =
        std::sync::LazyLock::new(domain::redirect::Redirects::default);
    &DEFAULT
}

/// The HTML of a site that permits none of its own, for rules that must outlive a call.
#[must_use]
pub fn default_html() -> &'static domain::html::PermittedHtml {
    static DEFAULT: std::sync::LazyLock<domain::html::PermittedHtml> =
        std::sync::LazyLock::new(domain::html::PermittedHtml::built_in);
    &DEFAULT
}

/// The base address `https://example.com/`, for rules that must outlive a call.
///
/// # Panics
///
/// Never: the address is valid.
#[must_use]
pub fn sample_base() -> &'static domain::configuration::BaseAddress {
    static BASE: std::sync::LazyLock<domain::configuration::BaseAddress> =
        std::sync::LazyLock::new(|| {
            #[expect(clippy::unwrap_used, reason = "the address is valid")]
            domain::configuration::BaseAddress::parse("https://example.com/").unwrap()
        });
    &BASE
}

/// Redirects as an index of [`sample_types`] keeps them, not in the order of their addresses:
/// declared ones, to an address of the site and elsewhere, exact and with everything below,
/// for good and for now; former addresses of items, a term, and a listing; and an address with
/// both.
///
/// # Panics
///
/// Never: the redirects are valid.
#[expect(clippy::unwrap_used, reason = "the redirects are valid")]
#[must_use]
pub fn sample_redirects() -> Vec<domain::redirect::StoredRedirect> {
    use domain::address::{Address, Target};
    use domain::redirect::{Declared, Destination, Holder, StoredRedirect};
    use domain::repository::CommitId;
    let address = |path: &[&str]| Address::new(path).unwrap();
    let item =
        |kind, path: &str| Target::Item(ContentId::new(kind, ContentPath::new(path).unwrap()));
    let tag = Target::Term(TermId::new(
        TaxonomySlug::tags(),
        TermPath::new("rust").unwrap(),
    ));
    let holders = |targets: Vec<Target>| {
        (1..)
            .zip(targets)
            .map(|(commit, target)| Holder {
                target,
                since: CommitId::from_bytes([commit; 20]),
            })
            .collect::<Vec<_>>()
    };
    let declared = |from: &[&str], to: &str, permanent, below| {
        let to = Destination::parse(to, sample_base()).unwrap();
        Declared::new(address(from), to, permanent, below).unwrap()
    };
    let only = |redirect: Declared| {
        StoredRedirect::new(redirect.from().clone(), Some(redirect), Vec::new()).unwrap()
    };
    let former = |path: &[&str], targets| {
        StoredRedirect::new(address(path), None, holders(targets)).unwrap()
    };
    vec![
        only(declared(&["shop"], "https://shop.example.net/", true, true)),
        former(&["Über", "uns"], vec![item(ContentKind::Page, "about")]),
        former(
            &["2025", "old"],
            vec![
                item(ContentKind::Post, "new"),
                item(ContentKind::Page, "about/team"),
                tag.clone(),
            ],
        ),
        only(declared(&["2025"], "/archive/", false, false)),
        only(declared(&["files"], "/media", true, true)),
        former(&["2025-news"], vec![Target::Listing(ContentKind::Post)]),
        StoredRedirect::new(
            address(&["label", "rust"]),
            Some(declared(&["Label", "Rust"], "/rust/", true, false)),
            holders(vec![tag]),
        )
        .unwrap(),
    ]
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
/// numbers of posts and pages of `items` holding it or a term below it, and its address under the
/// default permalinks, by identity.
#[must_use]
pub fn indexed_terms(items: &[IndexedItem]) -> Vec<IndexedTerm> {
    let (permalinks, types, taxonomies) = (
        domain::address::Permalinks::default(),
        sample_types(),
        sample_taxonomies(),
    );
    let zone = domain::configuration::TimeZoneName::utc();
    let addresses = domain::address::Addresses::new(&permalinks, &types, &taxonomies, &zone);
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
            let custom = items
                .iter()
                .filter_map(|item| match item.item.kind() {
                    ContentKind::Custom(slug) => Some(slug),
                    ContentKind::Post | ContentKind::Page => None,
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .map(|slug| (slug, count(ContentKind::Custom(slug))))
                .filter(|(_, count)| *count > 0)
                .collect();
            IndexedTerm {
                posts: count(ContentKind::Post),
                pages: count(ContentKind::Page),
                custom,
                address: addresses.term(term.id()),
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
                    Post::new(ContentKind::Post, path, details, sticky).ok()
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
