//! Contract tests of `validate_content_file` on valid files (FR-002 to FR-013), on document trees
//! given by the fake front matter reader.

use crate::support;

use std::path::Path;

use application::configuration::{Node, Position, Value};
use application::content::{FrontMatterFormat, validate_content_file};
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentItem, ContentKind, ContentPath, ContentStatus};
use domain::media::{Alt, MediaReference};
use support::{entry, table, text};
use testkit::fakes::FakeFrontMatter;

const FRONT: &str = "front matter\n";

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn id(kind: ContentKind, path: &str) -> ContentId {
    ContentId::new(kind, ContentPath::new(path).unwrap())
}

fn root(entries: Vec<(application::configuration::Key, Node)>) -> Node {
    Node {
        position: Position::new(1, 1),
        value: table(entries),
    }
}

fn date(text: &str) -> Value {
    Value::DateTime(text.to_owned())
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn zone(name: &str) -> TimeZoneName {
    TimeZoneName::parse(name).unwrap()
}

/// Validates `entries` as the `format` front matter of `id`.
fn validate(
    id: &ContentId,
    format: FrontMatterFormat,
    entries: Vec<(application::configuration::Key, Node)>,
    zone_name: &str,
) -> Result<application::content::ContentFile, application::configuration::Invalid> {
    let fake = FakeFrontMatter::default().with_document(format, FRONT, root(entries));
    let delimiter = format.delimiter();
    let bytes = format!("{delimiter}\n{FRONT}{delimiter}\nThe body.\n");
    validate_content_file(
        id,
        Path::new("/site/content/x.md"),
        bytes.as_bytes(),
        &fake,
        application::content::SiteRules {
            zone: &zone(zone_name),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &testkit::content::sample_types(),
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
    )
}

#[test]
fn a_post_with_every_field_is_read() {
    let post_id = id(ContentKind::Post, "2026/hello");
    let file = validate(
        &post_id,
        FrontMatterFormat::Toml,
        vec![
            entry(1, "title", text("Hello, world")),
            entry(2, "slug", text("hello-world")),
            entry(3, "status", text("published")),
            entry(4, "author", text("ana")),
            entry(5, "date", date("2026-12-17T09:30:00Z")),
            entry(6, "updated", date("2026-12-18T00:00:00Z")),
            entry(7, "excerpt", text("A first post.")),
            entry(8, "featured_image", text("2026/photo.jpg")),
            entry(9, "sticky", Value::Boolean(true)),
        ],
        "Europe/London",
    )
    .unwrap();
    assert_eq!(file.format, FrontMatterFormat::Toml);
    assert_eq!(file.body, "The body.\n");
    let ContentItem::Post(post) = &file.item else {
        panic!("not a post")
    };
    assert_eq!(file.item.id(), post_id);
    assert!(post.sticky());
    let details = post.details();
    assert_eq!(details.title.as_str(), "Hello, world");
    assert_eq!(details.slug.as_str(), "hello-world");
    assert_eq!(details.status, ContentStatus::Published);
    assert_eq!(details.author.as_str(), "ana");
    assert_eq!(
        details.dates.date().unwrap().instant().to_string(),
        "2026-12-17T09:30:00Z"
    );
    assert_eq!(
        details.dates.updated().unwrap().instant().to_string(),
        "2026-12-18T00:00:00Z"
    );
    assert_eq!(details.excerpt.as_ref().unwrap().as_str(), "A first post.");
    let image = details.featured_image.as_ref().unwrap();
    assert_eq!(image.reference().to_string(), "2026/photo.jpg");
    assert_eq!(image.alt(), &Alt::Missing);
}

#[test]
fn a_page_with_only_the_required_fields_takes_every_default() {
    let file = validate(
        &id(ContentKind::Page, "about/team-2026"),
        FrontMatterFormat::Yaml,
        vec![
            entry(1, "title", text("Team")),
            entry(2, "author", text("bo")),
        ],
        "UTC",
    )
    .unwrap();
    let ContentItem::Page(page) = &file.item else {
        panic!("not a page")
    };
    let details = page.details();
    assert_eq!(details.slug.as_str(), "team-2026");
    assert_eq!(details.status, ContentStatus::Draft);
    assert_eq!(details.dates.date(), None);
    assert_eq!(details.dates.updated(), None);
    assert_eq!(details.excerpt, None);
    assert_eq!(details.featured_image, None);
    assert_eq!(page.parent(), None);
}

#[test]
fn a_page_names_its_parent_and_a_draft_post_needs_no_date() {
    let page = validate(
        &id(ContentKind::Page, "about/team"),
        FrontMatterFormat::Toml,
        vec![
            entry(1, "title", text("Team")),
            entry(2, "author", text("ana")),
            entry(3, "parent", text("about")),
            entry(4, "featured_image", text("https://example.com/a.png")),
        ],
        "UTC",
    )
    .unwrap();
    let ContentItem::Page(page) = &page.item else {
        panic!("not a page")
    };
    assert_eq!(page.parent().map(ContentPath::as_str), Some("about"));
    let image = page.details().featured_image.as_ref().unwrap();
    assert!(matches!(image.reference(), MediaReference::Address(_)));
    let draft = validate(
        &id(ContentKind::Post, "draft"),
        FrontMatterFormat::Toml,
        vec![
            entry(1, "title", text("Draft")),
            entry(2, "author", text("ana")),
        ],
        "UTC",
    )
    .unwrap();
    let ContentItem::Post(post) = &draft.item else {
        panic!("not a post")
    };
    assert!(!post.sticky());
}

#[test]
fn a_date_is_in_utc_and_another_form_is_refused() {
    let read = |zone_name: &str, written: &str| {
        validate(
            &id(ContentKind::Post, "p"),
            FrontMatterFormat::Toml,
            vec![
                entry(1, "title", text("T")),
                entry(2, "author", text("ana")),
                entry(3, "date", date(written)),
            ],
            zone_name,
        )
    };
    // The site's time zone does not change what a date is.
    for zone in ["UTC", "Asia/Tokyo"] {
        let file = read(zone, "2026-12-17T09:00:00Z").unwrap();
        let date = file.item.details().dates.date().unwrap().to_string();
        assert_eq!(date, "2026-12-17T09:00:00Z", "{zone}");
    }
    for written in [
        "2026-12-17",
        "2026-12-17T09:00:00",
        "2026-12-17T09:00:00+01:00",
        "9999-12-31T23:00:00Z",
    ] {
        let invalid = read("Asia/Tokyo", written).unwrap_err();
        let problem = invalid.files[0].1.iter().next().unwrap();
        assert_eq!(problem.code.as_str(), "invalid-value", "{written}");
        assert_eq!(
            problem.help.as_deref(),
            Some("write the time in UTC, ending in `Z`, such as 2026-12-17T08:30:00Z"),
            "{written}"
        );
    }
}

#[test]
fn the_order_of_the_fields_does_not_matter() {
    let fields = vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
        entry(3, "status", text("published")),
        entry(4, "date", date("2026-12-17T00:00:00Z")),
    ];
    let mut reversed = fields.clone();
    reversed.reverse();
    let post = id(ContentKind::Post, "p");
    assert_eq!(
        validate(&post, FrontMatterFormat::Yaml, fields, "UTC").map(|f| f.item),
        validate(&post, FrontMatterFormat::Yaml, reversed, "UTC").map(|f| f.item)
    );
}

#[test]
fn a_written_file_reads_back_equal_in_both_formats() {
    let fake = FakeFrontMatter::default();
    for item in testkit::content::sample_items() {
        for format in FrontMatterFormat::ALL {
            let file = application::content::ContentFile {
                format,
                item: item.clone(),
                body: "# Title\r\n\n+++\n---\nlast line without an ending".to_owned(),
            };
            let text = application::content::write_content_file(&fake, &file);
            let path = Path::new("/site/content/x.md");
            let read = validate_content_file(
                &item.id(),
                path,
                text.as_bytes(),
                &fake,
                application::content::SiteRules {
                    zone: &zone("Europe/London"),
                    taxonomies: &testkit::content::sample_taxonomies(),
                    types: &testkit::content::sample_types(),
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
            )
            .unwrap();
            assert_eq!(read, file);
        }
    }
}

#[test]
fn only_fields_that_differ_from_their_defaults_are_written() {
    use application::content::{FieldValue, fields};
    let items = testkit::content::sample_items();
    let names = |item| {
        fields(item)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&items[0]),
        [
            "title",
            "slug",
            "status",
            "author",
            "date",
            "updated",
            "excerpt",
            "featured_image",
            "gallery",
            "attachments",
            "template",
            "sticky"
        ]
    );
    assert_eq!(names(&items[1]), ["title", "author"]);
    assert_eq!(names(&items[2]), ["title", "slug", "author", "parent"]);
    assert_eq!(fields(&items[0])[11].1, FieldValue::Boolean(true));
}

#[test]
fn an_item_of_any_kind_can_ask_for_a_template() {
    let ask = |kind, template| {
        let entries = vec![
            entry(1, "title", text("T")),
            entry(2, "author", text("ana")),
            entry(3, "template", template),
        ];
        validate(&id(kind, "p"), FrontMatterFormat::Toml, entries, "UTC")
    };
    for kind in [ContentKind::Post, ContentKind::Page] {
        let file = ask(kind, text("parts/wide")).unwrap();
        let template = file.item.details().template.as_ref();
        assert_eq!(
            template.map(domain::template::TemplateName::as_str),
            Some("parts/wide")
        );
        for (wrong, code) in [
            (text("../secrets"), "invalid-value"),
            (text(""), "invalid-value"),
            // It makes a feed, and no page.
            (text("feed.xml"), "invalid-value"),
            (Value::Integer(1), "wrong-type"),
        ] {
            let invalid = ask(kind, wrong).unwrap_err();
            let problems: Vec<_> = invalid.files[0].1.iter().collect();
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert_eq!(problems[0].code.as_str(), code);
            assert_eq!(problems[0].setting.as_deref(), Some("template"));
        }
    }
}

/// The problems of `entries` as the front matter of a post.
fn problems_of(
    entries: Vec<(application::configuration::Key, Node)>,
) -> Vec<application::configuration::Problem> {
    validate(
        &id(ContentKind::Post, "p"),
        FrontMatterFormat::Toml,
        entries,
        "UTC",
    )
    .err()
    .into_iter()
    .flat_map(|invalid| invalid.files)
    .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
    .collect()
}

#[test]
fn every_problem_has_a_code_a_field_and_a_fix() {
    let found = problems_of(vec![
        entry(1, "title", Value::Integer(1)),
        entry(2, "author", text("ana")),
        entry(3, "status", text("pending")),
        entry(4, "sticky", text("no")),
    ]);
    let summary: Vec<(&str, Option<&str>, bool)> = found
        .iter()
        .map(|p| (p.code.as_str(), p.setting.as_deref(), p.help.is_some()))
        .collect();
    assert_eq!(
        summary,
        [
            ("wrong-type", Some("title"), true),
            ("invalid-value", Some("status"), true),
            ("wrong-type", Some("sticky"), true),
        ]
    );
    assert!(found[1].message.contains("`scheduled`, or `private`"));
    assert_eq!(found[0].expected.as_deref(), Some("a string"));
}

#[test]
fn more_than_50_problems_are_counted_and_the_rest_omitted() {
    let mut entries = vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
    ];
    for line in 3..60 {
        entries.push(entry(line, &format!("unknown{line}"), text("x")));
    }
    let fake =
        FakeFrontMatter::default().with_document(FrontMatterFormat::Toml, FRONT, root(entries));
    let invalid = validate_content_file(
        &id(ContentKind::Post, "p"),
        Path::new("/site/content/x.md"),
        format!("+++\n{FRONT}+++\n").as_bytes(),
        &fake,
        application::content::SiteRules {
            zone: &zone("UTC"),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &testkit::content::sample_types(),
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
    )
    .unwrap_err();
    assert_eq!(invalid.total(), 57);
    assert_eq!(invalid.files[0].1.iter().count(), 50);
    assert_eq!(invalid.files[0].1.omitted(), 7);
}

#[test]
fn quoted_text_is_cut_and_escaped_and_the_body_is_never_quoted() {
    let long = format!("\u{202E}{}\u{7}", "x".repeat(100));
    let found = problems_of(vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
        entry(3, "slug", text(&long)),
    ]);
    assert_eq!(found.len(), 1);
    let message = &found[0].message;
    assert!(message.contains("\\u{202e}"), "{message}");
    assert!(message.contains('…'), "{message}");
    assert!(
        !message.contains('\u{202E}') && !message.contains('\u{7}'),
        "{message}"
    );
    assert!(!message.contains(&"x".repeat(61)), "{message}");
    assert!(!format!("{found:?}").contains("The body"));
}

