//! The defect catalogue: one file per rule of FR-001 to FR-009 and FR-012, and per edge case
//! that rejects one file, read with the real parsers in both formats. Each defect gives its code,
//! field, fix, and the line and column in the file (SC-002).

use std::fmt::Write as _;
use std::path::Path;

use adapter_config::DocumentFrontMatter;
use application::configuration::{Invalid, Problem};
use application::content::validate_content_file;
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentKind, ContentPath};
use proptest::prelude::*;

/// A file, the code it is refused with, and where, if anywhere.
type Refused = (&'static [u8], &'static str, Option<(u32, u32)>);

const BODY: &str = "Body text that is secret\n";

/// Checks `text` as the item `name` of `kind`, and gives its problems.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn problems(kind: ContentKind, name: &str, text: &[u8]) -> Vec<Problem> {
    let id = ContentId::new(kind, ContentPath::new(name).unwrap());
    let zone = TimeZoneName::parse("Europe/London").unwrap();
    let result = validate_content_file(
        &id,
        Path::new("/site/content/posts/item.md"),
        text,
        &DocumentFrontMatter,
        application::content::SiteRules {
            zone: &zone,
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &testkit::content::sample_field_types(),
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
    result.map_or_else(
        |invalid: Invalid| {
            invalid
                .files
                .into_iter()
                .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
                .collect()
        },
        |_| Vec::new(),
    )
}

/// One defect: the fields that cause it in TOML and YAML (after `title` and `author`, unless
/// they replace them); for each format, the code and the line and column; then the field and a
/// part of the fix.
struct Defect {
    name: &'static str,
    kind: ContentKind,
    toml: &'static str,
    yaml: &'static str,
    code: [&'static str; 2],
    at: [(u32, u32); 2],
    field: Option<&'static str>,
    fix: &'static str,
}

#[expect(
    clippy::too_many_arguments,
    reason = "one argument per column of the catalogue"
)]
const fn defect(
    name: &'static str,
    kind: ContentKind,
    toml: &'static str,
    yaml: &'static str,
    code: &'static str,
    (line, column): (u32, u32),
    field: Option<&'static str>,
    fix: &'static str,
) -> Defect {
    Defect {
        name,
        kind,
        toml,
        yaml,
        code: [code, code],
        // A value starts one column earlier after `: ` than after ` = `; a key starts at 1.
        at: [
            (line, column),
            (line, if column > 1 { column - 1 } else { column }),
        ],
        field,
        fix,
    }
}

const POST: ContentKind = ContentKind::Post;
const PAGE: ContentKind = ContentKind::Page;

