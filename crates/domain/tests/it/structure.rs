//! Permalink structures, segments, page sizes, and the site's permalink settings
//! (specs/014-permalinks-url-resolution data-model.md `Segment`, `Token`, `Structure`,
//! `PerPage`, `Permalinks`).

use std::collections::BTreeSet;

use domain::address::{Part, PerPage, Permalinks, Segment, Structure, Token};
use domain::configuration::InvalidValue;
use domain::content::{
    ContentKind, ContentType, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName, TypeSlug,
};

type TestResult = Result<(), InvalidValue>;

fn reason(text: &str) -> String {
    match Structure::parse(text) {
        Err(InvalidValue::BadStructure { reason }) => reason,
        other => format!("{other:?}"),
    }
}

#[test]
fn a_segment_is_ascii_lowercase_letters_digits_and_hyphens_but_not_a_year() {
    for valid in [
        "category",
        "a",
        "x-1",
        "2026-a",
        "202",
        "20261",
        &"a".repeat(100),
    ] {
        assert_eq!(
            Segment::new(valid).map(|s| s.as_str().to_owned()),
            Ok(valid.to_owned())
        );
    }
    assert_eq!(Segment::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        Segment::new(&"a".repeat(101)),
        Err(InvalidValue::TooLong {
            max: 100,
            found: 101
        })
    );
    for invalid in ["Blog", "café", "a_b", "a b", "2026"] {
        assert!(
            matches!(Segment::new(invalid), Err(InvalidValue::Malformed { .. })),
            "{invalid}"
        );
    }
    assert_eq!(
        Segment::new("tag").map(|s| s.to_string()),
        Ok("tag".to_owned())
    );
}

#[test]
fn wordpress_structures_parse_and_write_back() -> TestResult {
    for written in [
        "/{year}/{month}/{day}/{slug}/",
        "/{year}/{month}/{slug}/",
        "/{slug}/",
        "/{category}/{slug}/",
        "/archives/{author}/{slug}/",
        "/blog/{year}/{slug}/",
    ] {
        assert_eq!(Structure::parse(written)?.to_string(), written);
    }
    let structure = Structure::parse("/blog/{year}/{slug}/")?;
    assert_eq!(
        structure.parts(),
        [
            Part::Literal(Segment::new("blog")?),
            Part::Token(Token::Year),
            Part::Token(Token::Slug)
        ]
    );
    assert!(structure.has(Token::Year));
    assert!(!structure.has(Token::Category));
    assert_eq!(
        Structure::default().to_string(),
        "/{year}/{month}/{day}/{slug}/"
    );
    assert_eq!(
        Structure::under(Segment::new("recipes")?).to_string(),
        "/recipes/{slug}/"
    );
    Ok(())
}

#[test]
fn every_structure_that_cannot_name_each_item_is_refused_with_its_reason() {
    let cases = [
        ("{slug}/", "must start and end with `/`"),
        ("/{slug}", "must start and end with `/`"),
        ("/", "must start and end with `/`"),
        ("/a//{slug}/", "has an empty segment"),
        (
            "/{title}/{slug}/",
            "has an unknown token `{title}`; use one of {year}, {month}, {day}, {slug}, {author}, {category}",
        ),
        ("/{year}/{year}/{slug}/", "has `{year}` more than once"),
        (
            "/{year}/{month}/",
            "has no `{slug}`, so it cannot name each item",
        ),
        ("/blog/", "has no `{slug}`, so it cannot name each item"),
        ("/{slug}/{year}/", "must have `{slug}` as its last token"),
        ("/{month}/{slug}/", "needs `{year}` before `{month}`"),
        ("/{month}/{year}/{slug}/", "needs `{year}` before `{month}`"),
        ("/{year}/{day}/{slug}/", "needs `{month}` before `{day}`"),
        (
            "/{day}/{month}/{year}/{slug}/",
            "needs `{year}` before `{month}`",
        ),
        (
            "/Blog/{slug}/",
            "has a segment `Blog` that must hold only ASCII lowercase letters, digits, and `-`",
        ),
        (
            "/2026/{slug}/",
            "has a segment `2026` that must not be four digits, which is the shape of a year",
        ),
        (
            "/x{slug}/",
            "has a segment `x{slug}` that must hold only ASCII lowercase letters, digits, and `-`",
        ),
    ];
    for (written, expected) in cases {
        assert_eq!(reason(written), expected, "{written}");
    }
    let long = format!("/{}/{{slug}}/", "a".repeat(250));
    assert_eq!(reason(&long), "must be at most 255 characters long");
    let fits = format!("/{}/{{slug}}/", "a".repeat(100));
    assert!(Structure::parse(&fits).is_ok());
}

