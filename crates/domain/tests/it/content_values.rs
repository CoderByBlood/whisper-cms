//! Contract tests of the content values (specs/009-posts-and-pages data-model.md
//! `domain::content`).

use domain::configuration::InvalidValue;
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentStatus, ContentTitle, Excerpt, FeaturedImage, Slug,
};
use domain::policy::{ItemKind, Status};

type TestResult = Result<(), InvalidValue>;

#[test]
fn kinds_have_folders_and_names() {
    assert_eq!(ContentKind::ALL, [ContentKind::Post, ContentKind::Page]);
    assert_eq!(ContentKind::Post.folder(), "posts");
    assert_eq!(ContentKind::Page.folder(), "pages");
    assert_eq!(ContentKind::Post.name(), "post");
    assert_eq!(ContentKind::Page.name(), "page");
    assert_eq!(ContentKind::from_folder("pages"), Some(ContentKind::Page));
    assert_eq!(ContentKind::from_folder("posts"), Some(ContentKind::Post));
    assert_eq!(ContentKind::from_folder("Posts"), None);
    assert_eq!(ItemKind::from(ContentKind::Post), ItemKind::Post);
    assert_eq!(ItemKind::from(ContentKind::Page), ItemKind::Page);
}

#[test]
fn content_paths_are_kept_in_composed_form() -> TestResult {
    let composed = ContentPath::new("caf\u{e9}/menu")?;
    let decomposed = ContentPath::new("cafe\u{301}/menu")?;
    assert_eq!(composed, decomposed);
    assert_eq!(decomposed.as_str(), "caf\u{e9}/menu");
    assert_eq!(decomposed.name(), "menu");
    assert_eq!(ContentPath::new("about")?.name(), "about");
    for bad in ["", "../x", "a//b", "/a", "a\\b", "a:b", ".git/x", "a/"] {
        assert!(ContentPath::new(bad).is_err(), "{bad:?}");
    }
    Ok(())
}

#[test]
fn an_identity_names_its_file() -> TestResult {
    let id = ContentId::new(ContentKind::Page, ContentPath::new("about/team")?);
    assert_eq!(id.to_string(), "content/pages/about/team.md");
    assert_eq!(id.kind(), ContentKind::Page);
    assert_eq!(id.path().as_str(), "about/team");
    let post = ContentId::new(ContentKind::Post, ContentPath::new("z")?);
    assert!(post < id, "posts come before pages");
    Ok(())
}

#[test]
fn titles_are_one_line_of_at_most_200_characters() -> TestResult {
    assert_eq!(ContentTitle::new("Hello, world")?.as_str(), "Hello, world");
    assert!(ContentTitle::new("é".repeat(200)).is_ok());
    assert_eq!(
        ContentTitle::new("é".repeat(201)),
        Err(InvalidValue::TooLong {
            max: 200,
            found: 201
        })
    );
    assert_eq!(ContentTitle::new(""), Err(InvalidValue::Empty));
    for bad in ["a\nb", "a\u{2028}b", "a\u{1b}b"] {
        assert_eq!(ContentTitle::new(bad), Err(InvalidValue::ControlCharacter));
    }
    assert_eq!(
        ContentTitle::new(" a"),
        Err(InvalidValue::SurroundingWhitespace)
    );
    Ok(())
}

#[test]
fn slugs_are_lowercase_letters_and_digits_of_any_script() -> TestResult {
    for good in [
        "hello-world",
        "2026",
        "a",
        "привет-мир",
        "日本語",
        "हिन्दी",
        "ελληνικά-σ",
        "caf\u{e9}",
    ] {
        assert_eq!(Slug::new(good)?.as_str(), good);
    }
    assert!(Slug::new("a".repeat(100)).is_ok());
    assert_eq!(
        Slug::new("a".repeat(101)),
        Err(InvalidValue::TooLong {
            max: 100,
            found: 101
        })
    );
    assert_eq!(Slug::new(""), Err(InvalidValue::Empty));
    Ok(())
}

#[test]
fn refused_slugs_suggest_a_valid_one() -> TestResult {
    let cases = [
        ("Hello World", Some("hello-world")),
        ("a--b", Some("a-b")),
        ("-a", Some("a")),
        ("a-", Some("a")),
        ("Ünïcode Straße", Some("ünïcode-straße")),
        ("cafe\u{301}", Some("caf\u{e9}")),
        ("a_b.c", Some("a-b-c")),
        ("\u{301}a", Some("a")),
        ("!!!", None),
        ("𝐀", None),
    ];
    for (text, suggestion) in cases {
        let expected = suggestion.map(Slug::new).transpose()?;
        assert_eq!(
            Slug::new(text),
            Err(InvalidValue::Slug {
                suggestion: expected.clone()
            }),
            "{text:?}"
        );
        assert_eq!(Slug::suggest(text), expected, "{text:?}");
    }
    assert_eq!(
        Slug::suggest(&"Ab ".repeat(60)).map(|s| s.as_str().chars().count()),
        Some(100)
    );
    Ok(())
}

#[test]
fn a_file_name_gives_the_default_slug() -> TestResult {
    assert_eq!(Slug::from_file_name("hello")?, Slug::new("hello")?);
    assert_eq!(
        Slug::from_file_name("cafe\u{301}")?,
        Slug::new("caf\u{e9}")?
    );
    assert!(matches!(
        Slug::from_file_name("Hello World"),
        Err(InvalidValue::Slug { .. })
    ));
    Ok(())
}

