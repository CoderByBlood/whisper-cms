//! Keeping cleaned snippets in memory (specs/026-plugin-response-proposals research R6).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use application::proposals::KeptSnippets;

/// Keeps cleaned snippets in memory, at most a fixed number of bytes of them. They are in two
/// halves: when the newer one is full, it becomes the older one, whose snippets are forgotten but for
/// those that were used since.
#[derive(Debug)]
pub struct MemorySnippets {
    limit: usize,
    /// Interior mutability: requests on every thread share what is kept. Held only to look up and to
    /// put in, never while a snippet is made.
    halves: Mutex<Halves>,
}

#[derive(Debug, Default)]
struct Halves {
    newer: HashMap<String, String>,
    older: HashMap<String, String>,
    /// The bytes of the newer ones.
    size: usize,
}

/// The bytes that a snippet takes beside its text, about.
const BESIDE: usize = 64;

impl Halves {
    /// What was made for `html`, which is among the newer ones after that.
    fn find(&mut self, html: &str, limit: usize) -> Option<String> {
        if let Some(found) = self.newer.get(html) {
            return Some(found.clone());
        }
        let (html, found) = self.older.remove_entry(html)?;
        self.put(html, found.clone(), limit);
        Some(found)
    }

    fn put(&mut self, html: String, made: String, limit: usize) {
        let size = html.len() + made.len() + BESIDE;
        if size > limit / 2 {
            return;
        }
        if self.size + size > limit / 2 {
            self.older = std::mem::take(&mut self.newer);
            self.size = 0;
        }
        self.size += size;
        self.newer.insert(html, made);
    }
}

impl MemorySnippets {
    /// Keeps nothing yet, and then never more than about `limit` bytes.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            halves: Mutex::default(),
        }
    }
}

impl KeptSnippets for MemorySnippets {
    fn get_or_make(&self, html: &str, make: impl FnOnce() -> Option<String>) -> Option<String> {
        let halves = || self.halves.lock().unwrap_or_else(PoisonError::into_inner);
        let found = halves().find(html, self.limit);
        // Two requests may make the same at the same time, which is short, and gives the same.
        found.or_else(|| {
            make().inspect(|made| halves().put(html.to_owned(), made.clone(), self.limit))
        })
    }
}
