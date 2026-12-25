//! An item's safe HTML as visitors see it at a moment, with every link leading to the present
//! address of what it names (specs/016-content-rendering research R6, R9, R12).

use domain::content::ContentId;
use domain::html::RenderedContent;
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use super::Visitors;
use super::list::{ListError, same_site};
use crate::content::{SiteRules, kind_label};
use crate::index::rendered::lead;
use crate::index::{ContentIndex, IndexError, IndexStore, IndexedItem};
use crate::markup::{ContentMarkup, Excess};
use crate::serving::Validity;

/// What `render_content` gives for one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentReport {
    /// The commit the item is of: the index's, which is the one checked out.
    pub commit: CommitId,
    /// The moment its links are for.
    pub moment: Timestamp,
    /// The item.
    pub id: ContentId,
    /// Its HTML and outline.
    pub rendered: RenderedContent,
}

/// Why `render_content` gives no HTML.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    /// The index cannot answer, or is not of the site as it is.
    #[error(transparent)]
    List(#[from] ListError),
    /// The site has no such item.
    #[error("the site has no such item; `whisper content list` shows those it has")]
    NotFound,
    /// The item's body is over a limit.
    #[error("the item's body {0}")]
    TooComplex(Excess),
}

impl RenderError {
    /// A short, stable name for the error: the JSON `reason` of `whisper content render`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::List(error) => error.kind(),
            Self::NotFound => "not_found",
            Self::TooComplex(_) => "too_complex",
        }
    }
}

/// What rendering an item gives.
pub(crate) struct Rendering {
    /// Its HTML and outline, or the limit its body is over.
    pub(crate) content: Result<RenderedContent, Excess>,
    /// How many links and other addresses its body holds.
    links: u64,
    /// When the content is the same, and visitors see the item or not as now.
    pub(crate) validity: Validity,
}

impl<I: ContentIndex> Visitors<'_, I> {
    /// The safe HTML of `item` and its outline, as `markup` reads its body, on a site with
    /// `rules`. A link to a content file leads to the present address of its item, below the base
    /// address; one to an item visitors do not see at the moment is shown without a link, exactly
    /// as one to an item that does not exist or has no address. Whether `item` itself is visible
    /// is not checked, so that it can be shown before it is published.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`]; and inside, the limit the body is over. A site whose content has
    /// been checked has no body over one.
    pub fn render(
        &self,
        markup: &impl ContentMarkup,
        rules: SiteRules<'_>,
        item: &IndexedItem,
    ) -> Result<Result<RenderedContent, Excess>, IndexError> {
        self.render_noting(markup, rules, item)
            .map(|rendering| rendering.content)
    }

    /// [`Self::render`], with how many links and other addresses the body holds, and the moments
    /// at which the result, and whether visitors see `item`, are the same.
    pub(crate) fn render_noting(
        &self,
        markup: &impl ContentMarkup,
        rules: SiteRules<'_>,
        item: &IndexedItem,
    ) -> Result<Rendering, IndexError> {
        let id = item.item.id();
        let mut links = 0;
        let mut validity = Validity::of(item.visible_from, self.moment());
        let mut failed = None;
        let content = markup.render(&item.body, rules.html, |written, used| {
            links += 1;
            lead(&id, written, used, rules, |linked| {
                let linked = self.index.get(linked).unwrap_or_else(|error| {
                    failed = Some(error);
                    None
                });
                if let Some(linked) = &linked {
                    validity = validity.and(Validity::of(linked.visible_from, self.moment()));
                }
                self.visible(linked).and_then(|linked| linked.address)
            })
        });
        failed.map_or(
            Ok(Rendering {
                content,
                links,
                validity,
            }),
            Err,
        )
    }
}

/// The item `id` of the index of `store` as safe HTML, its links as visitors see them at `moment`,
/// after checking that the index was built from `checked_out` with the settings of `rules`, as
/// [`super::list_content`] does. An item that visitors do not see is rendered too. Only the index
/// is read. Runs in the span `whisper.content.render`, with the outcome, the item's kind, and the
/// number of links, never a path, an address, or text.
///
/// # Errors
///
/// [`RenderError`].
pub fn render_content<S: IndexStore>(
    store: &S,
    markup: &impl ContentMarkup,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
    id: &ContentId,
    moment: Timestamp,
) -> Result<ContentReport, RenderError> {
    let span = render_span(id);
    let result = span.in_scope(|| {
        let index = store.open().map_err(ListError::from)?;
        same_site(index.build(), checked_out, rules)?;
        // A failing read comes only from a damaged index.
        let rendering = index
            .get(id)
            .and_then(|item| {
                item.map(|item| Visitors::new(&index, moment).render_noting(markup, rules, &item))
                    .transpose()
            })
            .map_err(ListError::from)?
            .ok_or(RenderError::NotFound)?;
        span.record("links", rendering.links);
        rendering.content.map_err(RenderError::TooComplex)
    });
    record(&span, result.as_ref().err());
    result.map(|rendered| ContentReport {
        commit: checked_out.clone(),
        moment,
        id: id.clone(),
        rendered,
    })
}

/// The span of rendering the item `id`; not generic, so it is made once whatever the store.
fn render_span(id: &ContentId) -> Span {
    tracing::info_span!(
        "whisper.content.render",
        outcome = tracing::field::Empty,
        kind = kind_label(id.kind()),
        links = tracing::field::Empty,
    )
}

/// Records in `span` that the item was rendered, or the kind of `error`.
fn record(span: &Span, error: Option<&RenderError>) {
    span.record("outcome", error.map_or("rendered", RenderError::kind));
}
