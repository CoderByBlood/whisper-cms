//! The `IndexStore` conformance suite against the fake, and against stores that each break one
//! rule, so that the suite is shown to catch every violation.

use std::cell::{Cell, RefCell};

use application::index::{
    Among, Around, ContentIndex, FieldQuery, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, IndexedTerm, Matches, Search, StoredContent, Test, order,
};
use domain::address::{Address, AddressKey, Target};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentTypes, Slug, TaxonomySlug, TermId,
};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use domain::search::ItemWords;
use proptest::prelude::{ProptestConfig, Strategy};
use proptest::test_runner::TestCaseError;
use testkit::conformance::{index_search, index_store};
use testkit::content::{
    SAMPLE_INDEXED_ITEMS, SAMPLE_INDEXED_TERMS, SAMPLE_ZONE, generated_indexed_items,
    indexed_terms, sample_custom_items, sample_indexed_items, sample_indexed_terms,
};

/// The sample items of every kind: posts, pages, and the custom kinds of `sample_types`.
fn all_samples() -> Vec<IndexedItem> {
    [sample_indexed_items(), sample_custom_items()].concat()
}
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
    assert_eq!(sample_indexed_terms().len(), SAMPLE_INDEXED_TERMS);
    let items = all_samples();
    let terms = indexed_terms(&items);
    index_store::check(FakeIndexStore::default, &items, &terms, &zone()).unwrap();
    index_store::check_longest(FakeIndexStore::default, &items, &terms, &zone()).unwrap();
}

/// Up to 23 generated posts, as `generated_indexed_items` reads them.
fn posts() -> impl Strategy<Value = Vec<(u8, i16, bool, u8)>> {
    proptest::collection::vec(
        (
            0_u8..4,
            -48_i16..48,
            proptest::bool::ANY,
            proptest::num::u8::ANY,
        ),
        0..24,
    )
}

fn conforms(posts: &[(u8, i16, bool, u8)]) -> Result<(), TestCaseError> {
    let items = [generated_indexed_items(posts), sample_custom_items()].concat();
    proptest::prop_assert_eq!(items.len(), posts.len() + PAGES + SAMPLE_INDEXED_ITEMS);
    let terms = indexed_terms(&items);
    let checked = index_store::check(FakeIndexStore::default, &items, &terms, &zone());
    proptest::prop_assert_eq!(checked, Ok(()));
    Ok(())
}

