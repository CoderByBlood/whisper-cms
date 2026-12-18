//! `list_types`: every content type of the index, with its fields and how many items it has, for
//! administration and the editors of later features (specs/013-custom-content-types US5,
//! research R13).

use domain::content::{ContentKind, ContentType};
use domain::repository::CommitId;
use tracing::Span;

use super::list::{ListError, same_build};
use crate::content::SiteRules;
use crate::index::{ContentIndex, IndexBuild, IndexStore};

/// One content type as `list_types` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedType {
    /// The type, with its fields in declaration order.
    pub content_type: ContentType,
    /// Its items in the index, of any status.
    pub items: u64,
}

/// Every content type of an index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeListing {
    /// The commit the index was built from.
    pub commit: CommitId,
    /// Posts, pages, then the declared types by slug.
    pub types: Vec<ListedType>,
}

/// Every content type of the index of `store`, with its fields and its number of items, after
/// checking that the index was built from `checked_out` with the time zone and the content types
/// of `rules`. Runs in the span `whisper.type.list`, with the outcome and the number of types
/// listed; never a slug, a name, or a value (research R14).
///
/// # Errors
///
/// [`ListError::OtherCommit`], [`ListError::OtherTimeZone`], [`ListError::OtherConfiguration`],
/// and [`ListError::Index`].
pub fn list_types<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
) -> Result<TypeListing, ListError> {
    let span = list_span();
    let listed = span.in_scope(|| {
        let index = store.open()?;
        same_build(index.build(), checked_out, rules.zone)?;
        if &index.build().types != rules.types {
            return Err(ListError::OtherConfiguration);
        }
        Ok(listing(index.build()))
    });
    record(&span, listed.as_ref());
    listed
}

/// The span of a listing; not generic, so it is made once whatever the store.
fn list_span() -> Span {
    tracing::info_span!(
        "whisper.type.list",
        outcome = tracing::field::Empty,
        types = tracing::field::Empty,
    )
}

/// Records the outcome of `listed` in `span`, and how many types it lists.
fn record(span: &Span, listed: Result<&TypeListing, &ListError>) {
    span.record("outcome", listed.map_or_else(ListError::kind, |_| "listed"));
    if let Ok(listing) = listed {
        span.record("types", listing.types.len());
    }
}

/// The types of `build`, each with its number of items.
fn listing(build: &IndexBuild) -> TypeListing {
    let types = build
        .types
        .iter()
        .map(|declared| ListedType {
            content_type: declared.clone(),
            items: match declared.kind() {
                ContentKind::Post => build.posts,
                ContentKind::Page => build.pages,
                ContentKind::Custom(slug) => build.custom.get(&slug).copied().unwrap_or_default(),
            },
        })
        .collect();
    TypeListing {
        commit: build.commit.clone(),
        types,
    }
}
