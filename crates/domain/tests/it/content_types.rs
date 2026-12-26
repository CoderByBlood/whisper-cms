//! Content kinds and the site's content types (specs/013-custom-content-types data-model.md
//! `TypeSlug`, `ContentKind`, `ContentType`, `ContentTypes`).

use domain::configuration::InvalidValue;
use domain::content::{ContentKind, ContentType, ContentTypes, TermName, TypeSlug};

fn slug(text: &str) -> Option<TypeSlug> {
    TypeSlug::new(text).ok()
}

fn custom(text: &str, hierarchical: bool) -> Option<ContentType> {
    let name = TermName::new(text).ok()?;
    Some(ContentType::new(
        ContentKind::Custom(slug(text)?),
        name,
        hierarchical,
    ))
}

#[test]
fn a_type_slug_is_ascii_lowercase_letters_digits_and_single_hyphens() {
    for valid in ["recipes", "a", "docs-2", "x1-y2-z3", &"a".repeat(32)] {
        assert_eq!(
            slug(valid).map(|s| s.as_str().to_owned()),
            Some(valid.to_owned())
        );
    }
    assert_eq!(TypeSlug::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        TypeSlug::new(&"a".repeat(33)),
        Err(InvalidValue::TooLong { max: 32, found: 33 })
    );
    assert_eq!(TypeSlug::new("café"), Err(InvalidValue::NotAscii));
    for invalid in ["Recipes", "two words", "a--b", "-a", "a-", "a_b"] {
        assert!(
            matches!(TypeSlug::new(invalid), Err(InvalidValue::Slug { .. })),
            "{invalid}"
        );
    }
}

#[test]
fn posts_pages_and_taxonomies_are_reserved() {
    for reserved in ["posts", "pages", "taxonomies", "patterns"] {
        assert_eq!(slug(reserved).map(|s| s.is_reserved()), Some(true));
    }
    assert_eq!(slug("recipes").map(|s| s.is_reserved()), Some(false));
}

#[test]
fn a_type_slug_shows_and_debugs_as_its_text() {
    let recipes = slug("recipes");
    assert_eq!(recipes.map(|s| s.to_string()), Some("recipes".to_owned()));
    assert_eq!(
        recipes.map(|s| format!("{s:?}")),
        Some("TypeSlug(\"recipes\")".to_owned())
    );
}

#[test]
fn kinds_order_posts_pages_then_custom_kinds_by_slug() {
    let (Some(docs), Some(recipes), Some(recipe)) = (slug("docs"), slug("recipes"), slug("recipe"))
    else {
        panic!("valid slugs");
    };
    let mut kinds = vec![
        ContentKind::Custom(recipes),
        ContentKind::Page,
        ContentKind::Custom(docs),
        ContentKind::Custom(recipe),
        ContentKind::Post,
    ];
    kinds.sort();
    assert_eq!(
        kinds,
        [
            ContentKind::Post,
            ContentKind::Page,
            ContentKind::Custom(docs),
            ContentKind::Custom(recipe),
            ContentKind::Custom(recipes),
        ]
    );
}

#[test]
fn a_kind_names_its_folder() {
    let recipes = slug("recipes").map(ContentKind::Custom);
    assert_eq!(ContentKind::Post.folder(), "posts");
    assert_eq!(ContentKind::Page.folder(), "pages");
    assert_eq!(ContentKind::Post.name(), "post");
    assert_eq!(ContentKind::Page.name(), "page");
    assert_eq!(recipes.as_ref().map(ContentKind::folder), Some("recipes"));
    assert_eq!(recipes.as_ref().map(ContentKind::name), Some("recipes"));
}

