//! The `IndexStore` conformance suite against the fake, and against stores that each break one
//! rule, so that the suite is shown to catch every violation.

use std::cell::{Cell, RefCell};

use application::index::{
    ContentIndex, IndexBuild, IndexError, IndexRebuild, IndexStore, IndexedItem,
};
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentPath, Slug};
use testkit::conformance::index_store;
use testkit::content::{SAMPLE_ZONE, generated_indexed_items, sample_indexed_items};
use testkit::fakes::{FakeIndex, FakeIndexStore, FakeRebuild};

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

#[test]
fn the_fake_index_store_conforms() {
    index_store::check(FakeIndexStore::default, &sample_indexed_items(), &zone()).unwrap();
}

proptest::proptest! {
    #[test]
    fn the_fake_conforms_for_generated_posts(
        posts in proptest::collection::vec((0_u8..4, -48_i16..48, proptest::bool::ANY), 0..24),
    ) {
        let items = generated_indexed_items(&posts);
        proptest::prop_assert_eq!(items.len(), posts.len() + PAGES);
        proptest::prop_assert_eq!(index_store::check(FakeIndexStore::default, &items, &zone()), Ok(()));
    }
}

/// The number of pages among the samples, which every generated set holds too.
const PAGES: usize = 9;

/// Which rule a [`Broken`] store breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// `open` on a new store gives an empty index instead of `Missing`.
    NoMissing,
    /// `get` finds nothing.
    Forgets,
    /// `children` comes in reverse slug order.
    ChildrenReversed,
    /// A reader sees each later commit.
    ReadersFollow,
    /// A rebuild dropped before its commit commits anyway.
    CommitsOnDrop,
    /// A second rebuild while one runs is not refused.
    NoInUse,
    /// A later put of the same identity is ignored.
    FirstPutWins,
    /// Every rebuild fails.
    NoRebuild,
    /// Every put fails.
    NoPut,
    /// The last item put is lost.
    LosesLast,
    /// `visible_posts` lists posts visible at any moment, ignoring the one asked about.
    IgnoresMoment,
    /// `visible_posts` mixes sticky posts into `Sticky::Not`.
    StickyInNot,
    /// `next_change` counts the moment itself as after it.
    NextIncludesMoment,
}

/// A fake store with one fault.
struct Broken {
    fault: Fault,
    inner: FakeIndexStore,
    last: RefCell<Option<IndexBuild>>,
}

impl Broken {
    fn new(fault: Fault) -> Self {
        Self {
            fault,
            inner: FakeIndexStore::default(),
            last: RefCell::new(None),
        }
    }
}

struct BrokenIndex<'a> {
    store: &'a Broken,
    index: FakeIndex,
}

impl BrokenIndex<'_> {
    fn current(&self) -> FakeIndex {
        if self.store.fault == Fault::ReadersFollow {
            self.store
                .inner
                .open()
                .unwrap_or_else(|_| self.index.clone())
        } else {
            self.index.clone()
        }
    }
}

impl ContentIndex for BrokenIndex<'_> {
    fn build(&self) -> &IndexBuild {
        self.index.build()
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        if self.store.fault == Fault::Forgets {
            Ok(None)
        } else {
            self.current().get(id)
        }
    }

    fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError> {
        self.current().post_by_slug(slug)
    }

    fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        self.current().page_by_slug(parent, slug)
    }

    fn posts_newest_first(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError> {
        self.current().posts_newest_first(offset, limit)
    }

    fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError> {
        let mut children = self.current().children(parent)?;
        if self.store.fault == Fault::ChildrenReversed {
            children.reverse();
        }
        Ok(children)
    }
    fn visible_posts(
        &self,
        moment: jiff::Timestamp,
        which: domain::content::Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let (moment, which) = match (self.store.fault, which) {
            (Fault::IgnoresMoment, _) => (jiff::Timestamp::MAX, which),
            (Fault::StickyInNot, domain::content::Sticky::Not) => {
                (moment, domain::content::Sticky::Any)
            }
            _ => (moment, which),
        };
        self.current().visible_posts(moment, which, offset, limit)
    }

    fn next_change(&self, after: jiff::Timestamp) -> Result<Option<jiff::Timestamp>, IndexError> {
        let after = if self.store.fault == Fault::NextIncludesMoment {
            after
                .checked_sub(jiff::SignedDuration::from_nanos(1))
                .unwrap_or(after)
        } else {
            after
        };
        self.current().next_change(after)
    }
}

struct BrokenRebuild<'a> {
    store: &'a Broken,
    inner: Option<FakeRebuild>,
    put: Vec<ContentId>,
    held: Option<IndexedItem>,
    committed: Cell<bool>,
}

