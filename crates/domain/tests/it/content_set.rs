//! Contract tests of `ContentSet::check`: unique slugs and paths, known authors, and the page
//! hierarchy (FR-006, FR-008, FR-010, FR-014).

use std::collections::BTreeSet;
use std::sync::Arc;

use domain::configuration::InvalidValue;
use domain::content::{
    Assignments, Conflict, ContentConflict, ContentId, ContentItem, ContentKind, ContentPath,
    ContentSet, ContentStatus, ContentTitle, Dates, Details, MAX_PAGE_LEVELS, Page, Post, Slug,
    TypeSlug,
};
use domain::policy::IdentityName;

type TestResult = Result<(), InvalidValue>;

fn details(slug: &str, author: &str) -> Result<Details, InvalidValue> {
    Ok(Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("T")?,
        slug: Slug::new(slug)?,
        status: ContentStatus::Draft,
        author: IdentityName::new(author)?,
        dates: Dates::default(),
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: Assignments::default(),
    })
}

fn post(path: &str, slug: &str) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Post(Post::new(
        ContentKind::Post,
        ContentPath::new(path)?,
        details(slug, "ana")?,
        false,
    )?))
}

fn page(path: &str, slug: &str, parent: Option<&str>) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Page(Page::new(
        ContentKind::Page,
        ContentPath::new(path)?,
        details(slug, "ana")?,
        parent.map(ContentPath::new).transpose()?,
    )?))
}

fn id(kind: ContentKind, path: &str) -> Result<ContentId, InvalidValue> {
    Ok(ContentId::new(kind, ContentPath::new(path)?))
}

/// The conflicts of `items`, as (index, conflict).
fn conflicts(items: Vec<ContentItem>, others: &[ContentId]) -> Vec<(usize, Conflict)> {
    ContentSet::check(items, others, None)
        .1
        .into_iter()
        .map(|c| (c.index, c.conflict))
        .collect()
}

#[test]
fn items_that_fit_together_are_all_kept() -> TestResult {
    let (set, found) = ContentSet::check(
        vec![
            post("a", "a")?,
            page("about", "a", None)?,
            page("about/team", "team", Some("about"))?,
        ],
        &[],
        None,
    );
    assert_eq!(found, Vec::new());
    assert_eq!(set.len(), 3);
    assert!(!set.is_empty());
    assert_eq!(set.posts().count(), 1);
    assert_eq!(set.pages().count(), 2);
    assert!(set.get(&id(ContentKind::Post, "a")?).is_some());
    assert!(set.get(&id(ContentKind::Page, "a")?).is_none());
    assert!(ContentSet::default().is_empty());
    Ok(())
}

#[test]
fn every_post_sharing_a_slug_is_named_with_another() -> TestResult {
    let found = conflicts(
        vec![post("b", "same")?, post("a", "same")?, post("c", "same")?],
        &[],
    );
    let first = id(ContentKind::Post, "a")?;
    let second = id(ContentKind::Post, "b")?;
    let slug = Slug::new("same")?;
    assert_eq!(
        found,
        [
            (
                1,
                Conflict::DuplicateSlug {
                    slug: slug.clone(),
                    other: second
                }
            ),
            (
                0,
                Conflict::DuplicateSlug {
                    slug: slug.clone(),
                    other: first.clone()
                }
            ),
            (2, Conflict::DuplicateSlug { slug, other: first }),
        ]
    );
    Ok(())
}

#[test]
fn pages_share_a_slug_only_under_different_parents() -> TestResult {
    let found = conflicts(
        vec![
            page("a", "a", None)?,
            page("b", "b", None)?,
            page("a/team", "team", Some("a"))?,
            page("b/team", "team", Some("b"))?,
            page("b/crew", "team", Some("b"))?,
            post("team", "team")?,
        ],
        &[],
    );
    let indexes: Vec<usize> = found.iter().map(|(index, _)| *index).collect();
    assert_eq!(indexes, [4, 3]);
    Ok(())
}

