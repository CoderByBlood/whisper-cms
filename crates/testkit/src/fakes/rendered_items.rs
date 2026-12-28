//! The fake of the `RenderedItems` port.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use application::serving::{Kept, KeptPrepared, Prepared, RenderedItems, Validity};
use domain::address::Target;
use domain::content::{ContentId, ContentKind};
use domain::html::RenderedContent;
use jiff::Timestamp;

/// Rendered content in a map, emptied when it would pass its limit. A call waits for every other
/// one, so nothing is fresh twice.
#[derive(Debug)]
pub struct FakeRenderedItems {
    limit: usize,
    kept: Mutex<BTreeMap<ContentId, Kept>>,
    counts: Mutex<BTreeMap<(Target, ContentKind), (u64, Validity)>>,
    prepared: Mutex<Option<KeptPrepared>>,
}

impl FakeRenderedItems {
    /// Keeps at most `limit` bytes.
    #[must_use]
    pub const fn new(limit: usize) -> Self {
        Self {
            limit,
            kept: Mutex::new(BTreeMap::new()),
            counts: Mutex::new(BTreeMap::new()),
            prepared: Mutex::new(None),
        }
    }
}

impl RenderedItems for FakeRenderedItems {
    fn get_or_make<E>(
        &self,
        id: &ContentId,
        moment: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.get(id).filter(|kept| kept.validity.holds(moment)) {
            return Ok((Arc::clone(&found.content), false));
        }
        make().map(|fresh| {
            let content = Arc::clone(&fresh.content);
            kept.remove(id);
            if kept.values().map(Kept::size).sum::<usize>() + fresh.size() > self.limit {
                kept.clear();
            }
            if fresh.size() <= self.limit {
                kept.insert(id.clone(), fresh);
            }
            (content, true)
        })
    }

    fn get_or_count<E>(
        &self,
        target: &Target,
        kind: ContentKind,
        moment: Timestamp,
        count: impl FnOnce() -> Result<(u64, Validity), E>,
    ) -> Result<u64, E> {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (target.clone(), kind);
        if let Some((number, validity)) = counts.get(&key)
            && validity.holds(moment)
        {
            return Ok(*number);
        }
        count().map(|counted| {
            counts.insert(key, counted);
            counted.0
        })
    }
    fn get_or_prepare<E>(
        &self,
        moment: Timestamp,
        make: impl FnOnce() -> Result<KeptPrepared, E>,
    ) -> Result<Arc<Prepared>, E> {
        let mut kept = self.prepared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.as_ref().filter(|kept| kept.validity.holds(moment)) {
            return Ok(Arc::clone(&found.prepared));
        }
        make().map(|fresh| Arc::clone(&kept.insert(fresh).prepared))
    }

    fn without(&self, changed: &BTreeSet<ContentId>) -> Self {
        let mut stays = { self.kept.lock() }
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        stays.retain(|id, _| !changed.contains(id));
        Self {
            kept: Mutex::new(stays),
            ..Self::new(self.limit)
        }
    }
}
