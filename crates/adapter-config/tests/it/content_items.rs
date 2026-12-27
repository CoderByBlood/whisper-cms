//! Content files read with the real TOML and YAML parsers: the same item from either format,
//! whatever the spacing and comments (FR-002, FR-003).

use std::path::Path;

use adapter_config::DocumentFrontMatter;
use application::content::{ContentFile, FrontMatterFormat, validate_content_file};
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentKind, ContentPath, ContentTitle};
use domain::media::{Alt, MediaText};

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn read(kind: ContentKind, text: &str) -> ContentFile {
    let id = ContentId::new(kind, ContentPath::new("2026/hello").unwrap());
    validate_content_file(
        &id,
        Path::new("/site/content/posts/2026/hello.md"),
        text.as_bytes(),
        &DocumentFrontMatter,
        application::content::SiteRules {
            zone: &TimeZoneName::parse("Europe/Paris").unwrap(),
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
    )
    .unwrap()
}

const TOML: &str = r#"+++
title = "Hello, world"
slug = "hello-world"
status = "published"
author = "ana"
date = 2026-12-17T08:30:00Z
updated = 2026-12-18T00:00:00Z
excerpt = """
First line.
Second line."""
featured_image = "2026/photo.jpg"
sticky = true
+++
# Hello

The body.
"#;

const YAML: &str = "---
title: Hello, world
slug: hello-world
status: published
author: ana
date: 2026-12-17T08:30:00Z
updated: 2026-12-18T00:00:00Z
excerpt: |-
  First line.
  Second line.
featured_image: 2026/photo.jpg
sticky: true
---
# Hello

The body.
";

const SPACED_TOML: &str = r#"+++
# A comment.
sticky=true
featured_image   =   "2026/photo.jpg"

excerpt = "First line.\nSecond line."   # trailing
updated = 2026-12-18T00:00:00Z
date = 2026-12-17 08:30:00Z
author = 'ana'
status = "published"
slug = "hello-world"
title = "Hello, world"
+++   
# Hello

The body.
"#;

const SPACED_YAML: &str = "---\r
# A comment.\r
sticky:   true\r
featured_image: \"2026/photo.jpg\"   # trailing\r
excerpt: \"First line.\\nSecond line.\"\r
updated: 2026-12-18T00:00:00Z\r
date: 2026-12-17 08:30:00Z\r
author: 'ana'\r
status: published\r
slug: hello-world\r
title: 'Hello, world'\r
---\r
# Hello

The body.
";

#[test]
fn both_formats_give_the_same_item() {
    let toml = read(ContentKind::Post, TOML);
    let yaml = read(ContentKind::Post, YAML);
    assert_eq!(toml.format, FrontMatterFormat::Toml);
    assert_eq!(yaml.format, FrontMatterFormat::Yaml);
    assert_eq!(toml.item, yaml.item);
    assert_eq!(toml.body, "# Hello\n\nThe body.\n");
    assert_eq!(toml.body, yaml.body);
    let details = toml.item.details();
    assert_eq!(
        details.excerpt.as_ref().unwrap().as_str(),
        "First line.\nSecond line."
    );
    assert_eq!(
        details.dates.date().unwrap().instant().to_string(),
        "2026-12-17T08:30:00Z"
    );
}

#[test]
fn spacing_order_quotes_and_comments_do_not_matter() {
    let item = read(ContentKind::Post, TOML).item;
    assert_eq!(read(ContentKind::Post, SPACED_TOML).item, item);
    assert_eq!(read(ContentKind::Post, SPACED_YAML).item, item);
}

#[test]
fn a_minimal_page_is_read_from_either_format() {
    let toml = read(
        ContentKind::Page,
        "+++\ntitle = \"About\"\nauthor = \"ana\"\n+++\n",
    );
    let yaml = read(ContentKind::Page, "---\ntitle: About\nauthor: ana\n---\n");
    assert_eq!(toml.item, yaml.item);
    assert_eq!(toml.body, "");
}

/// The `markdown` examples of docs/guide/content.md.
fn examples() -> Vec<&'static str> {
    include_str!("../../../../docs/guide/content.md")
        .split("```markdown\n")
        .skip(1)
        .filter_map(|block| block.split("```\n").next())
        .collect()
}

#[test]
fn the_complete_examples_of_the_documentation_are_valid_and_equal_but_for_their_text() {
    let examples = examples();
    assert_eq!(examples.len(), 2);
    let toml = read(ContentKind::Post, examples[0]);
    let yaml = read(ContentKind::Post, examples[1]);
    assert_eq!(toml.format, FrontMatterFormat::Toml);
    assert_eq!(yaml.format, FrontMatterFormat::Yaml);
    assert_eq!(toml.body, yaml.body);
    assert_eq!(toml.item.details().slug, yaml.item.details().slug);
    assert_eq!(toml.item.details().dates, yaml.item.details().dates);
}

#[test]
fn media_are_read_from_either_format() {
    let toml = r#"+++
title = "A walk"
author = "ana"
featured_image = { file = "library:photos/2026/lake.jpg", alt = "A lake", caption = "In June" }
gallery = [
  { file = "2026/a.jpg", alt = "A boat" },
  { file = "https://example.com/b", decorative = true, width = 40, height = 30 },
]
attachments = ["2026/route.pdf", { file = "library:sounds/birds.mp3", name = "Birds" }]
+++
"#;
    let yaml = "---
title: A walk
author: ana
featured_image:
  file: library:photos/2026/lake.jpg
  alt: A lake
  caption: In June
gallery:
  - file: 2026/a.jpg
    alt: A boat
  - { file: https://example.com/b, decorative: true, width: 40, height: 30 }
attachments:
  - 2026/route.pdf
  - file: library:sounds/birds.mp3
    name: Birds
---
";
    let item = read(ContentKind::Post, toml).item;
    assert_eq!(read(ContentKind::Post, yaml).item, item);
    let details = item.details();
    let image = details.featured_image.as_ref().unwrap();
    assert_eq!(
        image.reference().to_string(),
        "library:photos/2026/lake.jpg"
    );
    assert_eq!(image.alt().text(), Some("A lake"));
    assert_eq!(image.caption().map(MediaText::as_str), Some("In June"));
    let gallery = details.gallery.media();
    assert_eq!(gallery.len(), 2);
    assert_eq!(gallery[1].alt(), &Alt::Decorative);
    assert_eq!(
        (gallery[1].width(), gallery[1].height()),
        (Some(40), Some(30))
    );
    let attachments = details.attachments.media();
    assert_eq!(attachments[0].name(), None);
    assert_eq!(
        attachments[1].name().map(ContentTitle::as_str),
        Some("Birds")
    );
}
