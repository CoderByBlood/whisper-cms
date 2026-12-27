//! Property tests of writing items (FR-017): any item, with any text its rules allow, reads back
//! equal from either format, and both formats give the same values.

use std::path::Path;

use adapter_config::DocumentFrontMatter;
use application::content::{
    ContentFile, FrontMatter, FrontMatterFormat, document, validate_content_file,
    write_content_file,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    Assignments, ContentDate, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle,
    Dates, Details, Excerpt, Page, Post, Slug, TaxonomySlug, TermPath, WrittenDate,
};
use domain::media::{Alt, Attachments, Gallery, MediaReference, MediaText, Medium, PictureSize};
use domain::policy::IdentityName;
use proptest::prelude::*;

/// Text of any characters the title rules allow, quotes, colons, `#`, and look-alike values
/// included.
fn title() -> impl Strategy<Value = String> {
    prop_oneof![
        "[^\\p{Cc}\\p{Zl}\\p{Zp}]{1,60}",
        Just("true".to_owned()),
        Just("12".to_owned()),
        Just("2026-12-17".to_owned()),
        Just("null".to_owned()),
        Just("- a: [b] # c".to_owned()),
        Just("\"'\\\"".to_owned()),
    ]
    .prop_filter_map("not a title", |text| {
        ContentTitle::new(text).ok().map(|t| t.as_str().to_owned())
    })
}

fn excerpt() -> impl Strategy<Value = Option<String>> {
    proptest::option::of("[^\\p{Cc}]{0,40}(\n[^\\p{Cc}]{0,40}){0,3}")
        .prop_map(|text| text.and_then(|t| Excerpt::new(t).ok().map(|e| e.as_str().to_owned())))
}

fn written() -> impl Strategy<Value = String> {
    (
        1970_i32..2100,
        1_u8..13,
        1_u8..29,
        0_u8..24,
        0_u8..60,
        0_u8..60,
        prop_oneof![Just(""), Just(".5"), Just(".123456789")],
        prop_oneof![Just(""), Just("Z"), Just("+05:45"), Just("-03:00")],
        any::<bool>(),
    )
        .prop_map(|(y, mo, d, h, mi, s, fraction, offset, day)| {
            if day {
                format!("{y:04}-{mo:02}-{d:02}")
            } else {
                format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}{fraction}{offset}")
            }
        })
}

/// A gallery with `image` in each way that a picture can be written, with `title` as its texts.
fn gallery(title: &str, image: Option<&str>) -> Option<Gallery> {
    let Some(image) = image else {
        return Some(Gallery::default());
    };
    let reference = MediaReference::parse(image).ok()?;
    let decorative = Medium::new(reference.clone()).with_alt(Alt::Decorative);
    let elsewhere = Medium::new(MediaReference::parse("https://example.com/a").ok()?)
        .with_pixels(PictureSize::new(65_535, 1)?)
        .ok()?;
    let captioned = decorative.clone().with_caption(MediaText::new(title).ok()?);
    let all = vec![Medium::new(reference), decorative, captioned, elsewhere];
    Gallery::new(all).ok()
}

/// Attachments with `image` and without a name, and with `title` as one.
fn attachments(title: &str, image: Option<&str>) -> Option<Attachments> {
    let files = image.map(MediaReference::parse).transpose().ok()?;
    let files = files.into_iter().map(Medium::new);
    let named = |file: Medium| Some(file.with_name(ContentTitle::new(title).ok()?));
    let files = files.flat_map(|file| [named(file.clone()), Some(file)]);
    Attachments::new(files.collect::<Option<_>>()?).ok()
}

