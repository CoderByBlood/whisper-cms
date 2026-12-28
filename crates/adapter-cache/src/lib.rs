//! Keeping rendered content, the sizes of listings, the menus with the widgets, and cleaned snippets in memory for reuse, within
//! a limit (specs/018-server-runtime research R6, specs/025-theme-runtime research R6,
//! specs/026-plugin-response-proposals research R6).

mod snippets;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::serving::{Kept, KeptPrepared, Prepared, RenderedItems, Validity};
use domain::address::Target;
use domain::content::{ContentId, ContentKind};
use domain::html::RenderedContent;
use jiff::Timestamp;

pub use snippets::MemorySnippets;

/// One result may take this part of the limit. A larger one is given but not kept, as it would push
/// out many others.
const LARGEST_PART: usize = 8;

/// Keeps rendered content in memory, at most a fixed number of bytes of it. What was not used for the
/// longest time goes first. It is lost when the program ends.
#[derive(Debug)]
pub struct MemoryItems {
    limit: usize,
    /// Interior mutability: requests on every thread share what is kept. Held only to look up and to
    /// put in, never while content is made.
    shelf: Mutex<Shelf>,
    /// How many items listings and archives hold. Interior mutability, for the same reason.
    counts: Mutex<HashMap<(Target, ContentKind), (u64, Validity)>>,
    /// The menus. Interior mutability, for the same reason; every page reads them, which is one lock and
    /// one count.
    prepared: Mutex<Option<KeptPrepared>>,
}

/// The most sizes of listings that are kept, a few hundred bytes each. All are forgotten when there
/// would be more.
const COUNTS: usize = 4_096;

/// What is kept, and the items whose content is being made.
#[derive(Debug, Default)]
struct Shelf {
    entries: HashMap<ContentId, Entry>,
    /// The items kept, by their last use, the oldest first.
    order: BTreeMap<u64, ContentId>,
    /// The bytes that the entries take.
    size: usize,
    /// Counts the uses.
    uses: u64,
    /// A turn for each item whose content is being made. Whoever has it makes the content, and others
    /// who ask for the same item wait for it. Interior mutability, for the same reason.
    turns: HashMap<ContentId, Arc<Mutex<()>>>,
}

/// One item's content.
#[derive(Debug)]
struct Entry {
    kept: Kept,
    size: usize,
    /// Its last use: its place in the order.
    used: u64,
}

impl Shelf {
    /// The content of `id`, if it is kept and valid at `moment`, as used now.
    fn find(&mut self, id: &ContentId, moment: Timestamp) -> Option<Arc<RenderedContent>> {
        self.entries
            .get_mut(id)
            .filter(|entry| entry.kept.validity.holds(moment))
            .map(|entry| {
                self.uses += 1;
                self.order.remove(&entry.used);
                self.order.insert(self.uses, id.clone());
                entry.used = self.uses;
                Arc::clone(&entry.kept.content)
            })
    }

    /// Keeps `kept` as the content of `id` instead of what was kept, and removes what was not used for
    /// longest until all of it fits in `limit`.
    fn put(&mut self, id: &ContentId, kept: Kept, limit: usize) {
        self.remove(id);
        // Its identity is kept twice.
        let names = 2 * (size_of_val(id) + id.path().to_string().len());
        let size = kept.size() + size_of::<Entry>() + names;
        if size > limit / LARGEST_PART {
            return;
        }
        while self.size + size > limit
            && let Some((_, oldest)) = self.order.pop_first()
        {
            self.remove(&oldest);
        }
        self.uses += 1;
        self.size += size;
        self.order.insert(self.uses, id.clone());
        let used = self.uses;
        self.entries.insert(id.clone(), Entry { kept, size, used });
    }

    fn remove(&mut self, id: &ContentId) {
        if let Some(removed) = self.entries.remove(id) {
            self.order.remove(&removed.used);
            self.size -= removed.size;
        }
    }

    /// The turn to make the content of `id`.
    fn turn(&mut self, id: &ContentId) -> Arc<Mutex<()>> {
        Arc::clone(self.turns.entry(id.clone()).or_default())
    }

    /// Forgets the `turn` of `id` when nobody else waits for it.
    fn finish(&mut self, id: &ContentId, turn: Arc<Mutex<()>>) {
        drop(turn);
        // Others take theirs while they hold the shelf, so none can be added now.
        self.turns
            .retain(|waited, turn| waited != id || Arc::strong_count(turn) > 1);
    }
}

impl MemoryItems {
    /// Keeps nothing yet, and then never more than about `limit` bytes.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            shelf: Mutex::default(),
            counts: Mutex::default(),
            prepared: Mutex::default(),
        }
    }

    fn counts(&self) -> MutexGuard<'_, HashMap<(Target, ContentKind), (u64, Validity)>> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RenderedItems for MemoryItems {
    fn get_or_make<E>(
        &self,
        id: &ContentId,
        moment: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E> {
        let found = self.shelf().find(id, moment);
        if let Some(content) = found {
            return Ok((content, false));
        }
        let turn = self.shelf().turn(id);
        // When `make` panics, the next one to ask makes the content.
        let mine = turn.lock().unwrap_or_else(PoisonError::into_inner);
        // Someone else may have made it while this call waited.
        let found = self.shelf().find(id, moment);
        let given = found.map_or_else(
            || {
                make().map(|kept| {
                    let content = Arc::clone(&kept.content);
                    self.shelf().put(id, kept, self.limit);
                    (content, true)
                })
            },
            |content| Ok((content, false)),
        );
        drop(mine);
        self.shelf().finish(id, turn);
        given
    }

    fn get_or_count<E>(
        &self,
        target: &Target,
        kind: ContentKind,
        moment: Timestamp,
        count: impl FnOnce() -> Result<(u64, Validity), E>,
    ) -> Result<u64, E> {
        let key = (target.clone(), kind);
        let kept = self.counts().get(&key).copied();
        if let Some((number, _)) = kept.filter(|(_, validity)| validity.holds(moment)) {
            return Ok(number);
        }
        // Counting is short, so those who ask at the same time do not wait for each other.
        count().map(|counted| {
            let mut counts = self.counts();
            if counts.len() >= COUNTS {
                counts.clear();
            }
            counts.insert(key, counted);
            counted.0
        })
    }
    fn get_or_prepare<E>(
        &self,
        moment: Timestamp,
        make: impl FnOnce() -> Result<KeptPrepared, E>,
    ) -> Result<Arc<Prepared>, E> {
        // Held while they are made, so that those who ask at the same time wait for them.
        let mut kept = self.prepared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.as_ref().filter(|kept| kept.validity.holds(moment)) {
            return Ok(Arc::clone(&found.prepared));
        }
        make().map(|fresh| Arc::clone(&kept.insert(fresh).prepared))
    }

    fn without(&self, changed: &BTreeSet<ContentId>) -> Self {
        let there = self.shelf();
        let ids = there.order.values().filter(|id| !changed.contains(id));
        let stays =
            ids.filter_map(|id| there.entries.get(id).map(|entry| (id, entry.kept.clone())));
        let mut fresh = Shelf::default();
        stays.for_each(|(id, kept)| fresh.put(id, kept, self.limit));
        Self {
            shelf: Mutex::new(fresh),
            ..Self::new(self.limit)
        }
    }
}
