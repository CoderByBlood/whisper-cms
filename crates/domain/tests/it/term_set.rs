//! Contract tests of `TermSet::check`: term definitions, references, and the default category
//! (specs/012-taxonomies contracts/library-api.md, data-model.md `TermSet` and `TermConflict`).

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::InvalidValue;
use domain::content::{
    Assignments, ContentId, ContentItem, ContentKind, ContentPath, ContentSet, ContentStatus,
    ContentTitle, Dates, Details, Page, Post, Slug, Taxonomies, Taxonomy, TaxonomySlug, Term,
    TermConflict, TermCounts, TermId, TermName, TermPath, TermPlace, TermReason, TermSet,
};
use domain::policy::IdentityName;
use proptest::prelude::*;

type TestResult = Result<(), InvalidValue>;

fn path(text: &str) -> Result<TermPath, InvalidValue> {
    TermPath::new(text)
}

fn slug(text: &str) -> Result<TaxonomySlug, InvalidValue> {
    TaxonomySlug::new(text)
}

fn term_id(taxonomy: &str, text: &str) -> Result<TermId, InvalidValue> {
    Ok(TermId::new(slug(taxonomy)?, path(text)?))
}

fn defined(taxonomy: &str, text: &str) -> Result<Term, InvalidValue> {
    let id = term_id(taxonomy, text)?;
    let name = TermName::new(format!("Name of {text}"))?;
    Ok(Term::defined(id, name, None))
}

/// Definitions of `taxonomy`, at the paths given, in that order.
fn file(taxonomy: &str, paths: &[&str]) -> Result<(TaxonomySlug, Vec<Term>), InvalidValue> {
    let terms = paths
        .iter()
        .map(|text| defined(taxonomy, text))
        .collect::<Result<_, _>>()?;
    Ok((slug(taxonomy)?, terms))
}

/// The built-ins, `series` (hierarchical, posts), and `audience` (flat, posts and pages), with
/// `default` as the default category.
fn taxonomies(default: Option<&str>) -> Result<Taxonomies, InvalidValue> {
    let declare = |name: &str, hierarchical: bool, kinds: &[ContentKind]| {
        Taxonomy::new(
            slug(name)?,
            TermName::new(name)?,
            hierarchical,
            kinds.iter().copied().collect(),
        )
    };
    Taxonomies::new(
        vec![
            declare("series", true, &[ContentKind::Post])?,
            declare("audience", false, &[ContentKind::Post, ContentKind::Page])?,
        ],
        default.map(path).transpose()?,
    )
}

/// The terms an item lists: (taxonomy, references).
type Listed<'a> = &'a [(&'a str, &'a [&'a str])];

fn assignments(listed: Listed<'_>) -> Result<Assignments, InvalidValue> {
    listed
        .iter()
        .try_fold(Assignments::default(), |terms, (taxonomy, references)| {
            let references = references
                .iter()
                .map(|text| path(text))
                .collect::<Result<_, _>>()?;
            terms.with(slug(taxonomy)?, references)
        })
}

fn details(name: &str, listed: Listed<'_>) -> Result<Details, InvalidValue> {
    Ok(Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("T")?,
        slug: Slug::new(name)?,
        status: ContentStatus::Draft,
        author: IdentityName::new("ana")?,
        dates: Dates::default(),
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: assignments(listed)?,
    })
}

fn post(name: &str, listed: Listed<'_>) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Post(Post::new(
        ContentKind::Post,
        ContentPath::new(name)?,
        details(name, listed)?,
        false,
    )?))
}

fn page(name: &str, listed: Listed<'_>) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Page(Page::new(
        ContentKind::Page,
        ContentPath::new(&format!("pages/{name}"))?,
        details(name, listed)?,
        None,
    )?))
}

fn set(items: Vec<ContentItem>) -> ContentSet {
    ContentSet::check(items, &[], None).0
}

fn post_id(name: &str) -> Result<ContentId, InvalidValue> {
    Ok(ContentId::new(ContentKind::Post, ContentPath::new(name)?))
}

/// The categories used by most tests: `guides`, `guides/rust`, `guides/rust/async`, `news`, and
/// `news/rust`, whose last slug `rust` is then ambiguous.
fn categories() -> Result<(TaxonomySlug, Vec<Term>), InvalidValue> {
    file(
        "categories",
        &[
            "guides",
            "guides/rust",
            "guides/rust/async",
            "news",
            "news/rust",
        ],
    )
}