// The 256 cases are in 4 parts, which run at the same time, to keep each test quick.
proptest::proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_fake_conforms_for_generated_posts_1(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_fake_conforms_for_generated_posts_2(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_fake_conforms_for_generated_posts_3(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_fake_conforms_for_generated_posts_4(posts in posts()) {
        conforms(&posts)?;
    }
}

/// The number of pages among the samples, which every generated set holds too.
const PAGES: usize = 9;

/// Which rule a [`Broken`] store breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// `put_pattern` stores nothing.
    PatternsLost,
    /// `search` finds and counts items visible at any moment.
    SearchSeesHidden,
    /// `search` gives the best matches first when asked for the newest.
    SearchByMatchOnly,
    /// `search` gives the first page whatever was asked.
    SearchPageRepeated,
    /// `search` finds items that are not among those asked for.
    SearchAmongAll,
    /// `search` counts only the page.
    SearchCountsPage,
    /// `search` says that it found something when it did not.
    SearchGuesses,
    /// `open` on a new store gives an empty index instead of `Missing`.
    NoMissing,
    /// `get` finds nothing.
    Forgets,
    /// `described` gives the body too.
    DescribedWithBody,
    /// `children` comes in reverse slug order.
    ChildrenReversed,
    /// `children` has hidden ones at a moment.
    ChildrenHidden,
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
    /// `visible` lists items visible at any moment, ignoring the one asked about.
    IgnoresMoment,
    /// `visible_count` counts items visible at any moment.
    CountsHidden,
    /// `visible` mixes sticky items into `Sticky::Not`.
    StickyInNot,
    /// `around` gives items visible at any moment.
    HiddenNeighbour,
    /// `around` takes the older for the newer.
    NeighboursSwapped,
    /// `next_change` counts the moment itself as after it.
    NextIncludesMoment,
    /// `terms` comes in reverse path order.
    TermsReversed,
    /// `term_items` leaves out the items of the terms below the one asked about.
    DescendantsLeftOut,
    /// `term_items` lists items visible at any moment.
    HiddenInArchive,
    /// `term_items` lists its first item twice.
    ItemTwice,
    /// `term_items` lists pages newest first, as posts.
    PagesByDate,
    /// `filtered` takes items holding only the first term.
    FilterAny,
    /// `newest_first` answers a custom kind with the posts.
    KindsMixed,
    /// `visible` answers a hierarchical kind with its top items.
    WrongShapeAnswered,
    /// `term_items` lists a custom kind's items visible at any moment, as if no parent hid them.
    CustomUnhidden,
    /// `query` sorts the items without a value first.
    NoValueFirst,
    /// `query` answers items visible at any later moment.
    HiddenMatch,
    /// `query` answers an item twice when a list holds the value it contains.
    ListTwice,
    /// `query` leaves out the items whose value is the start of a range.
    RangeExclusive,
    /// `query` answers ties in reverse.
    TiesReversed,
    /// `between` takes in the items at the end of its range.
    RangeEndIncluded,
    /// `between` answers a custom kind with the posts.
    OtherKindBetween,
    /// `by_author` lists items visible at any moment.
    HiddenByAuthor,
    /// `by_address` answers a key it did not store with the posts' listing.
    AddressGuessed,
    /// `redirect` answers a key it did not store with the first redirect.
    RedirectGuessed,
    /// `redirects` lists the last address first.
    RedirectsReversed,
    /// `redirects` lists the redirect from the address it was asked to start after.
    RedirectRepeated,
    /// A later redirect from the same address is ignored.
    FirstRedirectWins,
    /// `content` loses the moment from which it is right.
    ContentWithoutMoment,
    /// `content` answers an item without it with an empty one.
    ContentGuessed,
    /// A later content of the same item is ignored.
    FirstContentWins,
    /// `open` is refused while a rebuild runs.
    ReadersWait,
    /// An item with a long path is dropped without an error.
    LongPathsLost,
}

/// A fake store with one fault.
struct Broken {
    fault: Fault,
    inner: FakeIndexStore,
    last: RefCell<Option<IndexBuild>>,
    rebuilding: Cell<bool>,
}

impl Broken {
    fn new(fault: Fault) -> Self {
        Self {
            fault,
            inner: FakeIndexStore::default(),
            last: RefCell::new(None),
            rebuilding: Cell::new(false),
        }
    }
}

struct BrokenIndex<'a> {
    store: &'a Broken,
    index: FakeIndex,
}

impl BrokenIndex<'_> {
    /// The index a query reads: its own, or with `ReadersFollow` the latest one committed.
    fn current(&self) -> std::borrow::Cow<'_, FakeIndex> {
        if self.store.fault == Fault::ReadersFollow {
            std::borrow::Cow::Owned(
                self.store
                    .inner
                    .open()
                    .unwrap_or_else(|_| self.index.clone()),
            )
        } else {
            std::borrow::Cow::Borrowed(&self.index)
        }
    }
}

