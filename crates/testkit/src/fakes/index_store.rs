//! The in-memory fake of the `IndexStore` port.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::index::{
    Around, Asked, ContentIndex, FieldQuery, FormerAddress, INDEX_SCHEMA_VERSION, IndexBuild,
    IndexError, IndexRebuild, IndexStore, IndexUpdate, IndexedItem, IndexedTerm, Matches,
    RecordName, RecordState, Search, StoredContent,
};
use domain::address::{Address, AddressKey, Target};
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentTypes, PatternName, Slug,
    Sticky, TaxonomySlug, TermId,
};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use domain::search::ItemWords;
use jiff::Timestamp;

use super::sitemap_store::SitemapState;
use crate::plain_search::plain_search;

/// A committed index: its build record, its items, and its terms, by identity, and what each
/// stored address names, by key.
#[derive(Clone, Debug)]
struct Committed {
    build: IndexBuild,
    items: BTreeMap<ContentId, IndexedItem>,
    terms: BTreeMap<TermId, IndexedTerm>,
    addresses: BTreeMap<AddressKey, Target>,
    redirects: BTreeMap<AddressKey, StoredRedirect>,
    contents: BTreeMap<ContentId, StoredContent>,
    words: BTreeMap<ContentId, ItemWords>,
    patterns: BTreeMap<PatternName, String>,
    states: BTreeMap<RecordName, RecordState>,
    asked: BTreeMap<ContentId, BTreeSet<Asked>>,
    former: BTreeMap<Target, Vec<FormerAddress>>,
    /// The item that cannot be read, if any.
    unreadable: Option<ContentId>,
    /// The item whose stored content cannot be read, if any.
    unreadable_content: Option<ContentId>,
}

/// The state every handle on one fake store shares.
#[derive(Debug, Default)]
pub(super) struct Shared {
    committed: Option<Committed>,
    damaged: bool,
    rebuilding: bool,
    failure: Option<Failure>,
    commits: usize,
    /// The sitemap, which no rebuild changes.
    pub(super) sitemap: SitemapState,
}

/// A failure the fake was told to give.
#[derive(Clone, Copy, Debug)]
enum Failure {
    /// Every `put` after this many items fails.
    PutAfter(usize),
    /// Every `put_term` fails.
    PutTerm,
    /// Every `put_address` fails.
    PutAddress,
    /// Every `put_redirect` fails.
    PutRedirect,
    /// Every `put_content` fails.
    PutContent,
    /// Every `put_pattern` fails.
    PutPattern,
    /// Every commit fails.
    Commit,
}

/// An index in memory with the semantics of the port: readers keep the index they opened, a
/// rebuild replaces it whole at its commit, and a second rebuild while one runs is refused with
/// `InUse`. Switches make it damaged, being rebuilt by another process, or failing part-way through a
/// rebuild, for the tests of what uses it.
#[derive(Clone, Debug, Default)]
pub struct FakeIndexStore {
    shared: Arc<Mutex<Shared>>,
}

impl FakeIndexStore {
    pub(super) fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A store already holding `items` built as `build`, which may have another schema version,
    /// and no terms.
    #[must_use]
    pub fn with_index(self, build: IndexBuild, items: &[IndexedItem]) -> Self {
        self.with_terms_index(build, items, &[])
    }

    /// A store already holding `items` and `terms` built as `build`, with the addresses of the
    /// items and terms that have one and of the kinds' listings.
    #[must_use]
    pub fn with_terms_index(
        self,
        build: IndexBuild,
        items: &[IndexedItem],
        terms: &[IndexedTerm],
    ) -> Self {
        let addresses = stored_addresses(&build, items, terms);
        let items = items
            .iter()
            .map(|item| (item.item.id(), item.clone()))
            .collect();
        let terms = terms
            .iter()
            .map(|term| (term.term.id().clone(), term.clone()))
            .collect();
        self.lock().committed = Some(Committed {
            build,
            items,
            terms,
            addresses,
            redirects: BTreeMap::new(),
            contents: BTreeMap::new(),
            words: BTreeMap::new(),
            patterns: BTreeMap::new(),
            states: BTreeMap::new(),
            asked: BTreeMap::new(),
            former: BTreeMap::new(),
            unreadable: None,
            unreadable_content: None,
        });
        self
    }