#[test]
fn paths_that_differ_only_in_case_or_composed_form_conflict() -> TestResult {
    let found = conflicts(
        vec![
            post("Hello", "a")?,
            post("hello", "b")?,
            post("caf\u{e9}", "c")?,
            page("hello", "d", None)?,
        ],
        &[id(ContentKind::Post, "cafe\u{301}")?],
    );
    assert_eq!(
        found,
        [
            (
                0,
                Conflict::DuplicatePath {
                    other: id(ContentKind::Post, "hello")?
                }
            ),
            // In identity order: `Hello` < `café` < `hello`, byte by byte.
            (
                2,
                Conflict::DuplicatePath {
                    other: id(ContentKind::Post, "cafe\u{301}")?
                }
            ),
            (
                1,
                Conflict::DuplicatePath {
                    other: id(ContentKind::Post, "Hello")?
                }
            ),
        ]
    );
    Ok(())
}

#[test]
fn authors_must_be_admins_when_a_policy_is_given() -> TestResult {
    let mut items = vec![post("a", "a")?, post("b", "b")?];
    if let Some(ContentItem::Post(p)) = items.get_mut(1) {
        let mut d = p.details().clone();
        d.author = IdentityName::new("zoe")?;
        *p = Post::new(ContentKind::Post, p.path().clone(), d, false)?;
    }
    let admins: BTreeSet<IdentityName> = [IdentityName::new("ana")?].into();
    let (set, found) = ContentSet::check(items.clone(), &[], Some(&admins));
    assert_eq!(set.len(), 1);
    assert_eq!(
        found,
        [ContentConflict {
            index: 1,
            id: id(ContentKind::Post, "b")?,
            conflict: Conflict::UnknownAuthor {
                author: IdentityName::new("zoe")?
            },
        }]
    );
    assert_eq!(ContentSet::check(items, &[], None).1, Vec::new());
    Ok(())
}

#[test]
fn the_result_does_not_depend_on_the_order_of_the_items() -> TestResult {
    let items = vec![
        post("b", "same")?,
        post("a", "same")?,
        post("B", "x")?,
        page("p", "p", Some("q"))?,
        page("q", "q", Some("p"))?,
    ];
    let normalize = |items: Vec<ContentItem>| {
        let ids: Vec<ContentId> = items.iter().map(ContentItem::id).collect();
        let (set, found) = ContentSet::check(items, &[], None);
        let found: Vec<(ContentId, Conflict)> = found
            .into_iter()
            .map(|c| (ids[c.index].clone(), c.conflict))
            .collect();
        (set, found)
    };
    let mut reversed = items.clone();
    reversed.reverse();
    assert_eq!(normalize(items), normalize(reversed));
    Ok(())
}

#[test]
fn a_parent_that_is_not_a_page_is_unknown_unless_its_file_is_invalid() -> TestResult {
    let found = conflicts(
        vec![
            post("news", "news")?,
            page("a", "a", Some("news"))?,
            page("b", "b", Some("missing"))?,
            page("c", "c", Some("broken"))?,
        ],
        &[id(ContentKind::Page, "broken")?],
    );
    assert_eq!(
        found,
        [
            (
                1,
                Conflict::UnknownParent {
                    parent: ContentPath::new("news")?,
                    is_post: true
                }
            ),
            (
                2,
                Conflict::UnknownParent {
                    parent: ContentPath::new("missing")?,
                    is_post: false
                }
            ),
        ]
    );
    Ok(())
}

#[test]
fn every_page_of_a_loop_is_named_and_none_below_it() -> TestResult {
    let found = conflicts(
        vec![
            page("c", "c", Some("a"))?,
            page("a", "a", Some("b"))?,
            page("b", "b", Some("c"))?,
            page("below", "below", Some("a"))?,
            page("self", "self", Some("self"))?,
        ],
        &[],
    );
    let loop_of: Arc<[ContentPath]> = ["a", "b", "c"]
        .map(ContentPath::new)
        .into_iter()
        .collect::<Result<_, _>>()?;
    let own: Arc<[ContentPath]> = [ContentPath::new("self")?].into();
    assert_eq!(
        found,
        [
            (
                1,
                Conflict::PageCycle {
                    pages: Arc::clone(&loop_of)
                }
            ),
            (
                2,
                Conflict::PageCycle {
                    pages: Arc::clone(&loop_of)
                }
            ),
            (0, Conflict::PageCycle { pages: loop_of }),
            (4, Conflict::PageCycle { pages: own }),
        ]
    );
    Ok(())
}

