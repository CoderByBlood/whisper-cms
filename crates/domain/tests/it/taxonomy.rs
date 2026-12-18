//! Contract tests of the taxonomy and term values (specs/012-taxonomies data-model.md
//! `domain::content`).

use std::collections::BTreeSet;

use domain::configuration::InvalidValue;
use domain::content::{
    ContentKind, RESERVED_FIELDS, Taxonomies, Taxonomy, TaxonomySlug, Term, TermDescription,
    TermId, TermName, TermPath,
};

type TestResult = Result<(), InvalidValue>;

fn kinds(list: &[ContentKind]) -> BTreeSet<ContentKind> {
    list.iter().copied().collect()
}

fn declared(
    slug: &str,
    hierarchical: bool,
    list: &[ContentKind],
) -> Result<Taxonomy, InvalidValue> {
    Taxonomy::new(
        TaxonomySlug::new(slug)?,
        TermName::new(format!("The {slug}"))?,
        hierarchical,
        kinds(list),
    )
}

#[test]
fn taxonomy_slugs_are_slugs_of_at_most_32_characters() -> TestResult {
    assert_eq!(TaxonomySlug::new("series")?.as_str(), "series");
    assert_eq!(TaxonomySlug::categories().as_str(), "categories");
    assert_eq!(TaxonomySlug::tags().as_str(), "tags");
    assert_eq!(TaxonomySlug::new("a".repeat(32))?.as_str().len(), 32);
    assert_eq!(
        TaxonomySlug::new("a".repeat(33)),
        Err(InvalidValue::TooLong { max: 32, found: 33 })
    );
    assert!(matches!(
        TaxonomySlug::new("Series"),
        Err(InvalidValue::Slug { .. })
    ));
    assert_eq!(TaxonomySlug::new(""), Err(InvalidValue::Empty));
    assert_eq!(TaxonomySlug::new("series")?.to_string(), "series");
    Ok(())
}

#[test]
fn the_built_in_taxonomies_classify_posts() {
    let categories = Taxonomy::categories();
    assert_eq!(categories.slug(), &TaxonomySlug::categories());
    assert_eq!(categories.name().as_str(), "Categories");
    assert!(categories.hierarchical());
    assert_eq!(categories.kinds(), &kinds(&[ContentKind::Post]));
    assert!(categories.classifies(ContentKind::Post));
    assert!(!categories.classifies(ContentKind::Page));
    let tags = Taxonomy::tags();
    assert_eq!(tags.slug(), &TaxonomySlug::tags());
    assert_eq!(tags.name().as_str(), "Tags");
    assert!(!tags.hierarchical());
    assert_eq!(tags.kinds(), &kinds(&[ContentKind::Post]));
}

#[test]
fn a_taxonomy_classifies_at_least_one_kind() -> TestResult {
    let audience = declared("audience", false, &[ContentKind::Post, ContentKind::Page])?;
    assert!(audience.classifies(ContentKind::Page));
    assert_eq!(audience.name().as_str(), "The audience");
    assert_eq!(
        declared("audience", false, &[]),
        Err(InvalidValue::TooFew { min: 1 })
    );
    Ok(())
}

#[test]
fn a_site_has_the_built_ins_then_its_declared_taxonomies_by_slug() -> TestResult {
    let none = Taxonomies::default();
    let slugs = |set: &Taxonomies| -> Vec<String> {
        set.iter().map(|t| t.slug().as_str().to_owned()).collect()
    };
    assert_eq!(slugs(&none), ["categories", "tags"]);
    assert_eq!(none.default_category(), None);
    assert_eq!(none.declared().count(), 0);
    let site = Taxonomies::new(
        vec![
            declared("series", true, &[ContentKind::Post])?,
            declared("audience", false, &[ContentKind::Post, ContentKind::Page])?,
        ],
        Some(TermPath::new("news/general")?),
    )?;
    assert_eq!(slugs(&site), ["categories", "tags", "audience", "series"]);
    assert_eq!(
        site.declared()
            .map(|t| t.slug().as_str())
            .collect::<Vec<_>>(),
        ["audience", "series"]
    );
    assert_eq!(
        site.default_category().map(TermPath::as_str),
        Some("news/general")
    );
    assert_eq!(
        site.get(&TaxonomySlug::new("series")?)
            .map(Taxonomy::hierarchical),
        Some(true)
    );
    assert_eq!(site.get(&TaxonomySlug::new("topics")?), None);
    let for_pages: Vec<&str> = site
        .for_kind(ContentKind::Page)
        .map(|t| t.slug().as_str())
        .collect();
    assert_eq!(for_pages, ["audience"]);
    assert_eq!(site.for_kind(ContentKind::Post).count(), 4);
    Ok(())
}