    /// The same store, its index also holding `redirects`.
    #[must_use]
    pub fn with_redirects(self, redirects: &[StoredRedirect]) -> Self {
        if let Some(committed) = &mut self.lock().committed {
            committed.redirects.extend(
                redirects
                    .iter()
                    .map(|redirect| (redirect.address().key(), redirect.clone())),
            );
        }
        self
    }

    /// The same store, in whose index the final HTML of the item `id` cannot be read, though the item
    /// can. Without an index it changes nothing.
    #[must_use]
    pub fn failing_content(self, id: ContentId) -> Self {
        if let Some(committed) = &mut self.lock().committed {
            committed.unreadable_content = Some(id);
        }
        self
    }

    /// The same store, its index opening but failing with `Damaged` when the item `id` is read.
    #[must_use]
    pub fn failing_get(self, id: ContentId) -> Self {
        if let Some(committed) = &mut self.lock().committed {
            committed.unreadable = Some(id);
        }
        self
    }

    /// A store whose index is damaged until it is rebuilt.
    #[must_use]
    pub fn damaged(self) -> Self {
        self.lock().damaged = true;
        self
    }

    /// A store that another process is rebuilding, so every rebuild is `InUse`. It can be opened.
    #[must_use]
    pub fn being_rebuilt(self) -> Self {
        self.lock().rebuilding = true;
        self
    }

    /// A store whose rebuilds fail with `Unwritable` when putting the item after the first `count`.
    #[must_use]
    pub fn failing_put_after(self, count: usize) -> Self {
        self.lock().failure = Some(Failure::PutAfter(count));
        self
    }

    /// A store whose rebuilds fail with `Unwritable` when putting any address.
    #[must_use]
    pub fn failing_put_address(self) -> Self {
        self.lock().failure = Some(Failure::PutAddress);
        self
    }

    /// A store whose rebuilds fail with `Unwritable` when putting any redirect.
    #[must_use]
    pub fn failing_put_redirect(self) -> Self {
        self.lock().failure = Some(Failure::PutRedirect);
        self
    }

    /// The same store, whose rebuilds fail at the first `put_content`.
    #[must_use]
    pub fn failing_put_content(self) -> Self {
        self.lock().failure = Some(Failure::PutContent);
        self
    }

    /// The same store, whose rebuilds fail at the first `put_pattern`.
    #[must_use]
    pub fn failing_put_pattern(self) -> Self {
        self.lock().failure = Some(Failure::PutPattern);
        self
    }

    /// A store whose rebuilds fail with `Unwritable` when putting any term.
    #[must_use]
    pub fn failing_put_term(self) -> Self {
        self.lock().failure = Some(Failure::PutTerm);
        self
    }

    /// A store whose every commit fails, as when the disk is full, leaving the index as it was.
    #[must_use]
    pub fn failing_commit(self) -> Self {
        self.lock().failure = Some(Failure::Commit);
        self
    }

    /// How many rebuilds have committed.
    #[must_use]
    pub fn commits(&self) -> usize {
        self.lock().commits
    }

    /// The items of the committed index, if there is one, whatever its schema or damage.
    #[must_use]
    pub fn committed_items(&self) -> Option<Vec<IndexedItem>> {
        self.lock()
            .committed
            .as_ref()
            .map(|committed| committed.items.values().cloned().collect())
    }
}

impl IndexStore for FakeIndexStore {
    type Index = FakeIndex;
    type Rebuild = FakeRebuild;
    type Update = FakeRebuild;

    fn open(&self) -> Result<FakeIndex, IndexError> {
        let shared = self.lock();
        if shared.damaged {
            return Err(IndexError::Damaged {
                reason: "the fake was told it is damaged".to_owned(),
            });
        }
        let committed = shared.committed.clone().ok_or(IndexError::Missing)?;
        if committed.build.schema_version == INDEX_SCHEMA_VERSION {
            Ok(FakeIndex(committed, Arc::default()))
        } else {
            Err(IndexError::Stale {
                found: committed.build.schema_version,
            })
        }
    }

