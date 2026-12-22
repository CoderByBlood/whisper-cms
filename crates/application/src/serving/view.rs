//! One commit's site at one moment: what a whole answer is made from (specs/025-theme-runtime
//! FR-013).

use std::sync::Arc;

use domain::address::Target;
use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentKind};
use domain::html::RenderedContent;
use jiff::Timestamp;

use super::ports::{AnswerError, Kept, RenderedItems, Validity};
use crate::content::SiteRules;
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::telemetry::catalogue::CONTENT_RENDERS;
use crate::telemetry::{Label, Metrics};
use crate::visibility::Visitors;

/// What visitors see of a site at one moment, with what helps to show it.
#[derive(Debug)]
pub struct SiteView<'a, I, K, P, M> {
    /// The index of the commit.
    pub index: &'a I,
    /// The configuration of the commit.
    pub site: &'a SiteConfiguration,
    /// What was rendered and counted before.
    pub rendered: &'a K,
    /// Reads the bodies of items.
    pub markup: &'a P,
    /// Where everything is counted.
    pub metrics: &'a M,
    /// The moment.
    pub moment: Timestamp,
}

impl<I, K, P, M> SiteView<'_, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// What visitors see.
    #[must_use]
    pub const fn visitors(&self) -> Visitors<'_, I> {
        Visitors::new(self.index, self.moment)
    }

    /// The content of the item `id` as [`Visitors::render`] gives it: made once, and then reused for as
    /// long as it is the same. `None` for an item that visitors do not see, as for one that does not
    /// exist.
    ///
    /// # Errors
    ///
    /// [`AnswerError::Index`], and [`AnswerError::Excess`].
    pub fn rendered(&self, id: &ContentId) -> Result<Option<Arc<RenderedContent>>, AnswerError> {
        // `None` is an item that visitors do not see, which is not kept.
        let fresh = || {
            self.visitors()
                .item(id)
                .map_err(|error| Some(error.into()))
                .and_then(|item| item.ok_or(None))
                .and_then(|item| {
                    self.visitors()
                        .render_noting(self.markup, SiteRules::of(self.site), &item)
                        .map_err(|error| Some(error.into()))
                })
                .and_then(|rendering| {
                    let validity = rendering.validity;
                    rendering
                        .content
                        .map(|content| Kept {
                            content: Arc::new(content),
                            validity,
                        })
                        .map_err(|excess| Some(AnswerError::Excess(excess)))
                })
        };
        match self.rendered.get_or_make(id, self.moment, fresh) {
            Ok((content, made)) => {
                let outcome = if made { "made" } else { "reused" };
                let labels = [Label::new("outcome", outcome)];
                self.metrics.add(&CONTENT_RENDERS, 1, &labels);
                Ok(Some(content))
            }
            Err(None) => Ok(None),
            Err(Some(error)) => Err(error),
        }
    }

    /// How many items of `kind` visitors see in the listing or archive `target`, as
    /// [`Visitors::count`] says: counted once, and then reused until an item becomes visible.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn count(&self, target: &Target, kind: ContentKind) -> Result<u64, IndexError> {
        let visitors = self.visitors();
        self.rendered.get_or_count(target, kind, self.moment, || {
            visitors.count(target, kind).and_then(|number| {
                visitors.next_change().map(|until| {
                    let from = Some(self.moment);
                    (number, Validity { from, until })
                })
            })
        })
    }
}