impl ContentIndex for BrokenIndex<'_> {
    fn states(
        &self,
    ) -> Result<
        std::collections::BTreeMap<application::index::RecordName, application::index::RecordState>,
        application::index::IndexError,
    > {
        self.current().states()
    }

    fn asked_for(
        &self,
        asked: &application::index::Asked,
    ) -> Result<
        std::collections::BTreeSet<domain::content::ContentId>,
        application::index::IndexError,
    > {
        self.current().asked_for(asked)
    }

    fn former(
        &self,
    ) -> Result<
        std::collections::BTreeMap<domain::address::Target, Vec<application::index::FormerAddress>>,
        application::index::IndexError,
    > {
        self.current().former()
    }

    fn build(&self) -> &IndexBuild {
        self.index.build()
    }

    fn pattern(
        &self,
        name: &domain::content::PatternName,
    ) -> Result<Option<String>, application::index::IndexError> {
        self.current().pattern(name)
    }

    fn content(&self, id: &ContentId) -> Result<Option<StoredContent>, IndexError> {
        let found = self.current().content(id)?;
        Ok(match self.store.fault {
            Fault::ContentWithoutMoment => found.map(|stored| StoredContent {
                from: None,
                ..stored
            }),
            Fault::ContentGuessed => found.or_else(|| {
                Some(StoredContent {
                    content: domain::html::RenderedContent::default(),
                    from: None,
                })
            }),
            _ => found,
        })
    }

    fn search(
        &self,
        moment: jiff::Timestamp,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError> {
        let index = self.current();
        let (mut asked, mut moment, mut offset) = (*search, moment, offset);
        match self.store.fault {
            Fault::SearchSeesHidden => moment = jiff::Timestamp::MAX,
            Fault::SearchByMatchOnly => asked.by_date = false,
            Fault::SearchPageRepeated => offset = 0,
            Fault::SearchAmongAll => asked.among = Among::All,
            _ => {}
        }
        let found = index.search(moment, &asked, offset, limit)?;
        let on_page = u64::try_from(found.items.len()).unwrap_or(u64::MAX);
        Ok(match self.store.fault {
            Fault::SearchCountsPage => Matches {
                total: on_page,
                ..found
            },
            Fault::SearchGuesses if found.total == 0 => Matches { total: 1, ..found },
            _ => found,
        })
    }

    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError> {
        let index = self.current();
        let found = index.redirect(key)?;
        if self.store.fault == Fault::RedirectGuessed && found.is_none() {
            return Ok(index.redirects(None, 1)?.into_iter().next());
        }
        Ok(found)
    }

    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError> {
        let index = self.current();
        let mut found = index.redirects(after, limit)?;
        match self.store.fault {
            Fault::RedirectsReversed => found.reverse(),
            Fault::RedirectRepeated => {
                let again = after.map(|after| index.redirect(after)).transpose()?;
                found = again.flatten().into_iter().chain(found).collect();
            }
            _ => {}
        }
        Ok(found)
    }

    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError> {
        let found = self.current().by_address(key)?;
        if self.store.fault == Fault::AddressGuessed {
            return Ok(found.or(Some(Target::Listing(ContentKind::Post))));
        }
        Ok(found)
    }

    fn around(&self, moment: jiff::Timestamp, id: &ContentId) -> Result<Around, IndexError> {
        let index = self.current();
        match self.store.fault {
            Fault::HiddenNeighbour => index.around(jiff::Timestamp::MAX, id),
            Fault::NeighboursSwapped => index.around(moment, id).map(|around| Around {
                older: around.newer,
                newer: around.older,
            }),
            _ => index.around(moment, id),
        }
    }

    fn between(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        from: jiff::Timestamp,
        until: jiff::Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let (kind, until) = match (self.store.fault, kind) {
            (Fault::OtherKindBetween, ContentKind::Custom(_)) => (ContentKind::Post, until),
            (Fault::RangeEndIncluded, _) => (
                kind,
                until
                    .checked_add(jiff::SignedDuration::from_nanos(1))
                    .unwrap_or(until),
            ),
            _ => (kind, until),
        };
        self.current()
            .between(moment, kind, from, until, offset, limit)
    }

    fn by_author(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let moment = if self.store.fault == Fault::HiddenByAuthor {
            jiff::Timestamp::MAX
        } else {
            moment
        };
        self.current()
            .by_author(moment, kind, author, offset, limit)
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        if self.store.fault == Fault::Forgets {
            Ok(None)
        } else {
            self.current().get(id)
        }
    }

    fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        if self.store.fault == Fault::DescribedWithBody {
            self.current().get(id)
        } else {
            self.current().described(id)
        }
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        self.current().by_slug(kind, parent, slug)
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let kind = match (self.store.fault, kind) {
            (Fault::KindsMixed, ContentKind::Custom(_)) => ContentKind::Post,
            _ => kind,
        };
        self.current().newest_first(kind, offset, limit)
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<jiff::Timestamp>,
    ) -> Result<Vec<ContentId>, IndexError> {
        let at = at.filter(|_| self.store.fault != Fault::ChildrenHidden);
        let mut children = self.current().children(kind, parent, at)?;
        if self.store.fault == Fault::ChildrenReversed {
            children.reverse();
        }
        Ok(children)
    }

    fn visible(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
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
        let hierarchical = self.index.build().types.is_hierarchical(kind) == Some(true);
        if self.store.fault == Fault::WrongShapeAnswered && hierarchical {
            return self
                .current()
                .children(kind, None, None)
                .map(|top| window(top, offset, limit));
        }
        self.current().visible(moment, kind, which, offset, limit)
    }

    fn visible_count(&self, moment: jiff::Timestamp, kind: ContentKind) -> Result<u64, IndexError> {
        let moment = match self.store.fault {
            Fault::CountsHidden => jiff::Timestamp::MAX,
            _ => moment,
        };
        self.current().visible_count(moment, kind)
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

    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError> {
        let mut terms = self.current().terms(taxonomy)?;
        if self.store.fault == Fault::TermsReversed {
            terms.reverse();
        }
        Ok(terms)
    }

    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError> {
        self.current().term(id)
    }

    fn term_items(
        &self,
        moment: jiff::Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let index = self.current();
        match self.store.fault {
            Fault::DescendantsLeftOut => {
                let all = index.term_items(moment, term, kind, 0, u64::MAX)?;
                let exact: Vec<ContentId> = all
                    .into_iter()
                    .filter(|id| {
                        index
                            .get(id)
                            .is_ok_and(|item| item.is_some_and(|item| item.terms.contains(term)))
                    })
                    .collect();
                Ok(window(exact, offset, limit))
            }
            Fault::CustomUnhidden if matches!(kind, ContentKind::Custom(_)) => {
                index.term_items(jiff::Timestamp::MAX, term, kind, offset, limit)
            }
            Fault::HiddenInArchive => {
                index.term_items(jiff::Timestamp::MAX, term, kind, offset, limit)
            }
            Fault::ItemTwice => {
                let mut all = index.term_items(moment, term, kind, 0, u64::MAX)?;
                if let Some(first) = all.first().cloned() {
                    all.insert(0, first);
                }
                Ok(window(all, offset, limit))
            }
            Fault::PagesByDate if kind == ContentKind::Page => {
                let mut all = index.term_items(moment, term, kind, 0, u64::MAX)?;
                all.sort_by_key(|id| {
                    index
                        .get(id)
                        .ok()
                        .flatten()
                        .map(|item| std::cmp::Reverse(item.visible_from))
                });
                Ok(window(all, offset, limit))
            }
            _ => index.term_items(moment, term, kind, offset, limit),
        }
    }

    fn filtered(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let terms = if self.store.fault == Fault::FilterAny {
            terms.get(..1).unwrap_or(terms)
        } else {
            terms
        };
        self.current().filtered(moment, kind, terms, offset, limit)
    }

    fn query(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let index = self.current();
        let moment = if self.store.fault == Fault::HiddenMatch {
            jiff::Timestamp::MAX
        } else {
            moment
        };
        let mut all = index.query(moment, kind, query, 0, u64::MAX)?;
        // An item's fields with its kind's defaults.
        let fields = |id: &ContentId| -> domain::content::Fields {
            let types = &index.build().types;
            index
                .get(id)
                .ok()
                .flatten()
                .zip(types.get(id.kind()))
                .map_or_else(domain::content::Fields::default, |(item, declared)| {
                    declared.complete(&item.item.details().fields).into_owned()
                })
        };
        let contains = query
            .conditions
            .iter()
            .any(|condition| matches!(condition.test, Test::Contains(_)));
        match (self.store.fault, &query.sort) {
            (Fault::NoValueFirst, Some((name, _))) => {
                all.sort_by_key(|id| fields(id).get(name).is_some());
            }
            (Fault::ListTwice, _) if contains => {
                all = all.into_iter().flat_map(|id| [id.clone(), id]).collect();
            }
            (Fault::RangeExclusive, _) => all.retain(|id| {
                let fields = fields(id);
                query
                    .conditions
                    .iter()
                    .all(|condition| match &condition.test {
                        Test::Between {
                            from: Some(from), ..
                        } => fields
                            .get(&condition.field)
                            .is_none_or(|value| !order(value, from).is_eq()),
                        _ => true,
                    })
            }),
            (Fault::TiesReversed, _) => {
                all.reverse();
                all.sort_by(|a, b| query.compare(&fields(a), &fields(b)));
            }
            _ => {}
        }
        Ok(window(all, offset, limit))
    }
}