    fn rebuild(&self, _types: &ContentTypes) -> Result<FakeRebuild, IndexError> {
        let mut shared = self.lock();
        if shared.rebuilding {
            return Err(IndexError::InUse);
        }
        shared.rebuilding = true;
        Ok(FakeRebuild {
            store: self.clone(),
            items: BTreeMap::new(),
            terms: BTreeMap::new(),
            addresses: BTreeMap::new(),
            redirects: BTreeMap::new(),
            contents: BTreeMap::new(),
            words: BTreeMap::new(),
            patterns: BTreeMap::new(),
            states: BTreeMap::new(),
            asked: BTreeMap::new(),
            former: BTreeMap::new(),
            failure: shared.failure,
        })
    }

    fn update(&self, types: &ContentTypes) -> Result<FakeRebuild, IndexError> {
        let FakeIndex(committed, _) = self.open()?;
        self.rebuild(types).map(|mut update| {
            update.items = committed.items;
            update.terms = committed.terms;
            update.addresses = committed.addresses;
            update.redirects = committed.redirects;
            update.contents = committed.contents;
            update.words = committed.words;
            update.patterns = committed.patterns;
            update.states = committed.states;
            update.asked = committed.asked;
            update.former = committed.former;
            update
        })
    }

    fn tidy(&self) -> Result<(), IndexError> {
        if self.lock().rebuilding {
            Err(IndexError::InUse)
        } else {
            Ok(())
        }
    }
}

/// A rebuild of a [`FakeIndexStore`], or an update, which begins with what is committed.
#[derive(Debug)]
pub struct FakeRebuild {
    store: FakeIndexStore,
    items: BTreeMap<ContentId, IndexedItem>,
    terms: BTreeMap<TermId, IndexedTerm>,
    addresses: BTreeMap<AddressKey, Target>,
    redirects: BTreeMap<AddressKey, StoredRedirect>,
    contents: BTreeMap<ContentId, StoredContent>,
    words: BTreeMap<ContentId, ItemWords>,
    patterns: BTreeMap<PatternName, String>,
    states: BTreeMap<RecordName, RecordState>,
    asked: BTreeMap<ContentId, BTreeSet<Asked>>,
    former: BTreeMap<Target, Vec<FormerAddress>>,
    /// What was to fail when the rebuild began.
    failure: Option<Failure>,
}

impl IndexRebuild for FakeRebuild {
    fn put(&mut self, item: &IndexedItem, words: Option<&ItemWords>) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutAfter(count)) if self.items.len() >= count) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told to fail".to_owned(),
            });
        }
        let id = item.item.id();
        self.words.remove(&id);
        self.words
            .extend(words.map(|words| (id.clone(), words.clone())));
        self.items.insert(id, item.clone());
        Ok(())
    }

    fn put_content(&mut self, id: &ContentId, content: &StoredContent) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutContent)) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told its contents fail".to_owned(),
            });
        }
        self.contents.insert(id.clone(), content.clone());
        Ok(())
    }

    fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutPattern)) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told its patterns fail".to_owned(),
            });
        }
        self.patterns.insert(name.clone(), body.to_owned());
        Ok(())
    }

    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutTerm)) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told its terms fail".to_owned(),
            });
        }
        self.terms.insert(term.term.id().clone(), term.clone());
        Ok(())
    }

    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutAddress)) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told its addresses fail".to_owned(),
            });
        }
        self.addresses.insert(address.key(), target.clone());
        Ok(())
    }

    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        if matches!(self.failure, Some(Failure::PutRedirect)) {
            return Err(IndexError::Unwritable {
                path: "fake".into(),
                reason: "the fake was told its redirects fail".to_owned(),
            });
        }
        self.redirects
            .insert(redirect.address().key(), redirect.clone());
        Ok(())
    }

    fn put_state(&mut self, name: &RecordName, state: &RecordState) -> Result<(), IndexError> {
        self.states.insert(name.clone(), state.clone());
        Ok(())
    }

    fn put_asked(&mut self, id: &ContentId, asked: &BTreeSet<Asked>) -> Result<(), IndexError> {
        self.asked.insert(id.clone(), asked.clone());
        Ok(())
    }

    fn put_former(&mut self, target: &Target, former: &[FormerAddress]) -> Result<(), IndexError> {
        self.former.insert(target.clone(), former.to_vec());
        Ok(())
    }

    fn commit(mut self, build: &IndexBuild) -> Result<(), IndexError> {
        let items = std::mem::take(&mut self.items);
        let terms = std::mem::take(&mut self.terms);
        let addresses = std::mem::take(&mut self.addresses);
        let redirects = std::mem::take(&mut self.redirects);
        let contents = std::mem::take(&mut self.contents);
        let words = std::mem::take(&mut self.words);
        let patterns = std::mem::take(&mut self.patterns);
        let states = std::mem::take(&mut self.states);
        let asked = std::mem::take(&mut self.asked);
        let former = std::mem::take(&mut self.former);
        let mut shared = self.store.lock();
        if matches!(shared.failure, Some(Failure::Commit)) {
            return Err(IndexError::Damaged {
                reason: "the fake was told its commits fail".to_owned(),
            });
        }
        shared.committed = Some(Committed {
            build: build.clone(),
            items,
            terms,
            addresses,
            redirects,
            contents,
            words,
            patterns,
            states,
            asked,
            former,
            unreadable: None,
            unreadable_content: None,
        });
        shared.damaged = false;
        shared.commits += 1;
        Ok(())
    }
}

