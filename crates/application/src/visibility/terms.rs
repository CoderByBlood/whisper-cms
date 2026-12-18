//! `list_terms`: every taxonomy of the index and its terms, with how many items hold each and how
//! many of those visitors see at a moment, for administration (specs/012-taxonomies US5).

use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, Taxonomies, Taxonomy, Term};
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use super::list::{ListError, same_build};
use crate::index::{ContentIndex, IndexError, IndexStore, IndexedTerm};

/// One term as `list_terms` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedTerm {
    /// The term.
    pub term: Term,
    /// The posts holding it or a term below it.
    pub posts: u64,
    /// The pages holding it or a term below it.
    pub pages: u64,
    /// Those of the posts visitors see at the moment.
    pub visible_posts: u64,
    /// Those of the pages visitors see at the moment.
    pub visible_pages: u64,
}

/// One taxonomy as `list_terms` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedTaxonomy {
    /// The taxonomy.
    pub taxonomy: Taxonomy,
    /// Its terms, in path order.
    pub terms: Vec<ListedTerm>,
}

/// Every taxonomy of an index and its terms at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermListing {
    /// The commit the index was built from.
    pub commit: CommitId,
    /// The moment.
    pub moment: Timestamp,
    /// `categories`, `tags`, then the declared taxonomies by slug.
    pub taxonomies: Vec<ListedTaxonomy>,
}

/// Every taxonomy of the index of `store` and its terms, with their counts at `moment`, after
/// checking that the index was built from `checked_out` with the time zone `zone` and the
/// taxonomies `taxonomies`. Runs in the span `whisper.taxonomy.list`, with the commit, the
/// moment, and the numbers of taxonomies and terms listed; never a path or a name.
///
/// # Errors
///
/// [`ListError::OtherCommit`], [`ListError::OtherTimeZone`], [`ListError::OtherTaxonomies`],
/// and [`ListError::Index`].
pub fn list_terms<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    zone: &TimeZoneName,
    taxonomies: &Taxonomies,
    moment: Timestamp,
) -> Result<TermListing, ListError> {
    let span = list_span(checked_out, moment);
    let listed = span.in_scope(|| {
        let index = store.open()?;
        same_build(index.build(), checked_out, zone)?;
        if &index.build().taxonomies != taxonomies {
            return Err(ListError::OtherTaxonomies);
        }
        listing(&index, moment).map_err(ListError::from)
    });
    record(&span, listed.as_ref().ok());
    listed
}

/// The span of a listing; not generic, so it is made once whatever the store.
fn list_span(commit: &CommitId, moment: Timestamp) -> Span {
    tracing::info_span!(
        "whisper.taxonomy.list",
        commit = commit.as_str(),
        moment = %moment,
        taxonomies = tracing::field::Empty,
        terms = tracing::field::Empty,
    )
}

/// Records how many taxonomies and terms `listing` holds in `span`.
fn record(span: &Span, listing: Option<&TermListing>) {
    if let Some(listing) = listing {
        span.record("taxonomies", listing.taxonomies.len());
        let terms: usize = listing.taxonomies.iter().map(|t| t.terms.len()).sum();
        span.record("terms", terms);
    }
}

/// The listing of `index` at `moment`. A failing query can only come from a damaged index, so
/// the steps are chained rather than returned early.
fn listing(index: &impl ContentIndex, moment: Timestamp) -> Result<TermListing, IndexError> {
    index
        .build()
        .taxonomies
        .iter()
        .map(|taxonomy| {
            index
                .terms(taxonomy.slug())
                .and_then(|terms| {
                    terms
                        .into_iter()
                        .map(|term| listed(index, moment, term))
                        .collect::<Result<Vec<_>, _>>()
                })
                .map(|terms| ListedTaxonomy {
                    taxonomy: taxonomy.clone(),
                    terms,
                })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|taxonomies| TermListing {
            commit: index.build().commit.clone(),
            moment,
            taxonomies,
        })
}

/// `indexed` with the numbers of its items visitors see at `moment`.
fn listed(
    index: &impl ContentIndex,
    moment: Timestamp,
    indexed: IndexedTerm,
) -> Result<ListedTerm, IndexError> {
    let id = indexed.term.id().clone();
    let visible = |kind| {
        index
            .term_items(moment, &id, kind, 0, u64::MAX)
            .map(|items| u64::try_from(items.len()).unwrap_or(u64::MAX))
    };
    visible(ContentKind::Post).and_then(|visible_posts| {
        visible(ContentKind::Page).map(|visible_pages| ListedTerm {
            term: indexed.term,
            posts: indexed.posts,
            pages: indexed.pages,
            visible_posts,
            visible_pages,
        })
    })
}