#[test]
fn a_page_holds_one_to_100_items_and_ten_by_default() {
    for valid in [1, 10, 100] {
        assert_eq!(
            PerPage::new(valid).map(PerPage::get),
            Ok(u8::try_from(valid).unwrap_or(0))
        );
    }
    for invalid in [0, 101, 300] {
        assert_eq!(
            PerPage::new(invalid),
            Err(InvalidValue::OutOfRange { min: 1, max: 100 })
        );
    }
    assert_eq!(PerPage::default().get(), 10);
}

fn declared_type(slug: &str, hierarchical: bool) -> Result<ContentType, InvalidValue> {
    Ok(ContentType::new(
        ContentKind::Custom(TypeSlug::new(slug)?),
        TermName::new(slug)?,
        hierarchical,
    ))
}

fn declared_taxonomy(slug: &str) -> Result<Taxonomy, InvalidValue> {
    Taxonomy::new(
        TaxonomySlug::new(slug)?,
        TermName::new(slug)?,
        false,
        BTreeSet::from([ContentKind::Post]),
    )
}

#[test]
fn permalinks_default_to_wordpress_s_settings() {
    let permalinks = Permalinks::default();
    assert_eq!(
        permalinks.posts.to_string(),
        "/{year}/{month}/{day}/{slug}/"
    );
    assert_eq!(permalinks.category_base.as_str(), "category");
    assert_eq!(permalinks.tag_base.as_str(), "tag");
    assert_eq!(permalinks.author_base.as_str(), "author");
    assert_eq!(permalinks.page_base.as_str(), "page");
    assert_eq!(permalinks.date_base, None);
    assert_eq!(permalinks.per_page.get(), 10);
    assert_eq!(
        permalinks.check(&ContentTypes::default(), &Taxonomies::default()),
        Ok(())
    );
}

#[test]
fn no_two_bases_may_be_equal() -> TestResult {
    let mut same = Permalinks {
        tag_base: Segment::new("category")?,
        ..Permalinks::default()
    };
    let none = ContentTypes::default();
    let built_in = Taxonomies::default();
    assert_eq!(
        same.check(&none, &built_in),
        Err(InvalidValue::SameBase {
            first: "permalinks.category_base".to_owned(),
            second: "permalinks.tag_base".to_owned()
        })
    );
    same.tag_base = Segment::new("tag")?;
    same.date_base = Some(Segment::new("page")?);
    assert_eq!(
        same.check(&none, &built_in),
        Err(InvalidValue::SameBase {
            first: "permalinks.page_base".to_owned(),
            second: "permalinks.date_base".to_owned()
        })
    );
    let types = ContentTypes::new(vec![
        declared_type("recipes", false)?,
        declared_type("docs", true)?.with_address(Some(Segment::new("author")?), None)?,
    ])?;
    assert_eq!(
        Permalinks::default().check(&types, &built_in),
        Err(InvalidValue::SameBase {
            first: "permalinks.author_base".to_owned(),
            second: "types.docs.base".to_owned()
        })
    );
    let audience = declared_taxonomy("audience")?;
    let taxonomies = Taxonomies::new(
        vec![audience.clone().with_base(Some(Segment::new("recipes")?))],
        None,
    )?;
    let recipes = ContentTypes::new(vec![declared_type("recipes", false)?])?;
    assert_eq!(
        Permalinks::default().check(&recipes, &taxonomies),
        Err(InvalidValue::SameBase {
            first: "types.recipes.base".to_owned(),
            second: "taxonomies.audience.base".to_owned()
        })
    );
    let taxonomies = Taxonomies::new(vec![audience.with_base(Some(Segment::new("for")?))], None)?;
    assert_eq!(Permalinks::default().check(&recipes, &taxonomies), Ok(()));
    Ok(())
}