#[test]
fn built_in_and_front_matter_names_cannot_be_declared() -> TestResult {
    assert!(RESERVED_FIELDS.contains(&"title"));
    assert!(RESERVED_FIELDS.contains(&"parent"));
    for name in [
        "categories",
        "tags",
        "title",
        "slug",
        "status",
        "author",
        "date",
        "updated",
        "excerpt",
        "sticky",
        "parent",
    ] {
        assert!(TaxonomySlug::new(name)?.is_reserved(), "{name}");
        let refused = Taxonomies::new(vec![declared(name, false, &[ContentKind::Post])?], None);
        assert_eq!(
            refused,
            Err(InvalidValue::ReservedTaxonomy {
                slug: name.to_owned()
            }),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn other_slugs_are_not_reserved() -> TestResult {
    for name in [
        "series",
        "audience",
        "category",
        "tag",
        "titles",
        "featured-image",
    ] {
        assert!(!TaxonomySlug::new(name)?.is_reserved(), "{name}");
    }
    Ok(())
}

#[test]
fn a_site_declares_at_most_32_taxonomies() -> TestResult {
    let many = |count: usize| -> Result<Vec<Taxonomy>, InvalidValue> {
        (0..count)
            .map(|at| declared(&format!("t{at}"), false, &[ContentKind::Post]))
            .collect()
    };
    assert_eq!(Taxonomies::new(many(32)?, None)?.declared().count(), 32);
    assert_eq!(
        Taxonomies::new(many(33)?, None),
        Err(InvalidValue::TooMany {
            max: Taxonomies::MAX_DECLARED
        })
    );
    Ok(())
}

#[test]
fn term_paths_are_up_to_ten_slugs() -> TestResult {
    let path = TermPath::new("guides/rust/async")?;
    assert_eq!(path.as_str(), "guides/rust/async");
    assert_eq!(path.depth(), 3);
    assert_eq!(path.last(), "async");
    assert_eq!(
        path.parent().map(|p| p.as_str().to_owned()),
        Some("guides/rust".to_owned())
    );
    assert_eq!(TermPath::new("guides")?.parent(), None);
    assert_eq!(TermPath::new("guides")?.last(), "guides");
    assert!(path.is_within(&TermPath::new("guides")?));
    assert!(path.is_within(&path));
    assert!(!path.is_within(&TermPath::new("guide")?));
    assert!(!TermPath::new("guides")?.is_within(&path));
    assert_eq!(path.to_string(), "guides/rust/async");
    let ten = ["a"; 10].join("/");
    assert_eq!(TermPath::new(&ten)?.depth(), TermPath::MAX_DEPTH);
    assert_eq!(
        TermPath::new(&format!("{ten}/a")),
        Err(InvalidValue::TooDeep { max: 10 })
    );
    assert_eq!(TermPath::new(""), Err(InvalidValue::Empty));
    for bad in ["Guides", "a//b", "/a", "a/", "a b"] {
        assert!(
            matches!(TermPath::new(bad), Err(InvalidValue::Slug { .. })),
            "{bad:?}"
        );
    }
    assert_eq!(TermPath::new("cafe\u{301}")?.as_str(), "caf\u{e9}");
    Ok(())
}

#[test]
fn term_identities_order_by_taxonomy_then_path() -> TestResult {
    let id = |taxonomy: &str, path: &str| -> Result<TermId, InvalidValue> {
        Ok(TermId::new(
            TaxonomySlug::new(taxonomy)?,
            TermPath::new(path)?,
        ))
    };
    let rust = id("categories", "guides/rust")?;
    assert_eq!(rust.taxonomy().as_str(), "categories");
    assert_eq!(rust.path().as_str(), "guides/rust");
    assert_eq!(rust.to_string(), "categories:guides/rust");
    assert!(id("categories", "guides")? < rust);
    assert!(rust < id("categories", "news")?);
    assert!(id("categories", "z")? < id("tags", "a")?);
    Ok(())
}

#[test]
fn term_names_and_descriptions_follow_the_title_and_excerpt_rules() -> TestResult {
    assert_eq!(TermName::new("Rust")?.as_str(), "Rust");
    assert_eq!(TermName::new(""), Err(InvalidValue::Empty));
    assert_eq!(TermName::new("a\nb"), Err(InvalidValue::ControlCharacter));
    assert!(matches!(
        TermName::new("x".repeat(201)),
        Err(InvalidValue::TooLong { max: 200, .. })
    ));
    assert_eq!(
        TermDescription::new(" Two\r\nlines ")?.as_str(),
        "Two\nlines"
    );
    assert!(matches!(
        TermDescription::new("x".repeat(1001)),
        Err(InvalidValue::TooLong { max: 1000, .. })
    ));
    assert_eq!(TermDescription::new("  "), Err(InvalidValue::Empty));
    Ok(())
}

#[test]
fn a_term_is_defined_with_a_name_or_named_by_its_slug() -> TestResult {
    let id = TermId::new(TaxonomySlug::categories(), TermPath::new("guides/rust")?);
    let defined = Term::defined(
        id.clone(),
        TermName::new("Rust")?,
        Some(TermDescription::new("About Rust.")?),
    );
    assert_eq!(defined.id(), &id);
    assert_eq!(defined.name().as_str(), "Rust");
    assert_eq!(
        defined.description().map(TermDescription::as_str),
        Some("About Rust.")
    );
    assert!(defined.is_defined());
    let used = Term::undefined(id.clone());
    assert_eq!(used.name().as_str(), "rust");
    assert_eq!(used.description(), None);
    assert!(!used.is_defined());
    Ok(())
}