/// The catalogue. Lines count from the opening delimiter; `title` and `author` are on lines 2
/// and 3 unless the defect gives its own.
#[expect(clippy::too_many_lines, reason = "one row per defect")]
fn catalogue() -> Vec<Defect> {
    vec![
        defect(
            "unknown field",
            POST,
            "titel = \"x\"",
            "titel: x",
            "unknown-setting",
            (4, 1),
            Some("titel"),
            "did you mean `title`?",
        ),
        defect(
            "sticky on a page",
            PAGE,
            "sticky = true",
            "sticky: true",
            "field-of-other-kind",
            (4, 1),
            Some("sticky"),
            "content/posts/",
        ),
        defect(
            "parent on a post",
            POST,
            "parent = \"a\"",
            "parent: a",
            "field-of-other-kind",
            (4, 1),
            Some("parent"),
            "content/pages/",
        ),
        defect(
            "title of another type",
            POST,
            "title = 12",
            "title: 12",
            "wrong-type",
            (3, 9),
            Some("title"),
            "quotes",
        ),
        defect(
            "title as a list",
            POST,
            "title = [\"a\"]",
            "title: [a]",
            "wrong-type",
            (3, 9),
            Some("title"),
            "single value",
        ),
        defect(
            "empty title",
            POST,
            "title = \"\"",
            "title: ''",
            "invalid-value",
            (3, 9),
            Some("title"),
            "give a value",
        ),
        defect(
            "slug with capitals",
            POST,
            "slug = \"Hello World\"",
            "slug: Hello World",
            "invalid-value",
            (4, 8),
            Some("slug"),
            "use `hello-world`",
        ),
        defect(
            "a scheduled post without a date",
            POST,
            "status = \"scheduled\"",
            "status: scheduled",
            "missing-setting",
            (4, 10),
            Some("date"),
            "the date it is published at",
        ),
        defect(
            "a scheduled page without a date",
            PAGE,
            "status = \"scheduled\"",
            "status: scheduled",
            "missing-setting",
            (4, 10),
            Some("date"),
            "the date it is published at",
        ),
        defect(
            "a private post without a date",
            POST,
            "status = \"private\"",
            "status: private",
            "missing-setting",
            (4, 10),
            Some("date"),
            "the date it is published at",
        ),
        defect(
            "unknown status",
            POST,
            "status = \"pending\"",
            "status: pending",
            "invalid-value",
            (4, 10),
            Some("status"),
            "`draft`, `published`, `scheduled`, or `private`",
        ),
        defect(
            "malformed author",
            POST,
            "author = \"Ana Smith\"",
            "author: Ana Smith",
            "invalid-value",
            (3, 10),
            Some("author"),
            "policy/identities.toml",
        ),
        defect(
            "impossible date",
            POST,
            "date = 2026-13-01",
            "date: 2026-13-01",
            "syntax",
            (4, 8),
            None,
            "docs/guide/content.md",
        ),
        defect(
            "quoted date",
            POST,
            "date = \"2026-12-17\"",
            "date: '2026-12-17'",
            "wrong-type",
            (4, 8),
            Some("date"),
            "without quotes",
        ),
        defect(
            "day without a time",
            POST,
            "date = 2026-07-17",
            "date: 2026-07-17",
            "invalid-value",
            (4, 8),
            Some("date"),
            "ending in `Z`",
        ),
        defect(
            "local time",
            POST,
            "date = 2026-07-17T09:30:00",
            "date: 2026-07-17T09:30:00",
            "invalid-value",
            (4, 8),
            Some("date"),
            "ending in `Z`",
        ),
        defect(
            "other offset",
            POST,
            "date = 2026-12-17T09:30:00+05:45",
            "date: 2026-12-17T09:30:00+05:45",
            "invalid-value",
            (4, 8),
            Some("date"),
            "ending in `Z`",
        ),
        defect(
            "published without a date",
            POST,
            "status = \"published\"",
            "status: published",
            "missing-setting",
            (4, 10),
            Some("date"),
            "make it a draft",
        ),
        defect(
            "updated without a date",
            POST,
            "updated = 2026-12-17T00:00:00Z",
            "updated: 2026-12-17T00:00:00Z",
            "invalid-value",
            (4, 11),
            Some("updated"),
            "add a `date`",
        ),
        defect(
            "updated before the date",
            POST,
            "date = 2026-12-17T00:00:00Z\nupdated = 2026-12-16T00:00:00Z",
            "date: 2026-12-17T00:00:00Z\nupdated: 2026-12-16T00:00:00Z",
            "invalid-value",
            (5, 11),
            Some("updated"),
            "or later",
        ),
        defect(
            "control character in the excerpt",
            POST,
            "excerpt = \"a\\u0007b\"",
            "excerpt: \"a\\u0007b\"",
            "invalid-value",
            (4, 11),
            Some("excerpt"),
            "line breaks are allowed",
        ),
        defect(
            "image over http",
            POST,
            "featured_image = \"http://x.org/a.png\"",
            "featured_image: http://x.org/a.png",
            "invalid-value",
            (4, 18),
            Some("featured_image"),
            "https://",
        ),
        defect(
            "image outside media",
            POST,
            "featured_image = \"../a.png\"",
            "featured_image: ../a.png",
            "invalid-value",
            (4, 18),
            Some("featured_image"),
            "media/",
        ),
        defect(
            "image as a number",
            POST,
            "featured_image = 7",
            "featured_image: [a.png]",
            "wrong-type",
            (4, 18),
            Some("featured_image"),
            "write its file in quotes, or a table",
        ),
        defect(
            "medium without a file",
            POST,
            "gallery = [\"a.png\", { alt = \"A\" }]",
            "gallery: [a.png,   { alt: A }]",
            "invalid-value",
            (4, 21),
            Some("gallery[2]"),
            "give `file`",
        ),
        defect(
            "text and decorative",
            POST,
            "gallery = [{ file = \"a.png\", alt = \"A\", decorative = true }]",
            "gallery: [{ file: a.png, alt: A, decorative: true }]",
            "invalid-value",
            (4, 12),
            Some("gallery[1]"),
            "`decorative = true` for one that does not",
        ),
        defect(
            "width without a height",
            POST,
            "featured_image = { file = \"https://a.example/a\", width = 2 }",
            "featured_image: { file: 'https://a.example/a', width: 2 }",
            "invalid-value",
            (4, 18),
            Some("featured_image"),
            "in pixels, or neither",
        ),
        defect(
            "unknown key of a medium",
            POST,
            "featured_image = { file = \"a.png\", title = \"A\" }",
            "featured_image: { file: a.png, title: A }",
            "invalid-value",
            (4, 18),
            Some("featured_image"),
            "use only these",
        ),
        defect(
            "control character in a caption",
            POST,
            "attachments = [{ file = \"a.pdf\", caption = \"a\\u0007b\" }]",
            "attachments: [{ file: a.pdf, caption: \"a\\u0007b\" }]",
            "invalid-value",
            (4, 16),
            Some("attachments[1]"),
            "line breaks are allowed",
        ),
        defect(
            "library without a name",
            POST,
            "attachments = [\"library:photos\"]",
            "attachments: [\"library:photos\"]",
            "invalid-value",
            (4, 16),
            Some("attachments[1]"),
            "the name of a source in `site.toml`",
        ),
        defect(
            "attachment that is no list",
            POST,
            "attachments = \"a.pdf\"",
            "attachments: a.pdf",
            "wrong-type",
            (4, 15),
            Some("attachments"),
            "write a list in brackets",
        ),
        defect(
            "sticky as text",
            POST,
            "sticky = \"yes\"",
            "sticky: yes",
            "wrong-type",
            (4, 10),
            Some("sticky"),
            "`true` or `false`",
        ),
        defect(
            "parent outside the pages",
            PAGE,
            "parent = \"../x\"",
            "parent: ../x",
            "invalid-value",
            (4, 10),
            Some("parent"),
            "content/pages/",
        ),
        defect(
            "date as a number",
            POST,
            "date = 12",
            "date: 12",
            "wrong-type",
            (4, 8),
            Some("date"),
            "2026-12-17",
        ),
        defect(
            "slug with no letters",
            POST,
            "slug = \"!!!\"",
            "slug: '!!!'",
            "invalid-value",
            (4, 8),
            Some("slug"),
            "`my-first-post`",
        ),
        defect(
            "time without a day",
            POST,
            "date = 09:30:00",
            "date: 09:30:00",
            "invalid-value",
            (4, 8),
            Some("date"),
            "ending in `Z`",
        ),
        defect(
            "control character in the title",
            POST,
            "title = \"a\\u0007b\"",
            "title: \"a\\u0007b\"",
            "invalid-value",
            (3, 9),
            Some("title"),
            "line breaks, tabs",
        ),
        defect(
            "spaces around the title",
            POST,
            "title = \" T \"",
            "title: \" T \"",
            "invalid-value",
            (3, 9),
            Some("title"),
            "spaces at the start and end",
        ),
        defect(
            "image with a password",
            POST,
            "featured_image = \"https://u:p@x.org/a.png\"",
            "featured_image: https://u:p@x.org/a.png",
            "credential-in-address",
            (4, 18),
            Some("featured_image"),
            "user name and password",
        ),
        Defect {
            at: [(4, 8), (4, 1)],
            code: ["invalid-value", "wrong-type"],
            ..defect(
                "empty slug",
                POST,
                "slug = \"\"",
                "slug:",
                "",
                (4, 8),
                Some("slug"),
                "give a value",
            )
        },
        Defect {
            at: [(3, 9), (4, 1)],
            ..defect(
                "broken syntax",
                POST,
                "title = ",
                "title: [a",
                "syntax",
                (4, 9),
                None,
                "docs/guide/content.md",
            )
        },
        defect(
            "categories as text",
            POST,
            "categories = \"news\"",
            "categories: news",
            "wrong-type",
            (4, 14),
            Some("categories"),
            "list its terms",
        ),
        defect(
            "a term of another type",
            POST,
            "tags = [1]",
            "tags: [1]",
            "wrong-type",
            (4, 9),
            Some("tags"),
            "quotes",
        ),
        defect(
            "a term that is not a slug",
            POST,
            "tags = [\"Release\"]",
            "tags: [\"Release\"]",
            "invalid-value",
            (4, 9),
            Some("tags"),
            "use `release`",
        ),
        defect(
            "a term more than ten slugs deep",
            POST,
            "categories = [\"a/b/c/d/e/f/g/h/i/j/k\"]",
            "categories: [\"a/b/c/d/e/f/g/h/i/j/k\"]",
            "invalid-value",
            (4, 15),
            Some("categories"),
            "at most 10 slugs",
        ),
        defect(
            "a term listed twice",
            POST,
            "tags = [\"a\", \"a\"]",
            "tags: [\"a\", \"a\"]",
            "duplicate-term",
            (4, 14),
            Some("tags"),
            "remove one",
        ),
        defect(
            "a nested term of a flat taxonomy",
            POST,
            "tags = [\"a/b\"]",
            "tags: [\"a/b\"]",
            "wrong-kind",
            (4, 9),
            Some("tags"),
            "use one slug, such as `b`",
        ),
        defect(
            "categories on a page",
            PAGE,
            "categories = [\"a\"]",
            "categories: [a]",
            "wrong-kind",
            (4, 1),
            Some("categories"),
            "classifies posts",
        ),
        defect(
            "a field close to a declared taxonomy",
            POST,
            "serie = [\"a\"]",
            "serie: [a]",
            "unknown-setting",
            (4, 1),
            Some("serie"),
            "did you mean `series`?",
        ),
    ]
    .into_iter()
    .chain(field_defects())
    .collect()
}

