//! The fake of the `KeptSnippets` port.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::proposals::KeptSnippets;

/// Snippets in a map, emptied when it would pass its limit.
#[derive(Debug)]
pub struct FakeKeptSnippets {
    limit: usize,
    kept: Mutex<BTreeMap<String, String>>,
}

impl FakeKeptSnippets {
    /// Keeps at most `limit` bytes.
    #[must_use]
    pub const fn new(limit: usize) -> Self {
        Self {
            limit,
            kept: Mutex::new(BTreeMap::new()),
        }
    }
}

impl KeptSnippets for FakeKeptSnippets {
    fn get_or_make(&self, html: &str, make: impl FnOnce() -> Option<String>) -> Option<String> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.get(html) {
            return Some(found.clone());
        }
        make().inspect(|made| {
            let size = |(html, made): (&String, &String)| html.len() + made.len();
            let all = kept.iter().map(size).sum::<usize>() + html.len() + made.len();
            if all > self.limit {
                kept.clear();
            }
            kept.insert(html.to_owned(), made.clone());
        })
    }
}