#[test]
fn statuses_are_draft_published_scheduled_or_private() -> TestResult {
    assert_eq!(ContentStatus::default(), ContentStatus::Draft);
    let names = ContentStatus::ALL.map(ContentStatus::as_str);
    assert_eq!(names, ["draft", "published", "scheduled", "private"]);
    for status in ContentStatus::ALL {
        assert_eq!(ContentStatus::parse(status.as_str())?, status);
    }
    for refused in ["Draft", "pending", "", " draft"] {
        assert_eq!(ContentStatus::parse(refused), Err(InvalidValue::Status));
    }
    assert_eq!(
        InvalidValue::Status.to_string(),
        "must be `draft`, `published`, `scheduled`, or `private`"
    );
    assert_eq!(
        ContentStatus::ALL.map(Status::from),
        [
            Status::Draft,
            Status::Published,
            Status::Scheduled,
            Status::Private
        ]
    );
    Ok(())
}

#[test]
fn scheduled_items_and_published_or_private_posts_need_a_date() {
    let needs = |kind| ContentStatus::ALL.map(|status| status.needs_date(kind));
    assert_eq!(needs(ContentKind::Post), [false, true, true, true]);
    assert_eq!(needs(ContentKind::Page), [false, false, true, false]);
    assert_eq!(
        InvalidValue::StatusNeedsDate {
            status: "scheduled"
        }
        .to_string(),
        "is required when `status` is `scheduled`"
    );
}

#[test]
fn excerpts_are_trimmed_plain_text() -> TestResult {
    assert_eq!(Excerpt::new("  one\r\ntwo \n")?.as_str(), "one\ntwo");
    assert!(Excerpt::new("é".repeat(1000)).is_ok());
    assert_eq!(
        Excerpt::new("é".repeat(1001)),
        Err(InvalidValue::TooLong {
            max: 1000,
            found: 1001
        })
    );
    assert_eq!(Excerpt::new(" \n "), Err(InvalidValue::Empty));
    assert_eq!(Excerpt::new("a\tb"), Err(InvalidValue::ControlCharacter));
    Ok(())
}

#[test]
fn featured_images_are_media_paths_or_https_addresses() -> TestResult {
    let media = FeaturedImage::parse("2026/photo.jpg")?;
    assert!(matches!(&media, FeaturedImage::Media(path) if path.as_str() == "2026/photo.jpg"));
    assert_eq!(media.as_str(), "2026/photo.jpg");
    let address = FeaturedImage::parse("https://cdn.example.com/a.png?w=1")?;
    assert!(matches!(address, FeaturedImage::Address(_)));
    assert_eq!(address.as_str(), "https://cdn.example.com/a.png?w=1");
    for bad in ["../secret.png", "/etc/passwd", "a\\b.png", "", "a b.png "] {
        assert!(FeaturedImage::parse(bad).is_err(), "{bad:?}");
    }
    assert_eq!(
        FeaturedImage::parse("http://example.com/a.png"),
        Err(InvalidValue::Scheme {
            allowed: &["https"]
        })
    );
    assert_eq!(
        FeaturedImage::parse("https://user:pw@example.com/a.png"),
        Err(InvalidValue::Credentials)
    );
    assert_eq!(
        FeaturedImage::parse("https://"),
        Err(InvalidValue::FeaturedImage)
    );
    assert_eq!(
        FeaturedImage::parse(" https://example.com/a.png"),
        Err(InvalidValue::FeaturedImage)
    );
    assert_eq!(
        FeaturedImage::parse(&format!("https://example.com/{}", "a".repeat(2048))),
        Err(InvalidValue::TooLong {
            max: 2048,
            found: 2068
        })
    );
    assert!(InvalidValue::FeaturedImage.to_string().contains("media/"));
    Ok(())
}

#[test]
fn messages_never_echo_the_value() {
    let messages = [
        InvalidValue::Slug { suggestion: None }.to_string(),
        InvalidValue::Date.to_string(),
        InvalidValue::NoSuchLocalTime.to_string(),
        InvalidValue::AmbiguousLocalTime.to_string(),
        InvalidValue::UpdatedBeforeDate.to_string(),
        InvalidValue::UpdatedWithoutDate.to_string(),
        InvalidValue::StatusNeedsDate {
            status: "published",
        }
        .to_string(),
    ];
    assert!(messages.iter().all(|m| !m.is_empty()));
}

#[test]
fn an_item_lists_at_most_100_distinct_terms_a_taxonomy() -> TestResult {
    use domain::content::{Assignments, TaxonomySlug, TermPath};
    let paths = |count: usize| -> Result<Vec<TermPath>, InvalidValue> {
        (0..count)
            .map(|at| TermPath::new(&format!("t{at}")))
            .collect()
    };
    let tags = TaxonomySlug::tags();
    let categories = TaxonomySlug::categories();
    let none = Assignments::default();
    assert!(none.is_empty());
    assert_eq!(none.get(&tags), []);
    let listed = none
        .with(tags.clone(), paths(Assignments::MAX_TERMS)?)?
        .with(
            categories.clone(),
            vec![TermPath::new("news")?, TermPath::new("guides/rust")?],
        )?;
    assert_eq!(listed.get(&tags).len(), 100);
    let order: Vec<&str> = listed.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(order, ["categories", "tags"]);
    let written: Vec<&str> = listed
        .get(&categories)
        .iter()
        .map(TermPath::as_str)
        .collect();
    assert_eq!(
        written,
        ["news", "guides/rust"],
        "the order written is kept"
    );
    let emptied = listed.clone().with(tags.clone(), Vec::new())?;
    assert_eq!(emptied.get(&tags), []);
    assert_eq!(emptied.iter().count(), 1);
    assert_eq!(
        Assignments::default().with(tags.clone(), paths(101)?),
        Err(InvalidValue::TooMany { max: 100 })
    );
    assert_eq!(
        Assignments::default().with(tags, vec![TermPath::new("a")?, TermPath::new("a")?]),
        Err(InvalidValue::Duplicate)
    );
    Ok(())
}
