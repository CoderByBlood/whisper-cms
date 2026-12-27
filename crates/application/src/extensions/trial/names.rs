//! Which templates an address of a site could be shown with, for the author of its theme
//! (specs/032-default-theme FR-020, contracts/whisper-cli.md).

use std::time::Duration;

use domain::address::{RequestPath, Resolution};
use domain::extension::Manifest;
use domain::template::TemplateName;
use domain::theme::RouteTarget;
use domain::theme::hierarchy::names;
use jiff::Timestamp;

use super::{TrialSite, searched};
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::places::CostlyPlaces;
use crate::proposals::InsertionMarkup;
use crate::serving::{AboutSite, AnswerError, RenderedItems, Searching, without_content};
use crate::telemetry::Metrics;
use crate::themes::{Wanted, step_of};
use crate::visibility::Visitors;

/// What is at an address of a site, for the choice of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Addressed {
    /// A page of the site, or the one that says that there is nothing.
    Page {
        /// The names of its templates, the most specific one first.
        names: Vec<TemplateName>,
        /// Whether there is something at the address.
        found: bool,
    },
    /// An address of the theme's own, or a feed: the theme names the template.
    Named(Option<RouteTarget>),
    /// Another address, to which visitors are sent.
    Elsewhere(String),
    /// A file of the site.
    File,
}

/// What visitors find at `address`, a path that may have a query, of `site` at `moment`, when its theme is that of the
/// manifest `theme`.
///
/// # Errors
///
/// [`AnswerError`]: the index cannot be read.
pub fn page_names<E, I, K, P, M>(
    site: &TrialSite<'_, E, I, K, P>,
    theme: Option<&Manifest>,
    metrics: &M,
    (address, moment): (&str, Timestamp),
) -> Result<Addressed, AnswerError>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let (path, query) = address
        .split_once('?')
        .map_or((address, None), |(path, query)| (path, Some(query)));
    let base = site.site.base_address();
    let places = CostlyPlaces::with(1, 0, Duration::ZERO);
    let about = AboutSite::default();
    let view = site.view(&about, (metrics, places.turn(), moment));
    let shown = |wanted: &Wanted<'_>| {
        step_of(&view, wanted).map(|step| match (step, wanted) {
            (Some(step), wanted) => Addressed::Page {
                names: names(
                    &theme.map_or(step.clone(), |theme| step.within(&theme.templates.offers)),
                ),
                found: !matches!(wanted, Wanted::Page(None)),
            },
            (None, Wanted::Own { target, .. }) => Addressed::Named(Some((*target).clone())),
            (None, _) => Addressed::Named(None),
        })
    };
    let Ok(request) = RequestPath::parse(path, base) else {
        return shown(&Wanted::Page(None));
    };
    if site.has_media(&request) {
        return Ok(Addressed::File);
    }
    let resolution = Visitors::new(site.index, moment)
        .with_files(site.site.discovery_files())
        .resolve(&request)?;
    let page = searched(&view, &resolution, query)?;
    match (&resolution, &page) {
        (Resolution::Redirect { to, .. }, _) => Ok(Addressed::Elsewhere(to.written(base))),
        (Resolution::File(_), _) => Ok(Addressed::File),
        (_, Some(Searching::Page(page))) => shown(&Wanted::Search(page)),
        (_, Some(_)) => shown(&Wanted::Page(None)),
        (Resolution::Found { target, .. }, None) => shown(&Wanted::Page(Some(target))),
        (Resolution::NotFound, None) => {
            let routes = theme.and_then(|theme| theme.routes.as_ref());
            without_content(routes, &request).map_or_else(
                |to| Ok(Addressed::Elsewhere(to.written(base))),
                |wanted| shown(&wanted),
            )
        }
    }
}
