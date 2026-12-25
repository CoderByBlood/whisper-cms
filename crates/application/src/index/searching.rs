//! What the index is asked for by words (specs/030-site-search contracts/library-api.md).

use domain::content::{ContentId, ContentKind, TermId};
use domain::policy::IdentityName;
use domain::search::{Score, SearchTerms};
use jiff::Timestamp;

use super::Condition;

/// Which items a search is among, besides their kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Among<'a> {
    /// All of them.
    #[default]
    All,
    /// Those that hold this term, or one below it.
    Term(&'a TermId),
    /// Those of this author. Only dated kinds have such a list.
    Author(&'a IdentityName),
    /// Those of dated kinds that visitors see from an instant in this period, without its end.
    Between(Timestamp, Timestamp),
    /// Those whose fields meet every condition, each checked first (`FieldQuery::check`).
    Fields(&'a [Condition]),
}

/// A search of the index.
#[derive(Clone, Copy, Debug)]
pub struct Search<'a> {
    /// The words.
    pub terms: &'a SearchTerms,
    /// The kinds of the results, each once.
    pub kinds: &'a [ContentKind],
    /// Which items of these kinds.
    pub among: Among<'a>,
    /// Whether the newest come first, and not the best matches.
    pub by_date: bool,
}

/// One page of what a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    /// The items of the page in order, each with how well it matches.
    pub items: Vec<(ContentId, Score)>,
    /// How many items match in all.
    pub total: u64,
}
