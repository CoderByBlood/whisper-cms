//! The site as a server answers from it (specs/018-server-runtime research R2 and R3): one commit's
//! index, media files, and settings, which do not change while the server runs.

use std::sync::Arc;

use domain::address::{Malformed, Paged, RequestPath, Resolution, Target};
use domain::configuration::{BaseAddress, SiteConfiguration};
use domain::content::ContentId;
use domain::html::RenderedContent;
use domain::media::MediaPath;
use domain::redirect::Destination;
use jiff::Timestamp;

use super::ports::{
    Answer, AnswerError, Answers, FoundItem, Kept, MediaFile, MediaFiles, RenderedItems,
};
use crate::configuration::redirects::site_path;
use crate::content::SiteRules;
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::telemetry::catalogue::CONTENT_RENDERS;
use crate::telemetry::{Label, Metrics};
use crate::visibility::Visitors;

/// The site a server answers from: all of one commit, so that each answer agrees with every other.
/// `F` gives its media files, `K` keeps rendered content, and `P` reads the bodies of its items.
#[derive(Debug)]
pub struct ServedSite<I, F, K, P, M> {
    /// The index of the commit.
    pub index: I,
    /// The configuration of the commit.
    pub site: SiteConfiguration,
    /// The media files of the commit.
    pub media: F,
    /// What was rendered before.
    pub rendered: K,
    /// Reads the bodies of items.
    pub markup: P,
    /// Where renderings are counted.
    pub metrics: M,
}

impl<I, F, K, P, M> ServedSite<I, F, K, P, M>
where
    I: ContentIndex,
    F: MediaFiles,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// The content of the item `id` as [`Visitors::render`] gives it at `moment`: made once, and then
    /// reused for as long as it is the same. `None` for an item that visitors do not see, as for one
    /// that does not exist.
    ///
    /// # Errors
    ///
    /// [`AnswerError::Index`], and [`AnswerError::Excess`].
    pub fn rendered(
        &self,
        id: &ContentId,
        moment: Timestamp,
    ) -> Result<Option<Arc<RenderedContent>>, AnswerError> {
        // `None` is an item that visitors do not see, which is not kept.
        let fresh = || {
            self.index
                .get(id)
                .map_err(|error| Some(error.into()))
                .and_then(|item| item.filter(|item| item.visible_from.at(moment)).ok_or(None))
                .and_then(|item| {
                    Visitors::new(&self.index, moment)
                        .render_noting(&self.markup, SiteRules::of(&self.site), &item)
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
        match self.rendered.get_or_make(id, moment, fresh) {
            Ok((content, made)) => {
                count(&self.metrics, made);
                Ok(Some(content))
            }
            Err(None) => Ok(None),
            Err(Some(error)) => Err(error),
        }
    }
}

/// Counts an ask for rendered content, which was `made` or reused.
fn count(metrics: &impl Metrics, made: bool) {
    let outcome = if made { "made" } else { "reused" };
    metrics.add(&CONTENT_RENDERS, 1, &[Label::new("outcome", outcome)]);
}

impl<I, F, K, P, M> Answers for ServedSite<I, F, K, P, M>
where
    I: ContentIndex + Send + Sync + 'static,
    F: MediaFiles + 'static,
    K: RenderedItems + 'static,
    P: ContentMarkup + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    type File = F::File;

    /// A file of `media/` when there is one, and otherwise what [`Visitors::resolve`] says, as
    /// `whisper address resolve` does. An address outside the site's base address has nothing.
    fn answer(
        &self,
        path: &str,
        query: Option<&str>,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        let base = self.site.base_address();
        let request = match RequestPath::parse(path, base) {
            Ok(request) => request,
            Err(Malformed::OutsideBase) => return Ok(Answer::NotFound),
            Err(_) => return Ok(Answer::Malformed),
        };
        if let Some(wanted) = MediaPath::of(&request)
            && let Some(file) = self.media.find(&wanted)?
        {
            let media_type = wanted.media_type();
            return Ok(Answer::Media { file, media_type });
        }
        Visitors::new(&self.index, moment)
            .resolve(&request)
            .map(|resolution| said(resolution, query, base))
            .map_err(AnswerError::from)
    }

    fn open(&self, file: &MediaFile) -> Result<Self::File, AnswerError> {
        self.media.open(file).map_err(AnswerError::from)
    }
}

/// What visitors get for `resolution`, when they asked with `query` on a site at `base`.
fn said(resolution: Resolution, query: Option<&str>, base: &BaseAddress) -> Answer {
    match resolution {
        Resolution::Found {
            target:
                Paged {
                    target: Target::Item(id),
                    ..
                },
            address,
        } => Answer::NoTheme {
            item: Some(FoundItem {
                kind: id.kind(),
                address: address.to_string(),
            }),
        },
        Resolution::Found { .. } => Answer::NoTheme { item: None },
        Resolution::NotFound => Answer::NotFound,
        Resolution::Redirect { to, permanent, .. } => Answer::Redirect {
            location: location(&to, query, base),
            permanent,
        },
    }
}

/// Where a redirect to `to` leads a visitor who asked with `query`: the path on this site, so that
/// the site also works under another name, or the whole address of another. The query goes with them
/// unless the redirect has its own.
fn location(to: &Destination, query: Option<&str>, base: &BaseAddress) -> String {
    let address = match to {
        Destination::Site { address, slash } => {
            let path = site_path(address, base);
            if *slash || address.segments().is_empty() {
                path
            } else {
                path.trim_end_matches('/').to_owned()
            }
        }
        Destination::Elsewhere(address) => address.clone(),
    };
    match query {
        Some(query) if !query.is_empty() && !address.contains('?') => {
            let (before, fragment) = address
                .split_once('#')
                .map_or((address.as_str(), None), |(before, after)| {
                    (before, Some(after))
                });
            let fragment = fragment.map_or_default(|fragment| format!("#{fragment}"));
            format!("{before}?{query}{fragment}")
        }
        _ => address,
    }
}