#[test]
fn a_site_without_declarations_has_posts_and_pages() {
    let types = ContentTypes::default();
    assert_eq!(
        types.kinds().collect::<Vec<_>>(),
        [ContentKind::Post, ContentKind::Page]
    );
    assert_eq!(types.is_hierarchical(ContentKind::Post), Some(false));
    assert_eq!(types.is_hierarchical(ContentKind::Page), Some(true));
    assert_eq!(
        types.get(ContentKind::Post).map(|t| t.name().as_str()),
        Some("Posts")
    );
    assert_eq!(
        types.get(ContentKind::Page).map(|t| t.name().as_str()),
        Some("Pages")
    );
    assert_eq!(types.kind_of("posts"), Some(ContentKind::Post));
    assert_eq!(types.kind_of("pages"), Some(ContentKind::Page));
    assert_eq!(types.kind_of("recipes"), None);
    assert_eq!(types.kind_of("Posts"), None);
    assert_eq!(types.declared().count(), 0);
}

#[test]
fn declared_types_come_after_the_built_ins_by_slug() {
    let declared = [custom("recipes", false), custom("docs", true)]
        .into_iter()
        .collect::<Option<Vec<_>>>();
    let types = declared.map(ContentTypes::new);
    let Some(Ok(types)) = types else {
        panic!("valid types: {types:?}");
    };
    let (Some(docs), Some(recipes)) = (slug("docs"), slug("recipes")) else {
        panic!("valid slugs");
    };
    assert_eq!(
        types.kinds().collect::<Vec<_>>(),
        [
            ContentKind::Post,
            ContentKind::Page,
            ContentKind::Custom(docs),
            ContentKind::Custom(recipes),
        ]
    );
    assert_eq!(types.kind_of("recipes"), Some(ContentKind::Custom(recipes)));
    assert_eq!(types.kind_of("events"), None);
    assert_eq!(types.is_hierarchical(ContentKind::Custom(docs)), Some(true));
    assert_eq!(
        types.is_hierarchical(ContentKind::Custom(recipes)),
        Some(false)
    );
    let unknown = slug("events").map(ContentKind::Custom);
    assert_eq!(unknown.and_then(|kind| types.is_hierarchical(kind)), None);
    assert_eq!(
        types.declared().map(ContentType::kind).collect::<Vec<_>>(),
        [ContentKind::Custom(docs), ContentKind::Custom(recipes)]
    );
    let recipe_type = types.get(ContentKind::Custom(recipes));
    assert_eq!(recipe_type.map(|t| t.name().as_str()), Some("recipes"));
    assert_eq!(recipe_type.map(ContentType::hierarchical), Some(false));
}

#[test]
fn reserved_repeated_built_in_or_too_many_types_are_refused() {
    let reserved = custom("taxonomies", false).map(|t| ContentTypes::new(vec![t]));
    assert_eq!(
        reserved,
        Some(Err(InvalidValue::ReservedType {
            slug: "taxonomies".to_owned()
        }))
    );
    let built_in = TermName::new("Posts")
        .ok()
        .map(|name| ContentTypes::new(vec![ContentType::new(ContentKind::Post, name, false)]));
    assert_eq!(
        built_in,
        Some(Err(InvalidValue::ReservedType {
            slug: "posts".to_owned()
        }))
    );
    let twice = custom("docs", true)
        .zip(custom("docs", false))
        .map(|(a, b)| ContentTypes::new(vec![a, b]));
    assert_eq!(twice, Some(Err(InvalidValue::Duplicate)));
    let many = (0..=ContentTypes::MAX_DECLARED)
        .map(|n| custom(&format!("t{n}"), false))
        .collect::<Option<Vec<_>>>()
        .map(ContentTypes::new);
    assert_eq!(
        many,
        Some(Err(InvalidValue::TooMany {
            max: ContentTypes::MAX_DECLARED
        }))
    );
    let most = (0..ContentTypes::MAX_DECLARED)
        .map(|n| custom(&format!("t{n}"), false))
        .collect::<Option<Vec<_>>>()
        .map(ContentTypes::new);
    assert!(matches!(most, Some(Ok(_))));
}