impl IndexUpdate for FakeRebuild {
    fn remove(&mut self, name: &RecordName) -> Result<(), IndexError> {
        self.states.remove(name);
        match name {
            RecordName::Item(id) => {
                self.items.remove(id);
                self.contents.remove(id);
                self.asked.remove(id);
                self.words.remove(id);
            }
            RecordName::Pattern(name) => drop(self.patterns.remove(name)),
            RecordName::Term(id) => drop(self.terms.remove(id)),
            RecordName::Address(key) => drop(self.addresses.remove(key)),
            RecordName::Redirect(key) => drop(self.redirects.remove(key)),
            RecordName::Former(target) => drop(self.former.remove(target)),
        }
        Ok(())
    }
}

impl Drop for FakeRebuild {
    fn drop(&mut self) {
        self.store.lock().rebuilding = false;
    }
}

/// A snapshot of a [`FakeIndexStore`]'s index, as it was when opened.
#[derive(Clone, Debug)]
pub struct FakeIndex(Committed, Arc<AtomicUsize>);

impl FakeIndex {
    /// How many texts were read since it was opened, however often each: items with their bodies, and stored
    /// contents.
    #[must_use]
    pub fn texts_read(&self) -> usize {
        self.1.load(Ordering::Relaxed)
    }

    /// The item `id`, if it can be read.
    fn found(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        if self.0.unreadable.as_ref() == Some(id) {
            return Err(IndexError::Damaged {
                reason: "the fake was told this item cannot be read".to_owned(),
            });
        }
        Ok(self.0.items.get(id).cloned())
    }

    fn items(&self) -> impl Iterator<Item = &IndexedItem> {
        self.0.items.values()
    }

    /// The items of `kind` visible at `moment` that hold every one of `terms`, each counting the
    /// terms below it: a dated kind's newest first, a hierarchical kind's by path; empty when a
    /// term is unknown.
    fn holding(&self, moment: Timestamp, terms: &[TermId], kind: ContentKind) -> Vec<ContentId> {
        if terms.iter().any(|term| !self.0.terms.contains_key(term)) {
            return Vec::new();
        }
        let mut found: Vec<_> = self
            .items()
            .filter(|item| item.item.kind() == kind && item.visible_from.at(moment))
            .filter(|item| {
                terms.iter().all(|term| {
                    item.terms.iter().any(|held| {
                        held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())
                    })
                })
            })
            .map(|item| {
                let order = match item.item {
                    ContentItem::Post(_) => Some(std::cmp::Reverse(item.visible_from)),
                    ContentItem::Page(_) => None,
                };
                (order, item.item.id())
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, id)| id).collect()
    }
}