/// At most `limit` of `ids` from position `offset`.
fn window(ids: Vec<ContentId>, offset: u64, limit: u64) -> Vec<ContentId> {
    let skip = usize::try_from(offset).unwrap_or(usize::MAX);
    let take = usize::try_from(limit).unwrap_or(usize::MAX);
    ids.into_iter().skip(skip).take(take).collect()
}

struct BrokenRebuild<'a> {
    store: &'a Broken,
    inner: Option<FakeRebuild>,
    put: Vec<ContentId>,
    redirected: Vec<AddressKey>,
    contents: Vec<ContentId>,
    held: Option<(IndexedItem, Option<ItemWords>)>,
    committed: Cell<bool>,
}

impl IndexRebuild for BrokenRebuild<'_> {
    fn put_state(
        &mut self,
        name: &application::index::RecordName,
        state: &application::index::RecordState,
    ) -> Result<(), application::index::IndexError> {
        let inner = self.inner.as_mut();
        inner.map_or(Ok(()), |inner| inner.put_state(name, state))
    }

    fn put_asked(
        &mut self,
        id: &ContentId,
        asked: &std::collections::BTreeSet<application::index::Asked>,
    ) -> Result<(), application::index::IndexError> {
        let inner = self.inner.as_mut();
        inner.map_or(Ok(()), |inner| inner.put_asked(id, asked))
    }

    fn put_former(
        &mut self,
        target: &domain::address::Target,
        former: &[application::index::FormerAddress],
    ) -> Result<(), application::index::IndexError> {
        let inner = self.inner.as_mut();
        inner.map_or(Ok(()), |inner| inner.put_former(target, former))
    }

    fn put_pattern(
        &mut self,
        name: &domain::content::PatternName,
        body: &str,
    ) -> Result<(), IndexError> {
        if self.store.fault == Fault::PatternsLost {
            return Ok(());
        }
        let inner = self.inner.as_mut();
        inner.map_or(Ok(()), |inner| inner.put_pattern(name, body))
    }

    fn put(&mut self, item: &IndexedItem, words: Option<&ItemWords>) -> Result<(), IndexError> {
        let id = item.item.id();
        if self.store.fault == Fault::NoPut {
            return Err(IndexError::Damaged {
                reason: "told to fail".to_owned(),
            });
        }
        if self.store.fault == Fault::FirstPutWins && self.put.contains(&id)
            || self.store.fault == Fault::LongPathsLost && id.path().as_str().len() > 1000
        {
            return Ok(());
        }
        self.put.push(id);
        if self.store.fault == Fault::LosesLast {
            let given = (item.clone(), words.cloned());
            if let Some((item, words)) = self.held.replace(given) {
                let inner = self.inner.as_mut();
                return inner.map_or(Ok(()), |inner| inner.put(&item, words.as_ref()));
            }
            return Ok(());
        }
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put(item, words))
    }

    fn put_content(&mut self, id: &ContentId, content: &StoredContent) -> Result<(), IndexError> {
        if self.store.fault == Fault::FirstContentWins && self.contents.contains(id) {
            return Ok(());
        }
        self.contents.push(id.clone());
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put_content(id, content))
    }

    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put_term(term))
    }

    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError> {
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put_address(address, target))
    }

    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        let key = redirect.address().key();
        if self.store.fault == Fault::FirstRedirectWins && self.redirected.contains(&key) {
            return Ok(());
        }
        self.redirected.push(key);
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put_redirect(redirect))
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
        self.store.rebuilding.set(false);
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
    type Update = <FakeIndexStore as IndexStore>::Update;

    fn update(
        &self,
        types: &domain::content::ContentTypes,
    ) -> Result<Self::Update, application::index::IndexError> {
        self.inner.update(types)
    }

    fn tidy(&self) -> Result<(), application::index::IndexError> {
        self.inner.tidy()
    }

    fn open(&self) -> Result<BrokenIndex<'a>, IndexError> {
        if self.fault == Fault::ReadersWait && self.rebuilding.get() {
            return Err(IndexError::InUse);
        }
        let opened = match self.inner.open() {
            Err(IndexError::Missing) if self.fault == Fault::NoMissing => {
                let empty = FakeIndexStore::default();
                let build = sample_build();
                empty.rebuild(&build.types)?.commit(&build)?;
                empty.open()
            }
            other => other,
        };
        opened.map(|index| BrokenIndex { store: self, index })
    }

    fn rebuild(&self, types: &ContentTypes) -> Result<BrokenRebuild<'a>, IndexError> {
        let inner = match self.inner.rebuild(types) {
            Err(IndexError::InUse) if self.fault == Fault::NoInUse => {
                FakeIndexStore::default().rebuild(types)
            }
            _ if self.fault == Fault::NoRebuild => Err(IndexError::Damaged {
                reason: "told to fail".to_owned(),
            }),
            other => other,
        }?;
        self.rebuilding.set(true);
        Ok(BrokenRebuild {
            store: self,
            inner: Some(inner),
            put: Vec::new(),
            redirected: Vec::new(),
            contents: Vec::new(),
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
        program: application::index::PROGRAM.to_owned(),
        commit: domain::repository::CommitId::parse("3333333333333333333333333333333333333333")
            .unwrap(),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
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

/// The rule every fault of what an index holds breaks.
const ANSWER_RULE: &str = "answer every query as the contract says";

/// The rule every fault of `term_items` breaks.
const ARCHIVE_RULE: &str = "term_items must list the items of a term and the terms below it";

/// The rule every fault of `query` breaks.
const QUERY_RULE: &str =
    "query must list the items of a kind visible at the moment meeting every condition";

#[test]
fn the_suite_catches_every_broken_rule() {
    let items = all_samples();
    let terms = indexed_terms(&items);
    for (fault, rule) in [
        (Fault::NoMissing, "open must fail with Missing"),
        (Fault::Forgets, ANSWER_RULE),
        (Fault::DescribedWithBody, ANSWER_RULE),
        (Fault::ChildrenReversed, ANSWER_RULE),
        (Fault::ChildrenHidden, ANSWER_RULE),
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
            "visible must list the items of a dated kind visible at the moment",
        ),
        (
            Fault::CountsHidden,
            "visible must list the items of a dated kind visible at the moment",
        ),
        (
            Fault::StickyInNot,
            "visible must list the items of a dated kind visible at the moment",
        ),
        (Fault::HiddenNeighbour, "around must give"),
        (Fault::NeighboursSwapped, "around must give"),
        (
            Fault::NextIncludesMoment,
            "next_change must give the earliest instant after the moment",
        ),
        (
            Fault::TermsReversed,
            "terms must list a taxonomy's terms in path order",
        ),
        (Fault::DescendantsLeftOut, ARCHIVE_RULE),
        (Fault::HiddenInArchive, ARCHIVE_RULE),
        (Fault::ItemTwice, ARCHIVE_RULE),
        (Fault::PagesByDate, ARCHIVE_RULE),
        (
            Fault::FilterAny,
            "filtered must list the items of a dated kind visible at the moment holding every term",
        ),
        (Fault::KindsMixed, ANSWER_RULE),
        (
            Fault::WrongShapeAnswered,
            "visible must list the items of a dated kind visible at the moment",
        ),
        (Fault::CustomUnhidden, ARCHIVE_RULE),
        (Fault::NoValueFirst, QUERY_RULE),
        (Fault::HiddenMatch, QUERY_RULE),
        (Fault::ListTwice, QUERY_RULE),
        (Fault::RangeExclusive, QUERY_RULE),
        (Fault::TiesReversed, QUERY_RULE),
        (Fault::RangeEndIncluded, "between must list"),
        (Fault::OtherKindBetween, "between must list"),
        (Fault::HiddenByAuthor, "by_author must list"),
        (Fault::AddressGuessed, "by_address must answer"),
        (Fault::RedirectGuessed, "redirect must answer"),
        (Fault::RedirectsReversed, "redirects must list"),
        (Fault::RedirectRepeated, "redirects must list"),
        (Fault::FirstRedirectWins, "a later put_redirect"),
        (Fault::ReadersWait, "opening while a rebuild runs"),
    ] {
        // Each store lives for the rest of the test, as the suite holds them by reference.
        let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(fault))) };
        let found = index_store::check(leaked, &items, &terms, &zone()).unwrap_err();
        assert!(found.contains(rule), "{fault:?}: {found}");
    }
}