/// A defect of a custom field, whose place differs between the formats by more than a
/// separator.
const fn custom(
    name: &'static str,
    (toml, yaml): (&'static str, &'static str),
    code: &'static str,
    at: [(u32, u32); 2],
    field: &'static str,
    fix: &'static str,
) -> Defect {
    Defect {
        name,
        kind: POST,
        toml,
        yaml,
        code: [code, code],
        at,
        field: Some(field),
        fix,
    }
}

/// The defects of custom fields: posts declare `subtitle`, a text
/// (specs/013-custom-content-types US2).
fn field_defects() -> Vec<Defect> {
    vec![
        custom(
            "a custom field of another type",
            ("[fields]\nsubtitle = 1", "fields:\n  subtitle: 1"),
            "wrong-type",
            [(5, 12), (5, 13)],
            "fields.subtitle",
            "[fields.posts.subtitle]",
        ),
        custom(
            "a custom field on two lines",
            (
                "[fields]\nsubtitle = \"a\\nb\"",
                "fields:\n  subtitle: \"a\\nb\"",
            ),
            "invalid-value",
            [(5, 12), (5, 13)],
            "fields.subtitle",
            "[fields.posts.subtitle]",
        ),
        custom(
            "a custom field close to a declared one",
            ("[fields]\nsubtitel = \"x\"", "fields:\n  subtitel: x"),
            "unknown-setting",
            [(5, 1), (5, 3)],
            "fields.subtitel",
            "did you mean `subtitle`?",
        ),
        custom(
            "a custom field outside `fields`",
            ("subtitle = \"x\"", "subtitle: x"),
            "unknown-setting",
            [(4, 1), (4, 1)],
            "subtitle",
            "move `subtitle` there",
        ),
        custom(
            "`fields` that is not a table",
            ("fields = 1", "fields: 1"),
            "wrong-type",
            [(4, 10), (4, 9)],
            "fields",
            "a table under `fields`",
        ),
    ]
}