/// A chain of `levels` pages, each below the one before; the deepest is `p{levels}`.
fn chain(levels: usize) -> Result<Vec<ContentItem>, InvalidValue> {
    (1..=levels)
        .map(|level| {
            let parent = (level > 1).then(|| format!("p{}", level - 1));
            page(
                &format!("p{level}"),
                &format!("p{level}"),
                parent.as_deref(),
            )
        })
        .collect()
}

#[test]
fn pages_may_be_ten_levels_deep_and_no_more() -> TestResult {
    assert_eq!(MAX_PAGE_LEVELS, 10);
    assert_eq!(conflicts(chain(10)?, &[]), Vec::new());
    let found = conflicts(chain(12)?, &[]);
    assert_eq!(
        found,
        [
            (10, Conflict::PageTooDeep { levels: 11 }),
            (11, Conflict::PageTooDeep { levels: 12 }),
        ]
    );
    Ok(())
}

#[test]
fn ancestors_are_listed_nearest_first_and_stop_where_the_set_does() -> TestResult {
    let (set, _) = ContentSet::check(
        vec![
            page("a", "a", None)?,
            page("a/b", "b", Some("a"))?,
            page("a/b/c", "c", Some("a/b"))?,
            page("x", "x", Some("gone"))?,
            page("x/y", "y", Some("x"))?,
        ],
        &[],
        None,
    );
    let names = |path: &str| -> Result<Vec<String>, InvalidValue> {
        Ok(set
            .ancestors(ContentKind::Page, &ContentPath::new(path)?)
            .iter()
            .map(|page| page.path().as_str().to_owned())
            .collect())
    };
    assert_eq!(names("a/b/c")?, ["a/b", "a"]);
    assert_eq!(names("a")?, Vec::<String>::new());
    assert_eq!(names("x/y")?, Vec::<String>::new());
    assert_eq!(names("missing")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_chain_of_ten_thousand_pages_is_checked_in_one_pass() -> TestResult {
    let mut items = chain(10_000)?;
    items.reverse();
    let started = std::time::Instant::now();
    let (set, found) = ContentSet::check(items, &[], None);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    assert_eq!(set.len(), 10);
    assert_eq!(found.len(), 9_990);
    Ok(())
}

fn kind(slug: &str) -> Result<ContentKind, InvalidValue> {
    TypeSlug::new(slug).map(ContentKind::Custom)
}

fn dated(of: &str, path: &str, slug: &str) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Post(Post::new(
        kind(of)?,
        ContentPath::new(path)?,
        details(slug, "ana")?,
        false,
    )?))
}

fn below(
    of: &str,
    path: &str,
    slug: &str,
    parent: Option<&str>,
) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Page(Page::new(
        kind(of)?,
        ContentPath::new(path)?,
        details(slug, "ana")?,
        parent.map(ContentPath::new).transpose()?,
    )?))
}

#[test]
fn slugs_and_paths_are_unique_within_each_kind_only() -> TestResult {
    let items = vec![
        post("soup", "soup")?,
        dated("recipes", "soup", "soup")?,
        dated("events", "soup", "soup")?,
        page("soup", "soup", None)?,
        below("docs", "soup", "soup", None)?,
    ];
    let (set, found) = ContentSet::check(items, &[], None);
    assert_eq!(found, Vec::new());
    assert_eq!(set.len(), 5);
    assert_eq!(set.count(kind("recipes")?), 1);
    assert_eq!(set.count(ContentKind::Post), 1);
    assert_eq!(set.posts().count(), 3);
    assert_eq!(set.pages().count(), 2);
    assert_eq!(set.items().count(), 5);
    let twice = conflicts(
        vec![dated("recipes", "a", "x")?, dated("recipes", "b", "x")?],
        &[],
    );
    assert_eq!(
        twice,
        [
            (
                0,
                Conflict::DuplicateSlug {
                    slug: Slug::new("x")?,
                    other: id(kind("recipes")?, "b")?,
                }
            ),
            (
                1,
                Conflict::DuplicateSlug {
                    slug: Slug::new("x")?,
                    other: id(kind("recipes")?, "a")?,
                }
            ),
        ]
    );
    let folded = conflicts(
        vec![dated("recipes", "Soup", "a")?],
        &[id(kind("recipes")?, "soup")?],
    );
    assert_eq!(
        folded,
        [(
            0,
            Conflict::DuplicatePath {
                other: id(kind("recipes")?, "soup")?,
            }
        )]
    );
    Ok(())
}