fn reference(item: &str, taxonomy: &str, text: &str) -> Result<TermPlace, InvalidValue> {
    Ok(TermPlace::Reference {
        item: post_id(item)?,
        taxonomy: slug(taxonomy)?,
        reference: path(text)?,
    })
}

fn definition(taxonomy: &str, index: usize, text: &str) -> Result<TermPlace, InvalidValue> {
    Ok(TermPlace::Definition {
        taxonomy: slug(taxonomy)?,
        index,
        path: path(text)?,
    })
}

#[test]
fn references_resolve_by_path_or_by_an_unambiguous_slug() -> TestResult {
    let items = set(vec![
        post("a", &[("categories", &["guides/rust", "async"])])?,
        post("b", &[("categories", &["guides"]), ("series", &["part-1"])])?,
    ]);
    let definitions = vec![categories()?, file("series", &["intro", "intro/part-1"])?];
    let (terms, found) = TermSet::check(&taxonomies(None)?, definitions, &items);
    assert_eq!(found, Vec::new());
    assert_eq!(
        terms.item_terms(&post_id("a")?),
        [
            term_id("categories", "guides/rust")?,
            term_id("categories", "guides/rust/async")?
        ]
    );
    assert_eq!(
        terms.item_terms(&post_id("b")?),
        [
            term_id("categories", "guides")?,
            term_id("series", "intro/part-1")?
        ]
    );
    assert_eq!(terms.item_terms(&post_id("none")?), []);
    Ok(())
}

#[test]
fn a_set_lists_each_taxonomy_s_terms_in_path_order() -> TestResult {
    let items = set(vec![post(
        "a",
        &[("tags", &["zebra", "release"]), ("audience", &["experts"])],
    )?]);
    let definitions = vec![file("tags", &["release"])?, categories()?];
    let (terms, found) = TermSet::check(&taxonomies(None)?, definitions, &items);
    assert_eq!(found, Vec::new());
    let ids = |taxonomy: &str| -> Result<Vec<TermId>, InvalidValue> {
        Ok(terms
            .terms(&slug(taxonomy)?)
            .map(|t| t.id().clone())
            .collect())
    };
    assert_eq!(
        ids("categories")?,
        [
            term_id("categories", "guides")?,
            term_id("categories", "guides/rust")?,
            term_id("categories", "guides/rust/async")?,
            term_id("categories", "news")?,
            term_id("categories", "news/rust")?
        ]
    );
    assert_eq!(
        ids("tags")?,
        [term_id("tags", "release")?, term_id("tags", "zebra")?]
    );
    assert_eq!(ids("audience")?, [term_id("audience", "experts")?]);
    assert_eq!(ids("series")?, []);
    let tags: Vec<&Term> = terms.terms(&slug("tags")?).collect();
    assert!(tags.first().is_some_and(|t| t.is_defined()));
    // A flat term no file defines is named by its slug.
    let zebra = tags.get(1).copied();
    assert_eq!(zebra, Some(&Term::undefined(term_id("tags", "zebra")?)));
    assert_eq!(zebra.map(|t| t.name().as_str()), Some("zebra"));
    Ok(())
}

#[test]
fn every_conflict_of_a_definition_is_found() -> TestResult {
    let definitions = vec![
        file(
            "categories",
            &[
                "guides",
                "guides/rust",
                "guides",
                "lost/child",
                "lost/child/deeper",
            ],
        )?,
        file("tags", &["release", "nested/tag"])?,
    ];
    let (terms, found) = TermSet::check(&taxonomies(None)?, definitions, &ContentSet::default());
    assert_eq!(
        found,
        [
            TermConflict {
                place: definition("categories", 2, "guides")?,
                reason: TermReason::DuplicateTerm { other: 0 },
            },
            TermConflict {
                place: definition("categories", 3, "lost/child")?,
                reason: TermReason::MissingParent {
                    parent: path("lost")?
                },
            },
            TermConflict {
                place: definition("tags", 1, "nested/tag")?,
                reason: TermReason::NestedFlatTerm,
            },
        ]
    );
    // A conflicted definition is left out; one below it, whose parent is defined, is kept.
    let kept: Vec<String> = terms
        .terms(&TaxonomySlug::categories())
        .map(|t| t.id().path().to_string())
        .collect();
    assert_eq!(kept, ["guides", "guides/rust", "lost/child/deeper"]);
    Ok(())
}

