//! Searching: what a word is, which forms it has, how a search is read, and how well an item matches
//! (specs/030-site-search data-model.md).
//!
//! The index and a search read words with the same rules, which are only here. Everything is whole
//! numbers and fixed tables, so that a search has the same results on every platform.

mod items;
mod language;
mod rank;
mod rules;
mod terms;
mod word;

pub use items::{ItemWords, Place, Spot};
pub use language::Language;
pub use rank::{Scale, Score, Standing, Times};
pub use terms::{Part, SearchTerms, Sought, Typed};
pub use word::{Form, Stem, Vocabulary, Word};