/// The file for `fields` in the format of `delimiter`, with `title` and `author` added first
/// unless `fields` gives them.
fn file(delimiter: &str, separator: &str, fields: &str) -> String {
    let mut front = String::new();
    for (name, value) in [("title", "\"T\""), ("author", "\"ana\"")] {
        if !fields.starts_with(name) {
            let _ = writeln!(front, "{name}{separator}{value}");
        }
    }
    format!("{delimiter}\n{front}{fields}\n{delimiter}\n{BODY}")
}

#[test]
fn every_defect_is_reported_where_it_is_with_its_fix_in_both_formats() {
    for defect in catalogue() {
        let formats = [("+++", " = ", defect.toml), ("---", ": ", defect.yaml)];
        for (index, (delimiter, separator, fields)) in formats.into_iter().enumerate() {
            let text = file(delimiter, separator, fields);
            let found = problems(defect.kind, "item", text.as_bytes());
            let context = format!("{} in {delimiter}: {found:#?}", defect.name);
            assert_eq!(found.len(), 1, "{context}");
            let problem = &found[0];
            assert_eq!(problem.code.as_str(), defect.code[index], "{context}");
            let position = problem.position.map(|p| (p.line, p.column));
            assert_eq!(position, Some(defect.at[index]), "{context}");
            assert_eq!(problem.setting.as_deref(), defect.field, "{context}");
            assert!(
                problem
                    .help
                    .as_deref()
                    .is_some_and(|help| help.contains(defect.fix)),
                "{context}"
            );
            assert!(!format!("{problem:?}").contains("secret"), "{context}");
        }
    }
}