#[test]
fn every_conflict_of_a_reference_is_found() -> TestResult {
    let items = set(vec![post(
        "a",
        &[
            (
                "categories",
                &["rust", "missing", "guides/rust", "guides/missing", "async"],
            ),
            ("series", &["intro"]),
            ("audience", &["all/experts"]),
        ],
    )?]);
    let (terms, found) = TermSet::check(&taxonomies(None)?, vec![categories()?], &items);
    assert_eq!(
        found,
        [
            TermConflict {
                place: reference("a", "audience", "all/experts")?,
                reason: TermReason::NestedFlatTerm,
            },
            TermConflict {
                place: reference("a", "categories", "guides/missing")?,
                reason: TermReason::UndefinedTerm,
            },
            TermConflict {
                place: reference("a", "categories", "missing")?,
                reason: TermReason::UndefinedTerm,
            },
            TermConflict {
                place: reference("a", "categories", "rust")?,
                reason: TermReason::AmbiguousTerm {
                    paths: vec![path("guides/rust")?, path("news/rust")?]
                },
            },
            TermConflict {
                place: reference("a", "series", "intro")?,
                reason: TermReason::UndefinedTerm,
            },
        ]
    );
    // The references without a conflict still count.
    assert_eq!(
        terms.item_terms(&post_id("a")?),
        [
            term_id("categories", "guides/rust")?,
            term_id("categories", "guides/rust/async")?
        ]
    );
    Ok(())
}

#[test]
fn two_references_to_one_term_are_a_duplicate() -> TestResult {
    let items = set(vec![post(
        "a",
        &[("categories", &["guides/rust/async", "async"])],
    )?]);
    let (terms, found) = TermSet::check(&taxonomies(None)?, vec![categories()?], &items);
    assert_eq!(
        found,
        [TermConflict {
            place: reference("a", "categories", "async")?,
            reason: TermReason::DuplicateAssignment {
                term: path("guides/rust/async")?
            },
        }]
    );
    assert_eq!(
        terms.item_terms(&post_id("a")?),
        [term_id("categories", "guides/rust/async")?]
    );
    Ok(())
}

#[test]
fn references_of_taxonomies_that_do_not_classify_the_item_are_left_to_the_file_check() -> TestResult
{
    let items = set(vec![
        page(
            "p",
            &[("categories", &["guides"]), ("audience", &["experts"])],
        )?,
        post("a", &[("unknown", &["x"])])?,
    ]);
    let (terms, found) = TermSet::check(&taxonomies(None)?, vec![categories()?], &items);
    assert_eq!(found, Vec::new());
    let page_id = ContentId::new(ContentKind::Page, ContentPath::new("pages/p")?);
    assert_eq!(
        terms.item_terms(&page_id),
        [term_id("audience", "experts")?]
    );
    assert_eq!(terms.item_terms(&post_id("a")?), []);
    Ok(())
}

#[test]
fn definitions_of_undeclared_taxonomies_are_left_to_the_file_check() -> TestResult {
    let (terms, found) = TermSet::check(
        &taxonomies(None)?,
        vec![file("unknown", &["a/b"])?],
        &ContentSet::default(),
    );
    assert_eq!(found, Vec::new());
    assert_eq!(terms.terms(&slug("unknown")?).count(), 0);
    Ok(())
}

#[test]
fn the_default_category_files_posts_without_categories() -> TestResult {
    let items = set(vec![
        post("none", &[("tags", &["release"])])?,
        post("some", &[("categories", &["news"])])?,
        page("p", &[])?,
    ]);
    let (terms, found) = TermSet::check(
        &taxonomies(Some("guides/rust"))?,
        vec![categories()?],
        &items,
    );
    assert_eq!(found, Vec::new());
    assert_eq!(
        terms.item_terms(&post_id("none")?),
        [
            term_id("categories", "guides/rust")?,
            term_id("tags", "release")?
        ]
    );
    assert_eq!(
        terms.item_terms(&post_id("some")?),
        [term_id("categories", "news")?]
    );
    let page_id = ContentId::new(ContentKind::Page, ContentPath::new("pages/p")?);
    assert_eq!(terms.item_terms(&page_id), []);
    Ok(())
}