/// An item from generated parts, or `None` when they break a rule of the item as a whole.
#[expect(clippy::too_many_arguments, reason = "one argument per generated part")]
fn item(
    title: &str,
    slug: Option<&str>,
    excerpt: Option<&str>,
    date: Option<&str>,
    published: bool,
    sticky: bool,
    page: bool,
    image: Option<&str>,
) -> Option<ContentItem> {
    let zone = TimeZoneName::parse("America/Santiago").ok()?;
    let date = date
        .map(|text| WrittenDate::parse(text).and_then(|w| ContentDate::new(w, &zone)))
        .transpose()
        .ok()?;
    let details = Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new(title).ok()?,
        slug: slug
            .and_then(Slug::suggest)
            .unwrap_or(Slug::new("item").ok()?),
        status: if published {
            ContentStatus::Published
        } else {
            ContentStatus::Draft
        },
        author: IdentityName::new("ana").ok()?,
        dates: Dates::new(date, date).ok()?,
        excerpt: excerpt.map(Excerpt::new).transpose().ok()?,
        featured_image: image.and_then(|file| testkit::content::medium(file, title)),
        gallery: gallery(title, image)?,
        attachments: attachments(title, image)?,
        template: None,
        terms: Assignments::default(),
    };
    let path = ContentPath::new("folder/item").ok()?;
    if page {
        Some(ContentItem::Page(
            Page::new(
                ContentKind::Page,
                path,
                details,
                ContentPath::new("folder").ok(),
            )
            .ok()?,
        ))
    } else {
        Post::new(ContentKind::Post, path, details, sticky)
            .ok()
            .map(ContentItem::Post)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn any_item_reads_back_equal_from_either_format(
        title in title(),
        slug in proptest::option::of("[\\p{L}\\p{N} -]{1,30}"),
        excerpt in excerpt(),
        date in proptest::option::of(written()),
        published in any::<bool>(),
        sticky in any::<bool>(),
        page in any::<bool>(),
        image in proptest::option::of(prop_oneof![
            Just("2026/photo.jpg".to_owned()),
            Just("https://example.com/a b\"c.png".to_owned()),
            Just("library:photos/2026/caf\u{e9}, \"a\" } #1.jpg".to_owned()),
        ]),
        body in "[^\\x00]{0,80}",
        hierarchical in proptest::collection::btree_set("[a-zé]{1,6}(/[a-z0-9]{1,6}){0,2}", 0..4),
        flat in proptest::collection::btree_set("[a-z0-9]{1,6}", 0..4),
    ) {
        let Some(item) = item(
            &title, slug.as_deref(), excerpt.as_deref(), date.as_deref(), published, sticky, page,
            image.as_deref(),
        ) else {
            return Ok(());
        };
        let item = item.with_terms(assigned(page, &hierarchical, &flat));
        let zone = TimeZoneName::parse("America/Santiago").unwrap();
        let expected = format!("{:?}", values(&document(&item)));
        for format in FrontMatterFormat::ALL {
            let file = ContentFile { format, item: item.clone(), body: body.clone() };
            let text = write_content_file(&DocumentFrontMatter, &file);
            let read = validate_content_file(
                &item.id(),
                Path::new("/site/content/folder/item.md"),
                text.as_bytes(),
                &DocumentFrontMatter,
                application::content::SiteRules {
                    zone: &zone,
                    taxonomies: &testkit::content::sample_taxonomies(),
                    types: &domain::content::ContentTypes::default(),
                    permalinks: &domain::address::Permalinks::default(),
                    redirects: testkit::content::default_redirects(),
                    base: testkit::content::sample_base(),
                    html: testkit::content::default_html(),
                    language: None,
                    components: domain::component::Components::NONE,
                    library: domain::media::Library::NONE,
                    files: domain::discovery::DiscoveryFiles::default(),
                    icon: None,
                },
            );
            prop_assert_eq!(read.as_ref().ok(), Some(&file), "{}", text);
            let rendered = DocumentFrontMatter.render(format, &item);
            let parsed = DocumentFrontMatter.parse(format, &rendered).unwrap();
            prop_assert_eq!(format!("{:?}", values(&parsed)), expected.clone());
        }
    }
}

/// Terms of the taxonomies of `testkit::content::sample_taxonomies` for a page or a post: `audience` for a
/// page, `categories`, `tags`, and `series` for a post.
fn assigned(
    page: bool,
    hierarchical: &std::collections::BTreeSet<String>,
    flat: &std::collections::BTreeSet<String>,
) -> Assignments {
    let paths = |texts: &std::collections::BTreeSet<String>| -> Vec<TermPath> {
        texts
            .iter()
            .filter_map(|text| TermPath::new(text).ok())
            .collect()
    };
    let lists = if page {
        vec![("audience", paths(flat))]
    } else {
        vec![
            ("categories", paths(hierarchical)),
            ("tags", paths(flat)),
            ("series", paths(hierarchical).into_iter().rev().collect()),
        ]
    };
    lists
        .into_iter()
        .fold(Assignments::default(), |terms, (taxonomy, list)| {
            TaxonomySlug::new(taxonomy)
                .ok()
                .and_then(|taxonomy| terms.clone().with(taxonomy, list).ok())
                .unwrap_or(terms)
        })
}

/// The values of `node`, without positions.
fn values(
    node: &application::configuration::Node,
) -> Vec<(String, application::configuration::Value)> {
    match &node.value {
        application::configuration::Value::Table(entries) => entries
            .iter()
            .map(|(key, node)| (key.name.clone(), unplaced(&node.value)))
            .collect(),
        _ => Vec::new(),
    }
}

/// `value`, with the positions of the elements of lists and tables cleared.
fn unplaced(value: &application::configuration::Value) -> application::configuration::Value {
    use application::configuration::{Key, Node, Position, Value};
    let position = Position::new(1, 1);
    let node = |node: &Node| Node {
        position,
        value: unplaced(&node.value),
    };
    match value {
        Value::Array(elements) => Value::Array(elements.iter().map(node).collect()),
        Value::Table(entries) => {
            let clear = |(key, one): &(Key, Node)| {
                let name = key.name.clone();
                (Key { name, position }, node(one))
            };
            Value::Table(entries.iter().map(clear).collect())
        }
        other => other.clone(),
    }
}