#[test]
fn missing_fields_are_named_with_their_fix() {
    for text in ["+++\ntitle = \"T\"\n+++\n", "---\ntitle: T\n---\n"] {
        let found = problems(POST, "item", text.as_bytes());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code.as_str(), "missing-setting");
        assert_eq!(found[0].setting.as_deref(), Some("author"));
        assert!(found[0].message.contains("`author`"));
    }
}

#[test]
fn files_without_front_matter_are_refused_before_parsing() {
    let cases: [Refused; 5] = [
        (b"# Just Markdown\n", "missing-front-matter", None),
        (b"---\ntitle: T\n", "missing-front-matter", None),
        (b"+++\ntitle = \"T\"\n---\n", "missing-front-matter", None),
        (b"\xEF\xBB\xBF---\n---\n", "byte-order-mark", None),
        (b"---\ntitle: \"caf\xE9\"\n---\n", "not-utf8", Some((2, 12))),
    ];
    for (text, code, position) in cases {
        let found = problems(POST, "item", text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].code.as_str(), code);
        assert_eq!(found[0].position.map(|p| (p.line, p.column)), position);
        assert!(found[0].help.is_some());
    }
    let mut large = b"---\n".to_vec();
    large.resize(70 * 1024, b'#');
    let found = problems(POST, "item", &large);
    assert_eq!(found[0].code.as_str(), "too-large");
}

#[test]
fn a_file_name_that_cannot_be_a_slug_needs_a_slug() {
    let found = problems(POST, "Hello World", b"---\ntitle: T\nauthor: ana\n---\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code.as_str(), "invalid-value");
    assert_eq!(found[0].setting.as_deref(), Some("slug"));
    assert_eq!(found[0].position, None);
    assert!(found[0].help.as_deref().unwrap().contains("hello-world"));
    let found = problems(POST, "!!!", b"---\ntitle: T\nauthor: ana\n---\n");
    assert_eq!(found[0].help.as_deref(), Some("add a `slug` field"));
    assert_eq!(
        problems(
            POST,
            "Hello World",
            b"---\ntitle: T\nauthor: ana\nslug: hello\n---\n"
        )
        .len(),
        0
    );
}

#[test]
fn several_defects_in_one_file_are_all_reported_in_order() {
    let text = "---\ntitle: 12\nstatus: pending\nsticky: yes\nauthor: ana\n---\n";
    let found = problems(POST, "item", text.as_bytes());
    let lines: Vec<u32> = found
        .iter()
        .filter_map(|p| p.position.map(|p| p.line))
        .collect();
    assert_eq!(lines, [2, 3, 4]);
}

proptest! {
    #[test]
    fn arbitrary_bytes_give_an_item_or_problems(
        bytes in proptest::collection::vec(any::<u8>(), 0..300),
        prefix in prop_oneof![Just(&b"---\n"[..]), Just(&b"+++\n"[..]), Just(&b""[..])],
    ) {
        let text = [prefix, &bytes].concat();
        let found = problems(POST, "item", &text);
        prop_assert!(found.iter().all(|p| p.help.is_some() || p.code.as_str() == "missing-setting"));
    }
}

#[test]
fn missing_and_unknown_fields_without_a_close_match_still_have_a_fix() {
    let found = problems(POST, "item", b"---\ntitle: T\nzzzzzz: 1\n---\n");
    let helps: Vec<(&str, &str)> = found
        .iter()
        .map(|p| (p.code.as_str(), p.help.as_deref().unwrap_or_default()))
        .collect();
    assert_eq!(
        helps,
        [
            (
                "unknown-setting",
                "remove it; docs/guide/content.md lists the fields of posts and pages"
            ),
            (
                "missing-setting",
                "add `author` to the front matter; docs/guide/content.md lists the fields"
            ),
        ]
    );
}

#[test]
fn yaml_front_matter_must_be_a_mapping() {
    for text in ["---\n- a\n---\n", "---\njust text\n---\n"] {
        let found = problems(POST, "item", text.as_bytes());
        assert_eq!(found[0].code.as_str(), "wrong-type", "{found:?}");
        assert!(
            found[0]
                .message
                .starts_with("the front matter must be a table")
        );
        let help = found[0].help.as_deref().unwrap_or_default();
        assert!(help.contains("on its own line"), "{help}");
    }
}
