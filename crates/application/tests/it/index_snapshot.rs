//! `snapshot`: every query's answer, which defines when two indexes are equivalent (research R10;
//! FR-010).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem, snapshot,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentItem, ContentKind, ContentPath, ContentTitle, Dates, Details, Page, Post,
    Slug, Sticky, VisibleFrom, WrittenDate,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::FakeIndexStore;

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        commit: CommitId::from_bytes([9; 20]),
        zone: zone(),
        posts: 6,
        pages: 5,
    }
}

fn of(items: &[IndexedItem]) -> application::index::IndexSnapshot {
    let index = FakeIndexStore::default()
        .with_index(build(), items)
        .open()
        .unwrap();
    snapshot(&index).unwrap()
}

#[test]
fn a_snapshot_holds_the_answer_of_every_query() {
    let items = sample_indexed_items();
    let index = FakeIndexStore::default()
        .with_index(build(), &items)
        .open()
        .unwrap();
    let taken = snapshot(&index).unwrap();
    assert_eq!(taken.build, build());
    assert_eq!(taken.posts, index.posts_newest_first(0, u64::MAX).unwrap());
    let mut expected: Vec<_> = items
        .iter()
        .map(|item| (item.item.id(), Some(item.clone())))
        .collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(taken.items, expected);
    assert_eq!(
        taken.pages.first(),
        Some(&(None, index.children(None).unwrap()))
    );
    let parents: Vec<_> = taken
        .pages
        .iter()
        .map(|(parent, _)| parent.clone())
        .collect();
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
            let visible = |which| index.visible_posts(moment, which, 0, u64::MAX).unwrap();
            (
                moment,
                [
                    visible(Sticky::Any),
                    visible(Sticky::Only),
                    visible(Sticky::Not),
                ],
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
        ContentItem::Post(post) => {
            ContentItem::Post(Post::new(post.path().clone(), details, post.sticky()).unwrap())
        }
        ContentItem::Page(page) => ContentItem::Page(
            Page::new(page.path().clone(), details, page.parent().cloned()).unwrap(),
        ),
    };
    IndexedItem::new(item, String::new())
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
            let parent = page
                .parent()
                .map_or_else(
                    || ContentPath::new("docs"),
                    |_| ContentPath::new("elsewhere"),
                )
                .unwrap();
            variants.push(IndexedItem::new(
                ContentItem::Page(
                    Page::new(page.path().clone(), page.details().clone(), Some(parent)).unwrap(),
                ),
                item.body.clone(),
            ));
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
    assert_eq!(taken.pages, Vec::new());
    assert_eq!(taken.items, Vec::new());
}

/// Which lookup of [`Failing`] fails.
#[derive(Clone, Copy, PartialEq)]
enum Fails {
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
}

/// An index whose lookups fail as `fails` says.
struct Failing {
    index: testkit::fakes::FakeIndex,
    fails: Fails,
}

fn failure() -> application::index::IndexError {
    application::index::IndexError::Damaged {
        reason: "told to fail".to_owned(),
    }
}

impl ContentIndex for Failing {
    fn build(&self) -> &IndexBuild {
        self.index.build()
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

    fn post_by_slug(
        &self,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        if self.fails == Fails::Slugs {
            return Err(failure());
        }
        self.index.post_by_slug(slug)
    }

    fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        if self.fails == Fails::PageSlugs {
            return Err(failure());
        }
        self.index.page_by_slug(parent, slug)
    }

    fn posts_newest_first(
        &self,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Posts {
            return Err(failure());
        }
        self.index.posts_newest_first(offset, limit)
    }

    fn children(
        &self,
        parent: Option<&ContentPath>,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Children {
            return Err(failure());
        }
        self.index.children(parent)
    }
    fn visible_posts(
        &self,
        moment: jiff::Timestamp,
        which: domain::content::Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        if self.fails == Fails::Visible(which) {
            return Err(failure());
        }
        self.index.visible_posts(moment, which, offset, limit)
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
}

#[test]
fn a_failed_lookup_fails_the_snapshot() {
    let failing = |fails| Failing {
        index: FakeIndexStore::default()
            .with_index(build(), &sample_indexed_items())
            .open()
            .unwrap(),
        fails,
    };
    assert_eq!(
        snapshot(&failing(Fails::Nothing)).unwrap(),
        of(&sample_indexed_items())
    );
    for fails in [
        Fails::Get,
        Fails::Slugs,
        Fails::PageSlugs,
        Fails::Posts,
        Fails::Children,
        Fails::Visible(domain::content::Sticky::Any),
        Fails::Visible(domain::content::Sticky::Only),
        Fails::Visible(domain::content::Sticky::Not),
        Fails::Next,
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
            .with_index(build(), items)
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
                Page::new(path(at), about.item.details().clone(), Some(path(parent))).unwrap(),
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