#[test]
fn an_undefined_default_category_is_a_conflict_of_the_site() -> TestResult {
    let items = set(vec![post("none", &[])?]);
    let (terms, found) = TermSet::check(&taxonomies(Some("gone"))?, vec![categories()?], &items);
    assert_eq!(
        found,
        [TermConflict {
            place: TermPlace::DefaultCategory {
                path: path("gone")?
            },
            reason: TermReason::UndefinedTerm,
        }]
    );
    assert_eq!(terms.item_terms(&post_id("none")?), []);
    Ok(())
}

#[test]
fn holding_counts_each_item_once_with_the_terms_below() -> TestResult {
    let items = set(vec![
        post(
            "a",
            &[("categories", &["guides/rust", "guides/rust/async"])],
        )?,
        post("b", &[("categories", &["news"])])?,
        post("c", &[("categories", &["guides"])])?,
    ]);
    let (terms, _) = TermSet::check(&taxonomies(None)?, vec![categories()?], &items);
    let holding = |text: &str| -> Result<Vec<ContentId>, InvalidValue> {
        Ok(terms
            .holding(&term_id("categories", text)?)
            .cloned()
            .collect())
    };
    assert_eq!(holding("guides")?, [post_id("a")?, post_id("c")?]);
    assert_eq!(holding("guides/rust")?, [post_id("a")?]);
    assert_eq!(holding("news/rust")?, []);
    assert_eq!(holding("unknown")?, []);
    Ok(())
}

#[test]
fn counts_are_those_of_holding_for_every_term() -> TestResult {
    let (items, definitions) = mixed()?;
    let site = taxonomies(Some("news"))?;
    let (terms, _) = TermSet::check(&site, definitions, &set(items));
    let counts = terms.counts();
    let mut held = 0;
    for taxonomy in site.iter() {
        for term in terms.terms(taxonomy.slug()) {
            let of = |kind: ContentKind| {
                let found = terms
                    .holding(term.id())
                    .filter(|id| id.kind() == kind)
                    .count();
                u64::try_from(found).unwrap_or(u64::MAX)
            };
            let expected = TermCounts {
                posts: of(ContentKind::Post),
                pages: of(ContentKind::Page),
                ..TermCounts::default()
            };
            let found = counts.get(term.id()).cloned().unwrap_or_default();
            assert_eq!(found, expected, "{}", term.id());
            held += usize::from(expected != TermCounts::default());
        }
    }
    // Only the terms some item holds are counted, and some are.
    assert_eq!(counts.len(), held);
    assert!(held > 0);
    assert_eq!(TermSet::default().counts(), BTreeMap::new());
    Ok(())
}

/// The items and definitions of the order test: every kind of conflict at once.
/// Each taxonomy's term definitions, in file order.
type Definitions = Vec<(TaxonomySlug, Vec<Term>)>;

fn mixed() -> Result<(Vec<ContentItem>, Definitions), InvalidValue> {
    let items = vec![
        post(
            "a",
            &[("categories", &["rust", "guides"]), ("tags", &["x"])],
        )?,
        post("b", &[("categories", &["async", "guides/rust/async"])])?,
        post("c", &[("series", &["intro"]), ("audience", &["all"])])?,
        post("d", &[])?,
        page("p", &[("audience", &["all", "some"])])?,
    ];
    let definitions = vec![
        categories()?,
        file("tags", &["x", "y/z"])?,
        file("series", &["intro", "lost/part", "intro"])?,
        file("audience", &["all"])?,
    ];
    Ok((items, definitions))
}

proptest! {
    #[test]
    fn the_result_does_not_depend_on_input_order(seed in any::<u64>()) {
        let (items, definitions) = mixed().map_err(|e| TestCaseError::fail(e.to_string()))?;
        let site = taxonomies(Some("news")).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let expected = TermSet::check(&site, definitions.clone(), &set(items.clone()));
        let mut shuffled_items = items;
        let mut shuffled_files = definitions;
        let rotate = usize::try_from(seed % 5).unwrap_or(0);
        shuffled_items.rotate_left(rotate);
        shuffled_files.rotate_left(rotate % 4);
        if seed % 2 == 0 {
            shuffled_items.reverse();
            shuffled_files.reverse();
        }
        prop_assert_eq!(TermSet::check(&site, shuffled_files, &set(shuffled_items)), expected);
    }
}