#[test]
fn the_suite_catches_every_broken_rule_of_stored_content() {
    let items = all_samples();
    let terms = indexed_terms(&items);
    for (fault, rule) in [
        (Fault::PatternsLost, "pattern must give what"),
        (Fault::ContentWithoutMoment, "content must give what"),
        (Fault::FirstContentWins, "content must give what"),
        (Fault::ContentGuessed, "content must give nothing"),
    ] {
        let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(fault))) };
        let found = index_store::check(leaked, &items, &terms, &zone()).unwrap_err();
        assert!(found.contains(rule), "{fault:?}: {found}");
    }
}

#[test]
fn the_fake_conforms_for_searches() {
    for seed in 1..=8 {
        index_search::check_search(FakeIndexStore::default, &all_samples(), &zone(), seed).unwrap();
    }
}

#[test]
fn the_suite_catches_a_store_that_searches_wrongly() {
    for (fault, rule) in [
        (Fault::SearchSeesHidden, "search must find what"),
        (Fault::SearchByMatchOnly, "search must find what"),
        (Fault::SearchPageRepeated, "search must find what"),
        (Fault::SearchAmongAll, "search must find what"),
        (Fault::SearchCountsPage, "search must find what"),
        (Fault::SearchGuesses, "search must find nothing"),
        (Fault::NoPut, "search must find nothing"),
    ] {
        let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(fault))) };
        let found = index_search::check_search(leaked, &all_samples(), &zone(), 1).unwrap_err();
        assert!(found.contains(rule), "{fault:?}: {found}");
    }
}

