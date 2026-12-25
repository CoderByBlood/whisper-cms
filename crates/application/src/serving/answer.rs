//! The site as a server answers from it (specs/018-server-runtime research R2 and R3): one commit's
//! index, files, and settings, which do not change while the server runs.

use std::time::Duration;

use domain::address::{Malformed, RequestPath, Resolution, Target};
use domain::configuration::{BaseAddress, SiteConfiguration};
use domain::media::MediaPath;
use domain::proposal::Detour;
use domain::redirect::Destination;
use domain::search::Typed;
use domain::theme::Routes;
use jiff::Timestamp;

use super::ports::{
    Answer, AnswerError, Answers, Finding, FoundItem, MediaFile, Place, RenderedItems, SiteFiles,
};
use super::view::{SEARCH_FIELD, Searching, SiteView};
use crate::configuration::redirects::site_path;
use crate::extensions::{ExtensionStates, RequestFacts, Sandbox};
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::search::SearchPlaces;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{self, ActiveTheme, Shown, Themes, Wanted};
use crate::visibility::Visitors;

/// The site a server answers from: all of one commit, so that each answer agrees with every other.
/// `F` gives its files, `K` keeps rendered content, `P` reads the bodies of its items, and
/// `S`, `T`, and `E` are what [`Themes`] needs.
pub struct ServedSite<I, F, K, P, M, S: Sandbox, T, E: TemplateEngine> {
    /// The index of the commit.
    pub index: I,
    /// The configuration of the commit.
    pub site: SiteConfiguration,
    /// The media files and assets of the commit.
    pub files: F,
    /// What was rendered before.
    pub rendered: K,
    /// Reads the bodies of items.
    pub markup: P,
    /// Where renderings are counted.
    pub metrics: M,
    /// The places for searches.
    pub searches: SearchPlaces,
    /// What shows it.
    pub themes: Themes<S, T, E>,
}

impl<I, F, K, P, M, S: Sandbox, T, E: TemplateEngine> ServedSite<I, F, K, P, M, S, T, E> {
    /// What visitors see at `moment`.
    #[must_use]
    pub const fn view(&self, moment: Timestamp) -> SiteView<'_, I, K, P, M> {
        SiteView {
            index: &self.index,
            site: &self.site,
            rendered: &self.rendered,
            markup: &self.markup,
            metrics: &self.metrics,
            searches: &self.searches,
            moment,
        }
    }
}

impl<I, F, K, P, M, S, T, E> Answers for ServedSite<I, F, K, P, M, S, T, E>
where
    I: ContentIndex + Send + Sync + 'static,
    F: SiteFiles + 'static,
    K: RenderedItems + 'static,
    P: ContentMarkup + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
    S: Sandbox + 'static,
    T: ExtensionStates + 'static,
    E: TemplateEngine + Send + Sync + 'static,
    E::Templates: Send + Sync,
{
    type File = F::File;

    /// A file of `media/` or an asset of the theme when there is one, and otherwise what [`Visitors::resolve`] says, as
    /// `whisper address resolve` does. An address outside the site's base address has nothing. A search
    /// that `query` has as WordPress writes it, `s` at the home address, leads to the search page.
    fn find(
        &self,
        path: &str,
        query: Option<&str>,
        moment: Timestamp,
    ) -> Result<Finding, AnswerError> {
        let place = |place| Finding { item: None, place };
        let request = match RequestPath::parse(path, self.site.base_address()) {
            Ok(request) => request,
            Err(Malformed::OutsideBase) => return Ok(place(Place::Outside)),
            Err(_) => return Ok(place(Place::Malformed)),
        };
        if request.segments().is_empty()
            && let Some(to) = query.and_then(|query| self.search_page(query))
        {
            return Ok(place(Place::Redirect {
                to,
                permanent: false,
            }));
        }
        if let Some(wanted) = MediaPath::of(&request)
            && let media_type = wanted.media_type()
            && let Some(file) = self.files.find(&wanted.into())?
        {
            return Ok(place(Place::Media {
                file,
                media_type,
                version: None,
            }));
        }
        let theme = self.themes.active.as_ref();
        if let Some((wanted, media_type, version)) = theme.and_then(|theme| theme.asset(&request))
            && let Some(file) = self.files.find(&wanted)?
        {
            return Ok(place(Place::Media {
                file,
                media_type,
                version: Some(version.to_owned()),
            }));
        }
        let resolution = Visitors::new(&self.index, moment).resolve(&request)?;
        Ok(found(resolution, request))
    }

    fn answer(
        &self,
        finding: Finding,
        detour: Option<&Detour>,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        let base = self.site.base_address();
        let page = |wanted: &Wanted<'_>, asked: &RequestFacts| {
            let instead = match detour {
                Some(Detour::Redirect { to, permanent }) => {
                    return Ok(Answer::Detour {
                        location: to.as_str().to_owned(),
                        permanent: *permanent,
                        route: None,
                    });
                }
                Some(Detour::Status(status)) => Some(*status),
                None => None,
            };
            let view = self.view(moment);
            themes::answer(&self.themes, &view, wanted, asked, instead).map(Answer::from)
        };
        let redirect = |to: &Destination, permanent, asked: &RequestFacts| Answer::Redirect {
            location: location(to, asked.query.as_deref(), base),
            permanent,
        };
        Ok(match finding.place {
            Place::Shown { target, .. } if target.target == Target::Search => {
                let asked = asked();
                let view = self.view(moment);
                return match view.searched(asked.query.as_deref(), target.page)? {
                    Searching::Page(searched) => page(&Wanted::Search(&searched), &asked),
                    Searching::NoPage => page(&Wanted::Page(None), &asked),
                    Searching::Busy => Ok(Answer::SearchBusy {
                        retry: SEARCH_AGAIN,
                    }),
                };
            }
            Place::Shown { target, .. } => page(&Wanted::Page(Some(&target)), &asked())?,
            Place::Nothing { path } => {
                let routes = self.themes.active.as_ref().map(ActiveTheme::routes);
                match without_content(routes, &path) {
                    Ok(wanted) => page(&wanted, &asked())?,
                    Err(to) => redirect(&to, true, &asked()),
                }
            }
            Place::Outside => Answer::NotFound,
            Place::Malformed => Answer::Malformed,
            Place::Media {
                file,
                media_type,
                version,
            } => Answer::Media {
                file,
                media_type,
                lasting: version.is_some_and(|version| {
                    asked().query.as_deref() == Some(format!("v={version}").as_str())
                }),
            },
            Place::Redirect { to, permanent } => redirect(&to, permanent, &asked()),
        })
    }

    fn open(&self, file: &MediaFile) -> Result<Self::File, AnswerError> {
        self.files.open(file).map_err(AnswerError::from)
    }
}

