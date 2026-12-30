//! `snapshot`: every query's answer, which defines when two indexes are equivalent (research R10;
//! FR-010).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem, snapshot,
};
use application::index::{Direction, Test};
use domain::configuration::TimeZoneName;
use domain::content::FieldValue;
use domain::content::{
    ContentDate, ContentItem, ContentKind, ContentPath, ContentTitle, Dates, Details, Page, Post,
    Slug, Sticky, VisibleFrom, WrittenDate,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use testkit::content::{SAMPLE_ZONE, indexed_terms, sample_indexed_items, sample_indexed_terms};
use testkit::fakes::FakeIndexStore;

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([9; 20]),
        zone: zone(),
        posts: 6,
        pages: 5,
        taxonomies: testkit::content::sample_taxonomies(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

fn of(items: &[IndexedItem]) -> application::index::IndexSnapshot {
    let index = FakeIndexStore::default()
        .with_terms_index(build(), items, &indexed_terms(items))
        .open()
        .unwrap();
    snapshot(&index).unwrap()
}

#[test]
fn a_snapshot_holds_the_answer_of_every_query() {
    let items = sample_indexed_items();
    let index = FakeIndexStore::default()
        .with_terms_index(build(), &items, &indexed_terms(&items))
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    assert_eq!(taken.build, build());
    assert_eq!(
        taken.dated,
        [(
            ContentKind::Post,
            index.newest_first(ContentKind::Post, 0, u64::MAX).unwrap()
        )]
    );
    assert_eq!(taken.trees.len(), 1);
    let (kind, pages) = &taken.trees[0];
    assert_eq!(*kind, ContentKind::Page);
    let mut expected: Vec<_> = items
        .iter()
        .map(|item| (item.item.id(), Some(item.clone())))
        .collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(taken.items, expected);
    assert_eq!(
        pages.first(),
        Some(&(None, index.children(ContentKind::Page, None, None).unwrap()))
    );
    let parents: Vec<_> = pages.iter().map(|(parent, _)| parent.clone()).collect();
    let path = |text: &str| Some(ContentPath::new(text).unwrap());
    assert_eq!(
        parents,
        [
            None,
            path("about"),
            path("docs"),
            path("docs/guide"),
            path("events"),
            path("news")
        ]
    );
    assert_eq!(taken.slugs.len(), items.len());
    // The answers at the first instant, then at each instant an item becomes visible and the
    // nanosecond before it.
    let mut moments: Vec<Timestamp> = items
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(|instant| [instant - SignedDuration::from_nanos(1), instant])
        .chain([Timestamp::MIN])
        .collect();
    moments.sort();
    moments.dedup();
    let expected: Vec<application::index::AtMoment> = moments
        .into_iter()
        .map(|moment| {
            let visible = |which| {
                index
                    .visible(moment, ContentKind::Post, which, 0, u64::MAX)
                    .unwrap()
            };
            (
                moment,
                vec![[
                    visible(Sticky::Any),
                    visible(Sticky::Only),
                    visible(Sticky::Not),
                ]],
                index.next_change(moment).unwrap(),
            )
        })
        .collect();
    assert_eq!(taken.visibility, expected);
    assert!(
        taken
            .slugs
            .iter()
            .all(|(id, found)| found.as_ref() == Some(id))
    );
}

#[test]
fn a_snapshot_holds_every_term_archive_and_filter() {
    let items = sample_indexed_items();
    let index = FakeIndexStore::default()
        .with_terms_index(build(), &items, &indexed_terms(&items))
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    // Every term of every taxonomy in order, found by its identity.
    let mut terms = sample_indexed_terms();
    let order: Vec<_> = build()
        .taxonomies
        .iter()
        .map(|t| t.slug().clone())
        .collect();
    terms.sort_by_key(|term| {
        let id = term.term.id();
        let at = order.iter().position(|slug| slug == id.taxonomy());
        (at, id.path().clone())
    });
    let found: Vec<_> = terms
        .iter()
        .map(|term| (term.clone(), Some(term.clone())))
        .collect();
    assert_eq!(taken.terms, found);
    // At each moment, every term's posts and pages, and each pair a post holds together.
    assert_eq!(taken.archives.len(), taken.visibility.len());
    let ids: Vec<domain::content::TermId> = terms.iter().map(|t| t.term.id().clone()).collect();
    for (moment, archives, filters) in &taken.archives {
        let expected: Vec<_> = ids
            .iter()
            .map(|id| {
                let of = |kind| index.term_items(*moment, id, kind, 0, u64::MAX).unwrap();
                (
                    id.clone(),
                    vec![of(ContentKind::Post), of(ContentKind::Page)],
                )
            })
            .collect();
        assert_eq!(archives, &expected);
        for (pair, posts) in filters {
            assert!(pair[0] < pair[1]);
            assert_eq!(
                posts,
                &index
                    .filtered(*moment, ContentKind::Post, pair, 0, u64::MAX)
                    .unwrap()
            );
        }
    }
    let term = |taxonomy, path| {
        domain::content::TermId::new(
            domain::content::TaxonomySlug::new(taxonomy).unwrap(),
            domain::content::TermPath::new(path).unwrap(),
        )
    };
    let pairs: Vec<_> = taken.archives[0]
        .2
        .iter()
        .map(|(pair, _)| pair.clone())
        .collect();
    // `2026/same-day-a` holds `guides/rust`, so `guides` too, and `release`; no post holds a
    // page's term.
    for pair in [
        [
            term("categories", "guides"),
            term("categories", "guides/rust"),
        ],
        [term("categories", "guides"), term("tags", "release")],
        [term("categories", "news"), term("tags", "rust")],
    ] {
        assert!(pairs.contains(&pair), "{pair:?}");
    }
    // Exactly the pairs some post holds together, each a term or one above a term it lists.
    let holds = |item: &IndexedItem, id: &domain::content::TermId| {
        item.terms
            .iter()
            .any(|held| held.taxonomy() == id.taxonomy() && held.path().is_within(id.path()))
    };
    let mut expected = Vec::new();
    for (at, first) in ids.iter().enumerate() {
        for second in ids.iter().skip(at + 1) {
            let together = items.iter().any(|item| {
                item.item.kind() == ContentKind::Post && holds(item, first) && holds(item, second)
            });
            if together {
                let mut pair = [first.clone(), second.clone()];
                pair.sort();
                expected.push(pair);
            }
        }
    }
    expected.sort();
    assert_eq!(pairs, expected);
}

/// The sample posts, pages, and custom items, the recipes of `sample_field_items` with their
/// fields.
fn typed_items() -> Vec<IndexedItem> {
    let with_fields = testkit::content::sample_field_items();
    let custom =
        testkit::content::sample_custom_items()
            .into_iter()
            .map(|indexed| {
                match with_fields
                    .iter()
                    .find(|item| item.id() == indexed.item.id())
                {
                    Some(item) => IndexedItem {
                        item: item.clone(),
                        ..indexed
                    },
                    None => indexed,
                }
            });
    sample_indexed_items().into_iter().chain(custom).collect()
}

fn typed_build() -> IndexBuild {
    IndexBuild {
        types: testkit::content::sample_field_types(),
        ..build()
    }
}

#[test]
fn a_snapshot_holds_every_kind_and_every_item_s_fields() {
    let items = typed_items();
    let index = FakeIndexStore::default()
        .with_terms_index(typed_build(), &items, &indexed_terms(&items))
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    let recipes = ContentKind::Custom(domain::content::TypeSlug::new("recipes").unwrap());
    let docs = ContentKind::Custom(domain::content::TypeSlug::new("docs").unwrap());
    let dated: Vec<ContentKind> = taken.dated.iter().map(|(kind, _)| *kind).collect();
    let trees: Vec<ContentKind> = taken.trees.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        (dated, trees),
        (
            vec![ContentKind::Post, recipes],
            vec![ContentKind::Page, docs]
        )
    );
    assert_eq!(
        taken.dated[1].1,
        index.newest_first(recipes, 0, u64::MAX).unwrap()
    );
    // Every item, fields and all, and each found by its slug.
    let mut expected: Vec<_> = items
        .iter()
        .map(|item| (item.item.id(), Some(item.clone())))
        .collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(taken.items, expected);
    assert!(taken.items.iter().any(|(_, item)| {
        item.as_ref()
            .is_some_and(|item| !item.item.details().fields.is_empty())
    }));
    assert!(
        taken
            .slugs
            .iter()
            .all(|(id, found)| found.as_ref() == Some(id))
    );
    for (moment, lists, _) in &taken.visibility {
        assert_eq!(lists.len(), 2);
        assert_eq!(
            lists[1][0],
            index
                .visible(*moment, recipes, Sticky::Any, 0, u64::MAX)
                .unwrap()
        );
    }
    for (moment, archives, _) in &taken.archives {
        for (term, kinds) in archives {
            // Posts, pages, then the declared kinds by slug: `docs`, `recipes`.
            assert_eq!(kinds.len(), 4);
            assert_eq!(
                kinds[3],
                index
                    .term_items(*moment, term, recipes, 0, u64::MAX)
                    .unwrap()
            );
        }
    }
    // A change to a field changes the snapshot.
    let mut changed = items.clone();
    let at = changed
        .iter()
        .position(|item| !item.item.details().fields.is_empty())
        .unwrap();
    changed[at] = IndexedItem {
        item: changed[at]
            .item
            .clone()
            .with_fields(domain::content::Fields::default()),
        ..changed[at].clone()
    };
    let other = FakeIndexStore::default()
        .with_terms_index(typed_build(), &changed, &indexed_terms(&changed))
        .open()
        .unwrap();
    assert_ne!(snapshot(&other).unwrap(), taken);
}

#[test]
fn a_snapshot_holds_every_query_by_field_at_every_moment() {
    let items = typed_items();
    let index = FakeIndexStore::default()
        .with_terms_index(typed_build(), &items, &indexed_terms(&items))
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    let recipes = ContentKind::Custom(domain::content::TypeSlug::new("recipes").unwrap());
    // At each moment, every queryable value of each kind's items, defaults included, and each
    // sort both ways, as the index answers them.
    assert_eq!(taken.queries.len(), taken.visibility.len());
    for (moment, answers) in &taken.queries {
        for (kind, query, found) in answers {
            assert_eq!(
                found,
                &index.query(*moment, *kind, query, 0, u64::MAX).unwrap()
            );
        }
    }
    let asked: Vec<&application::index::FieldQuery> = taken.queries[0]
        .1
        .iter()
        .filter(|(kind, _, _)| *kind == recipes)
        .map(|(_, query, _)| query)
        .collect();
    let field = |name: &str| domain::content::FieldName::new(name).unwrap();
    let on = |name: &str, test| application::index::FieldQuery {
        conditions: vec![application::index::Condition {
            field: field(name),
            test,
        }],
        sort: None,
    };
    let sorted = |direction| application::index::FieldQuery {
        conditions: Vec::new(),
        sort: Some((field("servings"), direction)),
    };
    for expected in [
        // `thai` is a value and the default; `french` no recipe has.
        on(
            "cuisine",
            Test::Equals(FieldValue::Choice("thai".to_owned())),
        ),
        on("servings", Test::Equals(FieldValue::Integer(50))),
        on(
            "ingredients",
            Test::Contains(FieldValue::Text(
                domain::content::FieldText::new("salt").unwrap(),
            )),
        ),
        sorted(Direction::Ascending),
        sorted(Direction::Descending),
    ] {
        assert!(asked.contains(&&expected), "{expected:?}");
    }
    assert!(
        !asked
            .iter()
            .any(|query| query.conditions.is_empty() && query.sort.is_none())
    );
    assert!(!asked.contains(&&on(
        "cuisine",
        Test::Equals(FieldValue::Choice("french".to_owned()))
    )));
    // A query that fails fails the snapshot.
    let failing = Failing {
        index: FakeIndexStore::default()
            .with_terms_index(typed_build(), &items, &indexed_terms(&items))
            .open()
            .unwrap(),
        fails: Fails::Query,
    };
    assert_eq!(snapshot(&failing), Err(failure()));
}

#[test]
fn equal_items_in_any_order_give_equal_snapshots() {
    let items = sample_indexed_items();
    let mut reversed = items.clone();
    reversed.reverse();
    assert_eq!(of(&items), of(&reversed));
}

/// `item` with its details changed by `change`.
fn changed(item: &IndexedItem, change: impl FnOnce(&mut Details)) -> IndexedItem {
    let mut details = item.item.details().clone();
    change(&mut details);
    let item = match &item.item {
        ContentItem::Post(post) => ContentItem::Post(
            Post::new(
                ContentKind::Post,
                post.path().clone(),
                details,
                post.sticky(),
            )
            .unwrap(),
        ),
        ContentItem::Page(page) => ContentItem::Page(
            Page::new(
                ContentKind::Page,
                page.path().clone(),
                details,
                page.parent().cloned(),
            )
            .unwrap(),
        ),
    };
    IndexedItem::new(item, String::new())
}

/// `page` under another parent: `docs` for a top page, `elsewhere` for one with a parent.
fn reparented(page: &Page, body: &str) -> IndexedItem {
    let parent = page
        .parent()
        .map_or_else(
            || ContentPath::new("docs"),
            |_| ContentPath::new("elsewhere"),
        )
        .unwrap();
    let moved = Page::new(
        page.kind(),
        page.path().clone(),
        page.details().clone(),
        Some(parent),
    );
    IndexedItem::new(ContentItem::Page(moved.unwrap()), body.to_owned())
}

#[test]
fn any_change_to_any_item_gives_a_different_snapshot() {
    let items = sample_indexed_items();
    let original = of(&items);
    let date = ContentDate::new(WrittenDate::parse("2001-01-01").unwrap(), &zone()).unwrap();
    for (at, item) in items.iter().enumerate() {
        let body = IndexedItem {
            body: format!("{}changed", item.body),
            ..item.clone()
        };
        let title = changed(item, |details| {
            details.title = ContentTitle::new("Changed").unwrap();
        });
        let slug = changed(item, |details| {
            details.slug = Slug::new("changed-slug").unwrap();
        });
        let dated = changed(item, |details| {
            details.dates = Dates::new(Some(date), None).unwrap();
        });
        // Visible from another instant, or never, with the item otherwise unchanged.
        let visible = IndexedItem {
            visible_from: match item.visible_from {
                VisibleFrom::Never => VisibleFrom::From(date.instant()),
                VisibleFrom::Always | VisibleFrom::From(_) => VisibleFrom::Never,
            },
            ..item.clone()
        };
        let mut variants = vec![body, title, slug, dated, visible];
        if let ContentItem::Page(page) = &item.item {
            variants.push(reparented(page, &item.body));
        }
        for variant in variants {
            let mut altered = items.clone();
            *altered.get_mut(at).unwrap() = IndexedItem {
                body: if variant.body.is_empty() {
                    item.body.clone()
                } else {
                    variant.body.clone()
                },
                ..variant.clone()
            };
            if altered == items {
                continue;
            }
            assert_ne!(of(&altered), original, "{:?}", variant.item.id());
        }
    }
    let mut fewer = items.clone();
    fewer.retain(|item| {
        item.item.kind() != ContentKind::Post || item.item.path().as_str() != "draft"
    });
    assert_ne!(of(&fewer), original);
    let terms_of = |terms: &[application::index::IndexedTerm]| {
        let index = FakeIndexStore::default()
            .with_terms_index(build(), &items, terms)
            .open()
            .unwrap();
        snapshot(&index).unwrap()
    };
    let terms = sample_indexed_terms();
    assert_eq!(terms_of(&terms), original);
    for at in 0..terms.len() {
        let mut fewer = terms.clone();
        fewer.remove(at);
        assert_ne!(terms_of(&fewer), original);
        let mut renamed = terms.clone();
        renamed[at].term = domain::content::Term::defined(
            renamed[at].term.id().clone(),
            domain::content::TermName::new("Renamed").unwrap(),
            None,
        );
        assert_ne!(terms_of(&renamed), original);
    }
    let mut without = items.clone();
    for item in &mut without {
        if item.item.path().as_str() == "2026/same-day-a" {
            *item = item.clone().with_terms(Vec::new());
        }
    }
    assert_ne!(of(&without), original);
    let other_build = IndexBuild {
        commit: CommitId::from_bytes([8; 20]),
        ..build()
    };
    let index = FakeIndexStore::default()
        .with_index(other_build, &items)
        .open()
        .unwrap();
    assert_ne!(snapshot(&index).unwrap(), original);
}

#[test]
fn a_loop_of_pages_is_walked_once() {
    let about = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.path().as_str() == "about")
        .unwrap();
    let page = |at: &str, parent: &str| {
        IndexedItem::new(
            ContentItem::Page(
                Page::new(
                    ContentKind::Page,
                    ContentPath::new(at).unwrap(),
                    about.item.details().clone(),
                    Some(ContentPath::new(parent).unwrap()),
                )
                .unwrap(),
            ),
            String::new(),
        )
    };
    // `a` and `b` are each other's parent, and neither is at the top.
    let looped = [page("a", "b"), page("b", "a")];
    let index = FakeIndexStore::default()
        .with_index(build(), &looped)
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    assert_eq!(taken.trees, [(ContentKind::Page, Vec::new())]);
    assert_eq!(taken.items, Vec::new());
}