#[test]
fn the_suite_catches_a_store_that_loses_long_paths() {
    let items = all_samples();
    let terms = indexed_terms(&items);
    let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(Fault::LongPathsLost))) };
    let found = index_store::check_longest(leaked, &items, &terms, &zone()).unwrap_err();
    assert!(found.contains("the longest paths and values"), "{found}");
}

#[test]
fn the_fake_reports_a_damaged_or_stale_index_and_a_running_rebuild() {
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
        .being_rebuilt();
    assert!(held.open().is_ok());
    let types = ContentTypes::default();
    assert_eq!(held.rebuild(&types).unwrap_err(), IndexError::InUse);
}

#[test]
fn the_fake_fails_reading_one_item_of_an_index_it_has() {
    let items = sample_indexed_items();
    let id = items[0].item.id();
    let other = items[1].item.id();
    let store = FakeIndexStore::default()
        .with_index(sample_build(), &items)
        .failing_get(id.clone());
    let index = store.open().unwrap();
    assert!(matches!(index.get(&id), Err(IndexError::Damaged { .. })));
    assert!(index.get(&other).unwrap().is_some());
    let empty = FakeIndexStore::default().failing_get(id);
    assert!(matches!(empty.open(), Err(IndexError::Missing)));
}

#[test]
fn the_fake_fails_reading_and_writing_stored_content_when_told_to() {
    let items = sample_indexed_items();
    let id = items[0].item.id();
    let store = FakeIndexStore::default()
        .with_index(sample_build(), &items)
        .failing_content(id.clone());
    let index = store.open().unwrap();
    assert!(matches!(
        index.content(&id),
        Err(IndexError::Damaged { .. })
    ));
    assert!(index.get(&id).unwrap().is_some());
    let empty = FakeIndexStore::default().failing_content(id.clone());
    assert!(matches!(empty.open(), Err(IndexError::Missing)));
    let failing = empty.failing_put_content();
    let mut rebuild = failing.rebuild(&ContentTypes::default()).unwrap();
    let content = StoredContent {
        content: domain::html::RenderedContent::default(),
        from: None,
    };
    assert!(matches!(
        rebuild.put_content(&id, &content),
        Err(IndexError::Unwritable { .. })
    ));
}