/// How long a visitor is asked to wait when too many others are searching.
const SEARCH_AGAIN: Duration = Duration::from_secs(1);

/// The field of the form of a WordPress theme that holds what is searched for, at the home address.
const WORDPRESS_FIELD: &str = "s";

impl<I: ContentIndex, F, K, P, M, S: Sandbox, T, E: TemplateEngine>
    ServedSite<I, F, K, P, M, S, T, E>
{
    /// The search page with what `query` searches for as a WordPress theme writes it, if it does and the
    /// site has such a page.
    fn search_page(&self, query: &str) -> Option<Destination> {
        let typed = Typed::of_form(query, WORDPRESS_FIELD)?;
        let address = self.index.build().addresses().search()?;
        let path = site_path(&address, self.site.base_address());
        let searched = typed.as_form(SEARCH_FIELD);
        (!typed.text().is_empty()).then(|| Destination::Elsewhere(format!("{path}?{searched}")))
    }
}

/// What is wanted at `path`, where visitors see nothing of the content: the page of a route of the
/// theme's own among `routes`, or that nothing is there.
///
/// # Errors
///
/// Where the page of such a route is, when `path` is written in another way.
pub(crate) fn without_content<'a>(
    routes: Option<&'a Routes>,
    path: &RequestPath,
) -> Result<Wanted<'a>, Destination> {
    match routes.and_then(|routes| routes.address(path)) {
        None => Ok(Wanted::Page(None)),
        Some((number, target, matched)) if path.is_written_as(&matched.address) => {
            Ok(Wanted::Own {
                number,
                target,
                segments: matched.segments,
            })
        }
        Some((_, _, matched)) => Err(Destination::Site {
            address: matched.address,
            slash: true,
        }),
    }
}

impl From<Shown> for Answer {
    fn from(shown: Shown) -> Self {
        match shown {
            Shown::Page(page) => Self::Page(page),
            Shown::BuiltIn { page, .. } => Self::BuiltIn(page),
            Shown::Redirect {
                to,
                permanent,
                route,
            } => Self::Detour {
                location: to,
                permanent,
                route: Some(route),
            },
            Shown::Failed { reason } => Self::ThemeFailed { reason },
            Shown::Unavailable { retry } => Self::ThemeUnavailable { retry },
        }
    }
}

/// What `resolution` of `path` says is there.
fn found(resolution: Resolution, path: RequestPath) -> Finding {
    let place = |place| Finding { item: None, place };
    match resolution {
        Resolution::Found { target, address } => {
            let item = match &target.target {
                Target::Item(id) => Some(FoundItem {
                    kind: id.kind(),
                    address: address.to_string(),
                }),
                _ => None,
            };
            let place = Place::Shown { target, address };
            Finding { item, place }
        }
        Resolution::NotFound => place(Place::Nothing { path }),
        Resolution::Redirect { to, permanent, .. } => place(Place::Redirect { to, permanent }),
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