/// Which lookup of [`Failing`] fails.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Fails {
    Nothing,
    Get,
    Slugs,
    PageSlugs,
    Posts,
    Children,
    /// `get` fails for every page but `docs/guide/start`.
    GetAbove,
    /// `get` of a page answers with the post at the same path.
    PostsForPages,
    /// `visible_posts` with this filter fails.
    Visible(domain::content::Sticky),
    /// `next_change` fails.
    Next,
    /// `terms` fails.
    Terms,
    /// `term` fails.
    Term,
    /// `term_items` of this kind fails.
    TermItems(ContentKind),
    /// `filtered_posts` fails.
    Filtered,
    /// `query` fails.
    Query,
    /// `content` fails.
    Content,
    /// `by_address` fails.
    Address,
    /// `by_author` fails.
    Author,
    /// `redirect` fails.
    Redirect,
    /// `redirects` fails.
    Redirects,
    /// `search` fails.
    Search,
}

/// An index whose lookups fail as `fails` says.
pub(crate) struct Failing {
    pub(crate) index: testkit::fakes::FakeIndex,
    pub(crate) fails: Fails,
}

pub(crate) fn failure() -> application::index::IndexError {
    application::index::IndexError::Damaged {
        reason: "told to fail".to_owned(),
    }
}

impl ContentIndex for Failing {
    fn states(
        &self,
    ) -> Result<
        std::collections::BTreeMap<application::index::RecordName, application::index::RecordState>,
        application::index::IndexError,
    > {
        self.index.states()
    }