#[test]
fn fields_of_the_other_shape_name_the_declared_type_and_how_to_change_it() {
    let custom = |slug: &str| ContentKind::Custom(domain::content::TypeSlug::new(slug).unwrap());
    let invalid = |kind: ContentKind, field: &str, value: Value| {
        validate(
            &id(kind, "x"),
            FrontMatterFormat::Toml,
            vec![
                entry(1, "title", text("T")),
                entry(2, "author", text("ana")),
                entry(3, field, value),
            ],
            "UTC",
        )
        .unwrap_err()
    };
    for (kind, field, value, shape) in [
        (custom("recipes"), "parent", text("about"), "hierarchical"),
        (custom("docs"), "sticky", Value::Boolean(true), "dated"),
    ] {
        let found = invalid(kind, field, value);
        let problem = found
            .files
            .iter()
            .flat_map(|(_, problems)| problems.iter())
            .next()
            .unwrap();
        assert_eq!(problem.code.as_str(), "field-of-other-kind");
        // Line 3 of the front matter, after the opening delimiter.
        assert_eq!(problem.position.map(|p| p.line), Some(4));
        assert!(
            problem.message.contains(&format!("{shape} items"))
                && problem.message.contains(kind.folder()),
            "{}",
            problem.message
        );
        assert!(
            problem
                .help
                .as_deref()
                .unwrap()
                .contains(&format!("[types.{}]", kind.folder())),
            "{problem:?}"
        );
    }
    // A page's `sticky` still says where posts belong.
    let page = invalid(ContentKind::Page, "sticky", Value::Boolean(true));
    let help = page
        .files
        .iter()
        .flat_map(|(_, p)| p.iter())
        .next()
        .unwrap();
    assert!(help.help.as_deref().unwrap().contains("content/posts/"));
}