/// A search that sees hidden items, and one that counts wrongly, are told (specs/030-site-search SC-007).
#[test]
fn random_sites_catch_a_search_that_tells_of_hidden_items() {
    let check = |fault| {
        let leaked = || -> &'static Broken { Box::leak(Box::new(Broken::new(fault))) };
        (0..20).try_fold(0, |sum, seed| {
            index_search::check_hidden(leaked, &all_samples(), &zone(), (seed, 5))
                .map(|found| sum + found)
        })
    };
    for fault in [Fault::SearchSeesHidden, Fault::SearchCountsPage] {
        let told = check(fault).unwrap_err();
        assert!(told.contains("without and with hidden items"), "{told}");
    }
    let told = check(Fault::NoRebuild).unwrap_err();
    assert!(!told.contains("hidden"), "{told}");
    let sound = |seed| {
        index_search::check_hidden(FakeIndexStore::default, &all_samples(), &zone(), (seed, 5))
    };
    assert!((0..20).map(|seed| sound(seed).unwrap()).sum::<usize>() > 10);
}

#[test]
fn a_reader_that_follows_updates_is_found() {
    let broken = Broken::new(Fault::ReadersFollow);
    let items = testkit::content::sample_indexed_items();
    let said = testkit::conformance::index_update::check(|| &broken, &items, &zone()).unwrap_err();
    assert!(said.contains("a reader keeps the state"), "{said}");
}