impl IndexRebuild for BrokenRebuild<'_> {
    fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError> {
        let id = item.item.id();
        if self.store.fault == Fault::NoPut {
            return Err(IndexError::Damaged {
                reason: "told to fail".to_owned(),
            });
        }
        if self.store.fault == Fault::FirstPutWins && self.put.contains(&id) {
            return Ok(());
        }
        self.put.push(id);
        if self.store.fault == Fault::LosesLast {
            if let Some(held) = self.held.replace(item.clone()) {
                return self.inner.as_mut().map_or(Ok(()), |inner| inner.put(&held));
            }
            return Ok(());
        }
        self.inner.as_mut().map_or(Ok(()), |inner| inner.put(item))
    }

    fn commit(mut self, build: &IndexBuild) -> Result<(), IndexError> {
        self.committed.set(true);
        *self.store.last.borrow_mut() = Some(build.clone());
        self.inner
            .take()
            .map_or(Ok(()), |inner| inner.commit(build))
    }
}

impl Drop for BrokenRebuild<'_> {
    fn drop(&mut self) {
        if self.store.fault == Fault::CommitsOnDrop && !self.committed.get() {
            let last = self.store.last.borrow().clone();
            if let (Some(inner), Some(build)) = (self.inner.take(), last) {
                let _ = inner.commit(&build);
            }
        }
    }
}

impl<'a> IndexStore for &'a Broken {
    type Index = BrokenIndex<'a>;
    type Rebuild = BrokenRebuild<'a>;

    fn open(&self) -> Result<BrokenIndex<'a>, IndexError> {
        let opened = match self.inner.open() {
            Err(IndexError::Missing) if self.fault == Fault::NoMissing => {
                let empty = FakeIndexStore::default();
                let build = sample_build();
                empty.rebuild()?.commit(&build)?;
                empty.open()
            }
            other => other,
        };
        opened.map(|index| BrokenIndex { store: self, index })
    }

    fn rebuild(&self) -> Result<BrokenRebuild<'a>, IndexError> {
        let inner = match self.inner.rebuild() {
            Err(IndexError::InUse) if self.fault == Fault::NoInUse => {
                FakeIndexStore::default().rebuild()
            }
            _ if self.fault == Fault::NoRebuild => Err(IndexError::Damaged {
                reason: "told to fail".to_owned(),
            }),
            other => other,
        }?;
        Ok(BrokenRebuild {
            store: self,
            inner: Some(inner),
            put: Vec::new(),
            held: None,
            committed: Cell::new(false),
        })
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn sample_build() -> IndexBuild {
    IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION,
        commit: domain::repository::CommitId::parse("3333333333333333333333333333333333333333")
            .unwrap(),
        zone: zone(),
        posts: 0,
        pages: 0,
    }
}

#[test]
fn the_suite_catches_every_broken_rule() {
    let items = sample_indexed_items();
    for (fault, rule) in [
        (Fault::NoMissing, "open must fail with Missing"),
        (Fault::Forgets, "answer every query as the contract says"),
        (
            Fault::ChildrenReversed,
            "answer every query as the contract says",
        ),
        (
            Fault::ReadersFollow,
            "a reader must keep the index it opened",
        ),
        (
            Fault::CommitsOnDrop,
            "dropped before its commit must change nothing",
        ),
        (
            Fault::NoInUse,
            "a second rebuild while one runs must fail with InUse",
        ),
        (
            Fault::FirstPutWins,
            "a later put of the same identity must replace",
        ),
        (
            Fault::LosesLast,
            "the order of puts must not change what the index answers",
        ),
        (
            Fault::NoRebuild,
            "a built index must answer every query as the contract says",
        ),
        (
            Fault::NoPut,
            "a built index must answer every query as the contract says",
        ),
        (
            Fault::IgnoresMoment,
            "visible_posts must list the posts visible at the moment",
        ),
        (
            Fault::StickyInNot,
            "visible_posts must list the posts visible at the moment",
        ),
        (
            Fault::NextIncludesMoment,
            "next_change must give the earliest instant after the moment",
        ),
    ] {
        // Each store lives for the rest of the test, as the suite holds them by reference.
        let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(fault))) };
        let found = index_store::check(leaked, &items, &zone()).unwrap_err();
        assert!(found.contains(rule), "{fault:?}: {found}");
    }
}

#[test]
fn the_fake_reports_a_damaged_stale_or_held_index() {
    let items = sample_indexed_items();
    let damaged = FakeIndexStore::default()
        .with_index(sample_build(), &items)
        .damaged();
    assert!(matches!(damaged.open(), Err(IndexError::Damaged { .. })));
    let stale_build = IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION + 1,
        ..sample_build()
    };
    let stale = FakeIndexStore::default().with_index(stale_build, &items);
    assert_eq!(
        stale.open().unwrap_err(),
        IndexError::Stale {
            found: application::index::INDEX_SCHEMA_VERSION + 1
        }
    );
    let held = FakeIndexStore::default()
        .with_index(sample_build(), &items)
        .held_by_another_process();
    assert_eq!(held.open().unwrap_err(), IndexError::InUse);
}