#[test]
fn an_item_of_an_undeclared_kind_is_an_unexpected_file() {
    let found = validate(
        &id(
            ContentKind::Custom(domain::content::TypeSlug::new("events").unwrap()),
            "x",
        ),
        FrontMatterFormat::Toml,
        vec![
            entry(1, "title", text("T")),
            entry(2, "author", text("ana")),
        ],
        "UTC",
    )
    .unwrap_err();
    let problem = found
        .files
        .iter()
        .flat_map(|(_, p)| p.iter())
        .next()
        .unwrap();
    assert_eq!(problem.code.as_str(), "unexpected-file");
    assert!(problem.help.as_deref().unwrap().contains("[types.events]"));
}

#[test]
fn fields_of_the_other_kind_say_where_the_file_belongs() {
    let found = problems_of(vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
        entry(3, "parent", text("about")),
    ]);
    assert_eq!(found[0].code.as_str(), "field-of-other-kind");
    assert!(found[0].help.as_deref().unwrap().contains("content/pages/"));
}

/// A list of the texts given.
fn list(texts: &[&str]) -> Value {
    Value::Array(
        texts
            .iter()
            .map(|t| Node {
                position: Position::new(9, 1),
                value: text(t),
            })
            .collect(),
    )
}

#[test]
fn an_item_lists_its_terms_as_written() {
    let post = validate(
        &id(ContentKind::Post, "p"),
        FrontMatterFormat::Yaml,
        vec![
            entry(1, "title", text("T")),
            entry(2, "author", text("ana")),
            entry(3, "categories", list(&["rust", "guides/rust/async"])),
            entry(4, "tags", list(&[])),
            entry(5, "series", list(&["intro"])),
        ],
        "UTC",
    )
    .unwrap();
    let listed: Vec<(String, Vec<String>)> = post
        .item
        .details()
        .terms
        .iter()
        .map(|(taxonomy, paths)| {
            let paths = paths.iter().map(ToString::to_string).collect();
            (taxonomy.to_string(), paths)
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                "categories".to_owned(),
                vec!["rust".to_owned(), "guides/rust/async".to_owned()]
            ),
            ("series".to_owned(), vec!["intro".to_owned()]),
        ]
    );
    let page = validate(
        &id(ContentKind::Page, "p"),
        FrontMatterFormat::Toml,
        vec![
            entry(1, "title", text("T")),
            entry(2, "author", text("ana")),
            entry(3, "audience", list(&["beginners"])),
        ],
        "UTC",
    )
    .unwrap();
    assert_eq!(page.item.details().terms.iter().count(), 1);
}