    fn asked_for(
        &self,
        asked: &application::index::Asked,
    ) -> Result<
        std::collections::BTreeSet<domain::content::ContentId>,
        application::index::IndexError,
    > {
        self.index.asked_for(asked)
    }

    fn former(
        &self,
    ) -> Result<
        std::collections::BTreeMap<domain::address::Target, Vec<application::index::FormerAddress>>,
        application::index::IndexError,
    > {
        self.index.former()
    }

    fn search(
        &self,
        moment: jiff::Timestamp,
        search: &application::index::Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<application::index::Matches, application::index::IndexError> {
        if self.fails == Fails::Search {
            return Err(failure());
        }
        self.index.search(moment, search, offset, limit)
    }

    fn build(&self) -> &IndexBuild {
        self.index.build()
    }

    fn pattern(
        &self,
        name: &domain::content::PatternName,
    ) -> Result<Option<String>, application::index::IndexError> {
        self.index.pattern(name)
    }

    fn get(
        &self,
        id: &domain::content::ContentId,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        let above = self.fails == Fails::GetAbove && id.path().as_str() != "docs/guide/start";
        if self.fails == Fails::Get || above {
            return Err(failure());
        }
        if self.fails == Fails::PostsForPages {
            let post = domain::content::ContentId::new(ContentKind::Post, id.path().clone());
            return self.index.get(&post);
        }
        self.index.get(id)
    }

    fn described(
        &self,
        id: &domain::content::ContentId,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        self.get(id).map(|found| {
            found.map(|item| IndexedItem {
                body: String::new(),
                ..item
            })
        })
    }

    fn content(
        &self,
        id: &domain::content::ContentId,
    ) -> Result<Option<application::index::StoredContent>, application::index::IndexError> {
        if self.fails == Fails::Content {
            return Err(failure());
        }
        self.index.content(id)
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        let fails = match kind {
            ContentKind::Page => Fails::PageSlugs,
            _ => Fails::Slugs,
        };
        if self.fails == fails {
            return Err(failure());
        }
        self.index.by_slug(kind, parent, slug)
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Posts {
            return Err(failure());
        }
        self.index.newest_first(kind, offset, limit)
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<Timestamp>,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Children {
            return Err(failure());
        }
        self.index.children(kind, parent, at)
    }

    fn visible(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        which: domain::content::Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Visible(which) {
            return Err(failure());
        }
        self.index.visible(moment, kind, which, offset, limit)
    }

    fn visible_count(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
    ) -> Result<u64, application::index::IndexError> {
        if self.fails == Fails::Visible(domain::content::Sticky::Any) {
            return Err(failure());
        }
        self.index.visible_count(moment, kind)
    }

    fn next_change(
        &self,
        after: jiff::Timestamp,
    ) -> Result<Option<jiff::Timestamp>, application::index::IndexError> {
        if self.fails == Fails::Next {
            return Err(failure());
        }
        self.index.next_change(after)
    }

    fn terms(
        &self,
        taxonomy: &domain::content::TaxonomySlug,
    ) -> Result<Vec<application::index::IndexedTerm>, application::index::IndexError> {
        if self.fails == Fails::Terms {
            return Err(failure());
        }
        self.index.terms(taxonomy)
    }

    fn term(
        &self,
        id: &domain::content::TermId,
    ) -> Result<Option<application::index::IndexedTerm>, application::index::IndexError> {
        if self.fails == Fails::Term {
            return Err(failure());
        }
        self.index.term(id)
    }

    fn term_items(
        &self,
        moment: jiff::Timestamp,
        term: &domain::content::TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::TermItems(kind) {
            return Err(failure());
        }
        self.index.term_items(moment, term, kind, offset, limit)
    }

    fn filtered(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        terms: &[domain::content::TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Filtered {
            return Err(failure());
        }
        self.index.filtered(moment, kind, terms, offset, limit)
    }

    fn query(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        query: &application::index::FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Query {
            return Err(failure());
        }
        self.index.query(moment, kind, query, offset, limit)
    }

    fn redirect(
        &self,
        key: &domain::address::AddressKey,
    ) -> Result<Option<domain::redirect::StoredRedirect>, application::index::IndexError> {
        if self.fails == Fails::Redirect {
            return Err(failure());
        }
        self.index.redirect(key)
    }

    fn redirects(
        &self,
        after: Option<&domain::address::AddressKey>,
        limit: u64,
    ) -> Result<Vec<domain::redirect::StoredRedirect>, application::index::IndexError> {
        if self.fails == Fails::Redirects {
            return Err(failure());
        }
        self.index.redirects(after, limit)
    }

    fn by_address(
        &self,
        key: &domain::address::AddressKey,
    ) -> Result<Option<domain::address::Target>, application::index::IndexError> {
        if self.fails == Fails::Address {
            return Err(failure());
        }
        self.index.by_address(key)
    }

    fn around(
        &self,
        moment: jiff::Timestamp,
        id: &domain::content::ContentId,
    ) -> Result<application::index::Around, application::index::IndexError> {
        self.index.around(moment, id)
    }

    fn between(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        from: jiff::Timestamp,
        until: jiff::Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.index.between(moment, kind, from, until, offset, limit)
    }

    fn by_author(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        author: &domain::policy::IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Author {
            return Err(failure());
        }
        self.index.by_author(moment, kind, author, offset, limit)
    }
}

/// A redirect from an address the post `2026/hello` had.
fn old_hello() -> domain::redirect::StoredRedirect {
    let hello = ContentPath::new("2026/hello").unwrap();
    domain::redirect::StoredRedirect::new(
        domain::address::Address::new(["old-hello"]).unwrap(),
        None,
        vec![domain::redirect::Holder {
            target: domain::address::Target::Item(domain::content::ContentId::new(
                ContentKind::Post,
                hello,
            )),
            since: build().commit,
        }],
    )
    .unwrap()
}

#[test]
fn a_failed_lookup_fails_the_snapshot() {
    let failing = |fails| Failing {
        index: FakeIndexStore::default()
            .with_terms_index(build(), &sample_indexed_items(), &sample_indexed_terms())
            .with_redirects(&[old_hello()])
            .open()
            .unwrap(),
        fails,
    };
    assert_eq!(
        snapshot(&failing(Fails::Nothing)).unwrap(),
        application::index::IndexSnapshot {
            redirects: vec![(old_hello(), Some(old_hello()))],
            ..of(&sample_indexed_items())
        }
    );
    for fails in [
        Fails::Get,
        Fails::Content,
        Fails::Slugs,
        Fails::PageSlugs,
        Fails::Posts,
        Fails::Children,
        Fails::Visible(domain::content::Sticky::Any),
        Fails::Visible(domain::content::Sticky::Only),
        Fails::Visible(domain::content::Sticky::Not),
        Fails::Next,
        Fails::Terms,
        Fails::Term,
        Fails::TermItems(ContentKind::Post),
        Fails::TermItems(ContentKind::Page),
        Fails::Filtered,
        Fails::Address,
        Fails::Author,
        Fails::Redirect,
        Fails::Redirects,
    ] {
        assert_eq!(snapshot(&failing(fails)), Err(failure()));
    }
    let start = ContentPath::new("docs/guide/start").unwrap();
    for fails in [Fails::Get, Fails::GetAbove] {
        assert_eq!(
            application::index::ancestors(&failing(fails), &start),
            Err(failure())
        );
    }
    assert_eq!(
        application::index::ancestors(&failing(Fails::Nothing), &start).map(|found| found.len()),
        Ok(2)
    );
}

#[test]
fn ancestors_stop_at_a_post_a_loop_or_a_missing_parent_in_any_index() {
    let over = |items: &[IndexedItem], fails| Failing {
        index: FakeIndexStore::default()
            .with_terms_index(build(), items, &indexed_terms(items))
            .open()
            .unwrap(),
        fails,
    };
    let path = |text: &str| ContentPath::new(text).unwrap();
    let about = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.path().as_str() == "about")
        .unwrap();
    let page = |at: &str, parent: &str| {
        IndexedItem::new(
            ContentItem::Page(
                Page::new(
                    ContentKind::Page,
                    path(at),
                    about.item.details().clone(),
                    Some(path(parent)),
                )
                .unwrap(),
            ),
            String::new(),
        )
    };
    let ancestors = application::index::ancestors;
    let looped = [page("a", "b"), page("b", "a")];
    let found = ancestors(&over(&looped, Fails::Nothing), &path("a")).unwrap();
    assert_eq!(found.len(), 1);
    let orphan = [page("x", "gone")];
    assert_eq!(
        ancestors(&over(&orphan, Fails::Nothing), &path("x")),
        Ok(Vec::new())
    );
    let sample = sample_indexed_items();
    assert_eq!(
        ancestors(&over(&sample, Fails::PostsForPages), &path("2026/hello")),
        Ok(Vec::new())
    );
}