/// What a rebuild stores for `items` and `terms` built as `build`: the address of each that has
/// one, and of each kind's listing.
fn stored_addresses(
    build: &IndexBuild,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> BTreeMap<AddressKey, Target> {
    let listings = build.types.kinds().filter_map(|kind| {
        build
            .addresses()
            .listing(kind)
            .map(|address| (address.key(), Target::Listing(kind)))
    });
    let items = items.iter().filter_map(|item| {
        item.address
            .as_ref()
            .map(|address| (address.key(), Target::Item(item.item.id())))
    });
    let terms = terms
        .iter()
        .map(|term| (term.address.key(), Target::Term(term.term.id().clone())));
    listings.chain(items).chain(terms).collect()
}

/// The identities of the items of a dated `kind` visible at `moment` that `keep` keeps, newest
/// first as `visible` orders them, at most `limit` from position `offset`.
fn dated_window<'a>(
    items: impl Iterator<Item = &'a IndexedItem>,
    moment: Timestamp,
    kind: ContentKind,
    keep: impl Fn(&IndexedItem) -> bool,
    (offset, limit): (u64, u64),
) -> Vec<ContentId> {
    let mut dated: Vec<_> = items
        .filter(|item| {
            matches!(item.item, ContentItem::Post(_))
                && item.item.kind() == kind
                && item.visible_from.at(moment)
                && keep(item)
        })
        .map(|item| (std::cmp::Reverse(item.visible_from), item.item.id()))
        .collect();
    dated.sort();
    window(dated.into_iter().map(|(_, id)| id).collect(), offset, limit)
}

/// At most `limit` of `ids` from position `offset`.
fn window(ids: Vec<ContentId>, offset: u64, limit: u64) -> Vec<ContentId> {
    let skip = usize::try_from(offset).unwrap_or(usize::MAX);
    let take = usize::try_from(limit).unwrap_or(usize::MAX);
    ids.into_iter().skip(skip).take(take).collect()
}

impl ContentIndex for FakeIndex {
    fn states(&self) -> Result<BTreeMap<RecordName, RecordState>, IndexError> {
        Ok(self.0.states.clone())
    }

    fn asked_for(&self, asked: &Asked) -> Result<BTreeSet<ContentId>, IndexError> {
        let all = self.0.asked.iter();
        let asking = all
            .filter(|(_, all)| all.contains(asked))
            .map(|(id, _)| id.clone());
        Ok(asking.collect())
    }

    fn former(&self) -> Result<BTreeMap<Target, Vec<FormerAddress>>, IndexError> {
        Ok(self.0.former.clone())
    }

    fn build(&self) -> &IndexBuild {
        &self.0.build
    }

    fn pattern(&self, name: &PatternName) -> Result<Option<String>, IndexError> {
        Ok(self.0.patterns.get(name).cloned())
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.found(id)
    }

    fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.found(id).map(|found| {
            found.map(|item| IndexedItem {
                body: String::new(),
                ..item
            })
        })
    }

    fn content(&self, id: &ContentId) -> Result<Option<StoredContent>, IndexError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        if self.0.unreadable_content.as_ref() == Some(id) {
            return Err(IndexError::Damaged {
                reason: "the fake was told this content cannot be read".to_owned(),
            });
        }
        Ok(self.0.contents.get(id).cloned())
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        Ok(self
            .items()
            .find(|item| {
                let item_parent = match &item.item {
                    ContentItem::Page(page) => page.parent(),
                    ContentItem::Post(_) => None,
                };
                item.item.kind() == kind
                    && item_parent == parent
                    && &item.item.details().slug == slug
            })
            .cloned())
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let mut dated: Vec<&IndexedItem> = self
            .items()
            .filter(|item| item.item.kind() == kind && matches!(item.item, ContentItem::Post(_)))
            .collect();
        // Newest first; undated last. `Reverse` on the instant, so equal dates keep identity order.
        dated.sort_by_key(|item| {
            let instant = item.item.details().dates.date().map(ContentDate::instant);
            (
                instant.is_none(),
                std::cmp::Reverse(instant),
                item.item.id(),
            )
        });
        Ok(window(
            dated.into_iter().map(|item| item.item.id()).collect(),
            offset,
            limit,
        ))
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<Timestamp>,
    ) -> Result<Vec<ContentId>, IndexError> {
        let mut children: Vec<&IndexedItem> = self
            .items()
            .filter(|item| match &item.item {
                ContentItem::Page(page) => page.kind() == kind && page.parent() == parent,
                ContentItem::Post(_) => false,
            })
            .filter(|item| at.is_none_or(|at| item.visible_from.at(at)))
            .collect();
        children.sort_by(|a, b| a.item.details().slug.cmp(&b.item.details().slug));
        Ok(children.into_iter().map(|item| item.item.id()).collect())
    }

    fn visible(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let mut dated: Vec<_> = self
            .items()
            .filter_map(|item| match &item.item {
                ContentItem::Post(post)
                    if post.kind() == kind
                        && item.visible_from.at(moment)
                        && which.takes(post.sticky()) =>
                {
                    Some((std::cmp::Reverse(item.visible_from), item.item.id()))
                }
                _ => None,
            })
            .collect();
        dated.sort();
        Ok(window(
            dated.into_iter().map(|(_, id)| id).collect(),
            offset,
            limit,
        ))
    }

    fn visible_count(&self, moment: Timestamp, kind: ContentKind) -> Result<u64, IndexError> {
        self.visible(moment, kind, Sticky::Any, 0, u64::MAX)
            .map(|items| u64::try_from(items.len()).unwrap_or(u64::MAX))
    }

    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError> {
        Ok(self
            .items()
            .filter_map(|item| item.visible_from.instant())
            .filter(|instant| *instant > after)
            .min())
    }

    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError> {
        Ok(self
            .0
            .terms
            .values()
            .filter(|term| term.term.id().taxonomy() == taxonomy)
            .cloned()
            .collect())
    }

    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError> {
        Ok(self.0.terms.get(id).cloned())
    }

    fn term_items(
        &self,
        moment: Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let holding = self.holding(moment, std::slice::from_ref(term), kind);
        Ok(window(holding, offset, limit))
    }

    fn filtered(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let hierarchical = self.0.build.types.is_hierarchical(kind) != Some(false);
        let holding = if terms.is_empty() || hierarchical {
            Vec::new()
        } else {
            self.holding(moment, terms, kind)
        };
        Ok(window(holding, offset, limit))
    }

    fn query(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let Some(declared) = self.0.build.types.get(kind) else {
            return Ok(Vec::new());
        };
        // The kind's order: a dated kind's newest first, then by path; a hierarchical kind's by
        // path. A stable sort by the query's field then keeps ties in it.
        let mut found: Vec<_> = self
            .items()
            .filter(|item| item.item.kind() == kind && item.visible_from.at(moment))
            .map(|item| {
                let order =
                    (!declared.hierarchical()).then_some(std::cmp::Reverse(item.visible_from));
                let fields = declared.complete(&item.item.details().fields);
                (order, item.item.id(), fields)
            })
            .filter(|(_, _, fields)| query.matches(fields))
            .collect();
        found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        found.sort_by(|a, b| query.compare(&a.2, &b.2));
        Ok(window(
            found.into_iter().map(|(_, id, _)| id).collect(),
            offset,
            limit,
        ))
    }

    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError> {
        Ok(self.0.addresses.get(key).cloned())
    }

    fn around(&self, moment: Timestamp, id: &ContentId) -> Result<Around, IndexError> {
        self.visible(moment, id.kind(), Sticky::Any, 0, u64::MAX)
            .map(|listed| {
                let at = listed.iter().position(|one| one == id);
                let beside = |at: Option<usize>| at.and_then(|at| listed.get(at)).cloned();
                Around {
                    older: beside(at.map(|at| at + 1)),
                    newer: beside(at.and_then(|at| at.checked_sub(1))),
                }
            })
    }

    fn between(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        from: Timestamp,
        until: Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let within = |item: &IndexedItem| {
            item.visible_from
                .instant()
                .is_some_and(|instant| from <= instant && instant < until)
        };
        Ok(dated_window(
            self.items(),
            moment,
            kind,
            within,
            (offset, limit),
        ))
    }

    fn by_author(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let by = |item: &IndexedItem| &item.item.details().author == author;
        Ok(dated_window(
            self.items(),
            moment,
            kind,
            by,
            (offset, limit),
        ))
    }
    fn search(
        &self,
        moment: Timestamp,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError> {
        let worded = self
            .items()
            .filter_map(|item| self.0.words.get(&item.item.id()).map(|words| (item, words)));
        let types = &self.0.build.types;
        Ok(plain_search(types, worded, moment, search, (offset, limit)))
    }

    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError> {
        Ok(self.0.redirects.get(key).cloned())
    }

    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError> {
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        Ok(self
            .0
            .redirects
            .iter()
            .filter(|(key, _)| after.is_none_or(|after| *key > after))
            .take(take)
            .map(|(_, redirect)| redirect.clone())
            .collect())
    }
}
