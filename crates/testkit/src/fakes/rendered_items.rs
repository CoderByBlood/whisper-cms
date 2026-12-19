//! The fake of the `RenderedItems` port.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use application::serving::{Kept, RenderedItems};
use domain::content::ContentId;
use domain::html::RenderedContent;
use jiff::Timestamp;

/// Rendered content in a map, emptied when it would pass its limit. A call waits for every other
/// one, so nothing is fresh twice.
#[derive(Debug)]
pub struct FakeRenderedItems {
    limit: usize,
    kept: Mutex<BTreeMap<ContentId, Kept>>,
}

impl FakeRenderedItems {
    /// Keeps at most `limit` bytes.
    #[must_use]
    pub const fn new(limit: usize) -> Self {
        Self {
            limit,
            kept: Mutex::new(BTreeMap::new()),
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
}