#[test]
fn a_type_whose_slug_cannot_be_a_base_needs_one() -> TestResult {
    let year = ContentTypes::new(vec![declared_type("2026", false)?])?;
    assert!(matches!(
        Permalinks::default().check(&year, &Taxonomies::default()),
        Err(InvalidValue::Malformed { .. })
    ));
    let based = ContentTypes::new(vec![
        declared_type("2026", false)?.with_address(Some(Segment::new("year-2026")?), None)?,
    ])?;
    assert_eq!(
        Permalinks::default().check(&based, &Taxonomies::default()),
        Ok(())
    );
    Ok(())
}

#[test]
fn types_and_taxonomies_keep_their_own_bases_and_structures() -> TestResult {
    let recipes = declared_type("recipes", false)?;
    assert_eq!(recipes.base(), None);
    assert_eq!(recipes.base_name(), "recipes");
    assert_eq!(recipes.permalink(), None);
    let structure = Structure::parse("/food/{year}/{slug}/")?;
    let based = recipes
        .clone()
        .with_address(Some(Segment::new("food")?), Some(structure.clone()))?;
    assert_eq!(based.base_name(), "food");
    assert_eq!(based.base().map(Segment::as_str), Some("food"));
    assert_eq!(based.permalink(), Some(&structure));
    assert_eq!(
        declared_type("docs", true)?.with_address(None, Some(structure)),
        Err(InvalidValue::WrongShape { shape: "dated" })
    );
    assert_eq!(
        recipes.with_address(None, Some(Structure::parse("/{category}/{slug}/")?)),
        Err(InvalidValue::BadStructure {
            reason: "has `{category}`, which is only for posts; categories do not classify recipes"
                .to_owned()
        })
    );
    let audience = declared_taxonomy("audience")?;
    assert_eq!(audience.base(), None);
    assert_eq!(audience.base_name(), "audience");
    let based = audience.with_base(Some(Segment::new("for")?));
    assert_eq!(based.base_name(), "for");
    assert_eq!(based.base().map(Segment::as_str), Some("for"));
    Ok(())
}

#[test]
fn each_kind_has_its_structure() -> TestResult {
    let types = ContentTypes::new(vec![
        declared_type("recipes", false)?,
        declared_type("events", false)?
            .with_address(None, Some(Structure::parse("/on/{year}/{slug}/")?))?,
        declared_type("docs", true)?,
    ])?;
    let permalinks = Permalinks::default();
    let structure = |slug: &str| -> Option<String> {
        let kind = ContentKind::Custom(TypeSlug::new(slug).ok()?);
        permalinks.structure(kind, &types).map(|s| s.to_string())
    };
    assert_eq!(
        permalinks
            .structure(ContentKind::Post, &types)
            .map(|s| s.to_string()),
        Some("/{year}/{month}/{day}/{slug}/".to_owned())
    );
    assert_eq!(permalinks.structure(ContentKind::Page, &types), None);
    assert_eq!(structure("recipes"), Some("/recipes/{slug}/".to_owned()));
    assert_eq!(structure("events"), Some("/on/{year}/{slug}/".to_owned()));
    assert_eq!(structure("docs"), None);
    assert_eq!(structure("unknown"), None);
    Ok(())
}

#[test]
fn each_taxonomy_has_its_archive_base() -> TestResult {
    let taxonomies = Taxonomies::new(
        vec![
            declared_taxonomy("audience")?.with_base(Some(Segment::new("for")?)),
            declared_taxonomy("genre")?,
        ],
        None,
    )?;
    let permalinks = Permalinks {
        category_base: Segment::new("topics")?,
        ..Permalinks::default()
    };
    let base = |slug: &str| -> Option<String> {
        let slug = TaxonomySlug::new(slug).ok()?;
        Some(permalinks.taxonomy_base(&slug, &taxonomies).to_owned())
    };
    assert_eq!(base("categories"), Some("topics".to_owned()));
    assert_eq!(base("tags"), Some("tag".to_owned()));
    assert_eq!(base("audience"), Some("for".to_owned()));
    assert_eq!(base("genre"), Some("genre".to_owned()));
    assert_eq!(base("unknown"), Some("unknown".to_owned()));
    Ok(())
}