#[test]
fn a_set_without_taxonomy_use_is_empty() -> TestResult {
    let (terms, found) = TermSet::check(
        &Taxonomies::default(),
        Vec::new(),
        &set(vec![post("a", &[])?]),
    );
    assert_eq!(found, Vec::new());
    assert_eq!(terms, TermSet::default());
    let all: BTreeSet<TermId> = Taxonomies::default()
        .iter()
        .flat_map(|t| terms.terms(t.slug()).map(|term| term.id().clone()))
        .collect();
    assert!(all.is_empty());
    Ok(())
}

#[test]
fn items_of_declared_types_hold_the_terms_of_taxonomies_classifying_their_kind() -> TestResult {
    use domain::content::TypeSlug;
    let recipes = ContentKind::Custom(TypeSlug::new("recipes")?);
    let docs = ContentKind::Custom(TypeSlug::new("docs")?);
    let cuisines = Taxonomy::new(
        slug("cuisines")?,
        TermName::new("Cuisines")?,
        false,
        [recipes, docs].into_iter().collect(),
    )?;
    let taxonomies = Taxonomies::new(vec![cuisines], Some(path("news")?))?;
    let listed: Listed<'_> = &[("cuisines", &["thai"])];
    let soup = ContentItem::Post(Post::new(
        recipes,
        ContentPath::new("soup")?,
        details("soup", listed)?,
        false,
    )?);
    let guide = ContentItem::Page(Page::new(
        docs,
        ContentPath::new("guide")?,
        details("guide", listed)?,
        None,
    )?);
    let (terms, conflicts) = TermSet::check(
        &taxonomies,
        vec![file("categories", &["news"])?],
        &set(vec![soup, guide]),
    );
    assert_eq!(conflicts, []);
    let thai = term_id("cuisines", "thai")?;
    let soup = ContentId::new(recipes, ContentPath::new("soup")?);
    let guide = ContentId::new(docs, ContentPath::new("guide")?);
    // Each under its own kind, and without the default category, which is for posts.
    assert_eq!(terms.item_terms(&soup), std::slice::from_ref(&thai));
    assert_eq!(terms.item_terms(&guide), std::slice::from_ref(&thai));
    assert_eq!(
        terms.holding(&thai).cloned().collect::<Vec<_>>(),
        [guide, soup]
    );
    let counts = terms.counts();
    let counted = counts.get(&thai).cloned().unwrap_or_default();
    assert_eq!((counted.posts, counted.pages), (0, 0));
    assert_eq!(
        counted.custom,
        BTreeMap::from([(TypeSlug::new("docs")?, 1), (TypeSlug::new("recipes")?, 1)])
    );
    Ok(())
}

#[test]
fn an_item_s_category_is_the_first_it_lists_by_full_path_or_the_default() -> TestResult {
    let items = set(vec![
        // `async` resolves by its last slug; `news` is listed second.
        post("listed", &[("categories", &["async", "news"])])?,
        // An ambiguous first reference is a conflict; the next one is taken.
        post("second", &[("categories", &["rust", "guides"])])?,
        post("none", &[("tags", &["release"])])?,
        page("p", &[("audience", &["all"])])?,
    ]);
    let (terms, _) = TermSet::check(
        &taxonomies(Some("guides/rust"))?,
        vec![categories()?],
        &items,
    );
    assert_eq!(
        terms.category(&post_id("listed")?),
        Some(&path("guides/rust/async")?)
    );
    assert_eq!(terms.category(&post_id("second")?), Some(&path("guides")?));
    assert_eq!(
        terms.category(&post_id("none")?),
        Some(&path("guides/rust")?)
    );
    let page_id = ContentId::new(ContentKind::Page, ContentPath::new("pages/p")?);
    assert_eq!(terms.category(&page_id), None);
    let (without, _) = TermSet::check(&taxonomies(None)?, vec![categories()?], &items);
    assert_eq!(without.category(&post_id("none")?), None);
    Ok(())
}