#[test]
fn a_hierarchical_item_has_a_parent_of_its_own_kind() -> TestResult {
    let (set, found) = ContentSet::check(
        vec![
            below("docs", "install", "install", None)?,
            below("docs", "install/linux", "linux", Some("install"))?,
            page("about", "about", None)?,
            below("docs", "team", "team", Some("about"))?,
            page("team", "team", Some("install"))?,
        ],
        &[],
        None,
    );
    let found: Vec<(usize, Conflict)> = found.into_iter().map(|c| (c.index, c.conflict)).collect();
    assert_eq!(
        found,
        [
            (
                4,
                Conflict::UnknownParent {
                    parent: ContentPath::new("install")?,
                    is_post: false,
                }
            ),
            (
                3,
                Conflict::UnknownParent {
                    parent: ContentPath::new("about")?,
                    is_post: false,
                }
            ),
        ]
    );
    let names: Vec<&str> = set
        .ancestors(kind("docs")?, &ContentPath::new("install/linux")?)
        .iter()
        .map(|page| page.path().as_str())
        .collect();
    assert_eq!(names, ["install"]);
    assert_eq!(
        set.ancestors(ContentKind::Page, &ContentPath::new("install/linux")?),
        Vec::<&domain::content::Page>::new()
    );
    Ok(())
}

#[test]
fn a_custom_hierarchy_has_its_own_cycles_and_depth() -> TestResult {
    let cycle = conflicts(
        vec![
            below("docs", "a", "a", Some("b"))?,
            below("docs", "b", "b", Some("a"))?,
            page("a", "a", Some("b"))?,
            page("b", "b", None)?,
        ],
        &[],
    );
    let pages: Arc<[ContentPath]> = Arc::from([ContentPath::new("a")?, ContentPath::new("b")?]);
    assert_eq!(
        cycle,
        [
            (
                0,
                Conflict::PageCycle {
                    pages: Arc::clone(&pages)
                }
            ),
            (1, Conflict::PageCycle { pages }),
        ]
    );
    Ok(())
}

/// `item` with `field` naming each of `targets`: one value when there is one, a list otherwise.
fn referring(
    item: ContentItem,
    field: &str,
    targets: &[ContentId],
) -> Result<ContentItem, InvalidValue> {
    use domain::content::{FieldName, FieldValue, Fields};
    let values: Vec<FieldValue> = targets.iter().cloned().map(FieldValue::Reference).collect();
    let value = match values.as_slice() {
        [one] => one.clone(),
        _ => FieldValue::List(values),
    };
    let fields: Fields = [(FieldName::new(field)?, value)].into_iter().collect();
    Ok(item.with_fields(fields))
}

#[test]
fn a_reference_must_name_an_item_of_the_site() -> TestResult {
    use domain::content::{FieldName, FieldValue, Fields};
    let recipes = TypeSlug::new("recipes").map(ContentKind::Custom)?;
    let missing = id(recipes, "2026/stew")?;
    let invalid = id(recipes, "broken")?;
    let items = vec![
        // A reference to a valid item, hidden or not, and to one whose file is invalid.
        referring(
            post("a", "a")?,
            "related",
            &[id(ContentKind::Page, "about")?, invalid.clone()],
        )?,
        page("about", "about", None)?,
        // A missing target, named twice in one list and once in another field.
        post("b", "b")?.with_fields(
            [
                (
                    FieldName::new("related")?,
                    FieldValue::List(vec![
                        FieldValue::Reference(missing.clone()),
                        FieldValue::Reference(missing.clone()),
                    ]),
                ),
                (
                    FieldName::new("seealso")?,
                    FieldValue::Reference(missing.clone()),
                ),
            ]
            .into_iter()
            .collect::<Fields>(),
        ),
    ];
    let found = conflicts(items, std::slice::from_ref(&invalid));
    let field = |name: &str| domain::content::FieldName::new(name);
    assert_eq!(
        found,
        [
            (
                2,
                Conflict::UnknownReference {
                    field: field("related")?,
                    target: missing.clone(),
                }
            ),
            (
                2,
                Conflict::UnknownReference {
                    field: field("seealso")?,
                    target: missing,
                }
            ),
        ]
    );
    Ok(())
}