#[test]
fn a_field_lists_at_most_100_terms_and_needs_a_list() {
    let many: Vec<String> = (0..=100).map(|n| format!("t{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let found = problems_of(vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
        entry(3, "tags", list(&many)),
        entry(4, "categories", Value::Nothing),
    ]);
    let summary: Vec<(&str, Option<&str>)> = found
        .iter()
        .map(|p| (p.code.as_str(), p.setting.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            ("invalid-value", Some("tags")),
            ("wrong-type", Some("categories"))
        ]
    );
    assert!(
        found[0].message.contains("101 terms"),
        "{}",
        found[0].message
    );
    assert_eq!(found[1].expected.as_deref(), Some("an array of strings"));
}

#[test]
fn a_written_file_with_terms_reads_back_equal() {
    let fake = FakeFrontMatter::default();
    for indexed in testkit::content::sample_indexed_items() {
        let file = application::content::ContentFile {
            format: FrontMatterFormat::Yaml,
            item: indexed.item.clone(),
            body: indexed.body.clone(),
        };
        let text = application::content::write_content_file(&fake, &file);
        let read = validate_content_file(
            &indexed.item.id(),
            Path::new("/site/content/x.md"),
            text.as_bytes(),
            &fake,
            application::content::SiteRules {
                zone: &zone("Europe/London"),
                taxonomies: &testkit::content::sample_taxonomies(),
                types: &testkit::content::sample_types(),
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
        )
        .unwrap();
        assert_eq!(read, file);
    }
}

#[test]
fn a_declared_taxonomy_s_field_is_refused_on_a_kind_it_does_not_classify() {
    // `series` classifies posts only; `audience` posts and pages.
    let page = validate(
        &id(ContentKind::Page, "p"),
        FrontMatterFormat::Yaml,
        vec![
            entry(1, "title", text("T")),
            entry(2, "author", text("ana")),
            entry(3, "series", list(&["intro"])),
            entry(4, "audience", list(&["beginners"])),
        ],
        "UTC",
    )
    .unwrap_err();
    let found: Vec<(&str, Option<String>, Option<u32>)> = page
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .map(|p| {
            (
                p.code.as_str(),
                p.setting.clone(),
                p.position.map(|at| at.line),
            )
        })
        .collect();
    // Lines count from the opening delimiter.
    assert_eq!(found, [("wrong-kind", Some("series".to_owned()), Some(4))]);
    let help = page.files[0].1.iter().next().unwrap().help.clone().unwrap();
    assert!(help.contains("classifies posts"), "{help}");
    // An undeclared name is an unknown field, close to a declared one or not.
    let found = problems_of(vec![
        entry(1, "title", text("T")),
        entry(2, "author", text("ana")),
        entry(3, "audiences", list(&["beginners"])),
    ]);
    assert_eq!(found[0].code.as_str(), "unknown-setting");
    assert_eq!(found[0].help.as_deref(), Some("did you mean `audience`?"));
}
