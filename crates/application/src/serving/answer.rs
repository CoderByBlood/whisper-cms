//! The site as a server answers from it (specs/018-server-runtime research R2 and R3): one commit's
//! index, files, and settings. It never changes: a server goes over to another as a whole
//! (specs/039-live-content-updates research R7).

use std::collections::BTreeSet;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::time::Duration;

use domain::address::{Malformed, RequestPath, Resolution, Target};
use domain::component::Components;
use domain::configuration::{BaseAddress, SiteConfiguration};
use domain::content::ContentId;
use domain::discovery::{DiscoveryFile, SiteIcon, SitemapFile};
use domain::feed::{Feed, FeedFormat, FeedOf};
use domain::media::{Library, MediaPath};
use domain::proposal::Detour;
use domain::redirect::Destination;
use domain::repository::CommitId;
use domain::search::Typed;
use domain::theme::{PageKind, Routes, SitePath};
use jiff::Timestamp;

use super::ports::{
    Answer, AnswerError, Answers, Finding, FoundItem, MediaFile, Place, RenderedItems, SiteFiles,
    TextFile, UNTIL_WRITTEN,
};
use super::start::ServedState;
use super::view::{AboutSite, Reader, SEARCH_FIELD, Searching, SiteView};
use crate::configuration::redirects::site_path;
use crate::content::SiteRules;
use crate::content::{Asked, ShownItems, look_up_for_plugin};
use crate::discovery::{ServedDiscovery, SitemapStore, Sources, Stored, StoredFile};
use crate::extensions::{ExtensionStates, LookupRefusal, Reading, RequestFacts, Sandbox};
use crate::feeds::{self, FeedError};
use crate::index::{ContentIndex, IndexError};
use crate::live::Published;
use crate::markup::ContentMarkup;
use crate::places::Places;
use crate::proposals::{BeforePage, InsertionMarkup};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{self, ActiveTheme, Shown, Suggested, Themes, Wanted};
use crate::visibility::Visitors;

/// The site a server answers from: all of one commit, so that each answer agrees with every other.
/// `F` gives its files, `K` keeps rendered content, `P` reads the bodies of its items, and
/// `S`, `T`, and `E` are what [`Themes`] needs. `D` keeps its sitemap.
pub struct ServedSite<I, F, K, P, M, S: Sandbox, T, E: TemplateEngine, D, Q> {
    /// The index of the commit.
    pub index: I,
    /// The configuration of the commit.
    pub site: SiteConfiguration,
    /// The components of its plugins.
    pub components: Components,
    /// The sources of media that it names.
    pub library: Library,
    /// What is told of the site as a whole.
    pub about: AboutSite,
    /// The media files and assets of the commit.
    pub files: F,
    /// What was rendered before.
    pub rendered: K,
    /// Reads the bodies of items.
    pub markup: P,
    /// Where renderings are counted.
    pub metrics: M,
    /// The places for searches.
    pub places: Arc<Q>,
    /// What shows it.
    pub themes: Arc<Themes<S, T, E>>,
    /// What crawlers get.
    pub discovery: ServedDiscovery<D>,
    /// Which commit it is of.
    pub state: ServedState,
    /// The moment from which on visitors get it.
    pub since: Timestamp,
}

/// What a server that goes over to another commit has of it.
#[derive(Debug)]
pub struct NextCommit<I, F> {
    /// Its index.
    pub index: I,
    /// Its media files and assets.
    pub files: F,
    /// The icon that visitors get, if there is one.
    pub icon: Option<SiteIcon>,
    /// The version of `WhisperCMS`.
    pub version: &'static str,
}

impl<
    I: ContentIndex,
    F,
    K: RenderedItems,
    P: Clone,
    M: Clone,
    S: Sandbox,
    T,
    E: TemplateEngine,
    D: SitemapStore,
    Q,
> ServedSite<I, F, K, P, M, S, T, E, D, Q>
{
    /// What visitors see at `moment`.
    pub fn published(&self, moment: Timestamp) -> Published<'_, I, P> {
        Published {
            visitors: Visitors::new(&self.index, moment),
            rules: SiteRules::of(&self.site)
                .with_components(&self.components)
                .with_library(&self.library),
            markup: &self.markup,
        }
    }

    /// The site at the commit of `next`, which has the same configuration, from the moment `since` on. Every item whose
    /// record or HTML may differ is among the `changed`. Extensions, templates, and places stay in use, and so does the
    /// content of the items that did not change.
    #[must_use]
    pub fn at(
        &self,
        next: NextCommit<I, F>,
        changed: &BTreeSet<ContentId>,
        since: Timestamp,
    ) -> Self {
        let NextCommit {
            index,
            files,
            icon,
            version,
        } = next;
        let build = index.build();
        let sources = Sources {
            site: &self.site,
            environment: &self.state.environment,
            extensions: &self.state.settled.extensions,
            content: &build.digest,
            version,
        };
        Self {
            site: self.site.clone(),
            components: self.components.clone(),
            library: self.library.clone(),
            about: AboutSite::default(),
            files,
            rendered: self.rendered.without(changed),
            markup: self.markup.clone(),
            metrics: self.metrics.clone(),
            places: Arc::clone(&self.places),
            themes: Arc::clone(&self.themes),
            discovery: self.discovery.at(sources.key(), icon),
            state: self.state.at(build.commit.clone(), &build.digest),
            since,
            index,
        }
    }
}

impl<I, F, K, P, M, S: Sandbox, T, E: TemplateEngine, D: SitemapStore, Q: Places>
    ServedSite<I, F, K, P, M, S, T, E, D, Q>
{
    /// What visitors see at `moment`.
    #[must_use]
    pub fn view(&self, moment: Timestamp) -> SiteView<'_, I, K, P, M, Q> {
        SiteView {
            index: &self.index,
            site: &self.site,
            components: &self.components,
            library: &self.library,
            about: &self.about,
            rendered: &self.rendered,
            markup: &self.markup,
            metrics: &self.metrics,
            turn: self.places.turn(),
            moment,
            reader: Reader::Visitor,
            kept_out: self.discovery.kept_out().is_some(),
            icon: self.discovery.icon(),
        }
    }
}

impl<I, F, K, P, M, S, T, E, D, Q> ServedSite<I, F, K, P, M, S, T, E, D, Q>
where
    Q: Places + 'static,
    I: ContentIndex + Send + Sync + 'static,
    F: SiteFiles + 'static,
    K: RenderedItems + 'static,
    P: ContentMarkup + InsertionMarkup + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
    S: Sandbox + 'static,
    T: ExtensionStates + 'static,
    E: TemplateEngine + Send + Sync + 'static,
    E::Templates: Send + Sync,
    D: SitemapStore + Send + Sync + 'static,
{
    /// What visitors get who found `finding`, as [`Answers::answer`] says. If it is `uncounted`, a failure of the theme does
    /// not count against it.
    fn answered(
        &self,
        finding: Finding,
        (before, uncounted): (&BeforePage, bool),
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        let base = self.site.base_address();
        let detour = before.detour.as_ref();
        let page = |wanted: &Wanted<'_>, asked: &RequestFacts| {
            let instead = match detour {
                Some(Detour::Redirect { to, permanent }) => return Ok(moved(to, *permanent)),
                Some(Detour::Status(status)) => Some(*status),
                None => None,
            };
            let view = self.view(moment);
            let suggested = Suggested {
                instead,
                entries: &before.entries,
                widgets: &before.widgets,
                uncounted,
            };
            themes::answer(&self.themes, &view, wanted, asked, suggested).map(Answer::from)
        };
        let feed = |wanted: &Wanted<'_>, asked: &RequestFacts| {
            let make = || feed_or_why(feeds::make(&self.themes, &self.view(moment), wanted, asked));
            detour.map(instead_of_a_feed).map_or_else(make, Ok)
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
                    Searching::Busy => Ok(Answer::SearchBusy { retry: AGAIN }),
                };
            }
            Place::Shown { target, .. } if matches!(target.target, Target::Feed(_)) => {
                return feed(&Wanted::Page(Some(&target)), &asked());
            }
            Place::Shown { target, .. } => page(&Wanted::Page(Some(&target)), &asked())?,
            Place::Nothing { path } => {
                let routes = self.themes.active.as_ref().map(ActiveTheme::routes);
                match without_content(routes, &path) {
                    Ok(wanted) if wanted.feed().is_some() => return feed(&wanted, &asked()),
                    Ok(wanted) => page(&wanted, &asked())?,
                    Err(to) => redirect(&to, true, &asked()),
                }
            }
            Place::Text(file) => Answer::Text(file),
            Place::Unwritten => Answer::Unwritten {
                retry: UNTIL_WRITTEN,
            },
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
            Place::Elsewhere {
                location,
                permanent,
            } => Answer::Redirect {
                location,
                permanent,
            },
        })
    }
}

impl<I, F, K, P, M, S, T, E, D, Q> Answers for ServedSite<I, F, K, P, M, S, T, E, D, Q>
where
    Q: Places + 'static,
    I: ContentIndex + Send + Sync + 'static,
    F: SiteFiles + 'static,
    K: RenderedItems + 'static,
    P: ContentMarkup + InsertionMarkup + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
    S: Sandbox + 'static,
    T: ExtensionStates + 'static,
    E: TemplateEngine + Send + Sync + 'static,
    E::Templates: Send + Sync,
    D: SitemapStore + Send + Sync + 'static,
{
    type File = OpenFile<F::File, D::Text>;

    /// A file of `media/` or an asset of the theme when there is one, and otherwise what [`Visitors::resolve`] says, as
    /// `whisper address resolve` does. An address outside the site's base address has nothing. A search
    /// that `query` has as WordPress writes it, `s` at the home address, leads to the search page, and a feed,
    /// `feed`, to that of the site.
    fn find(
        &self,
        path: &str,
        query: Option<&str>,
        moment: Timestamp,
    ) -> Result<Finding, AnswerError> {
        let place = |place| Finding {
            item: None,
            feed: None,
            place,
        };
        let request = match RequestPath::parse(path, self.site.base_address()) {
            Ok(request) => request,
            Err(Malformed::OutsideBase) => return Ok(place(Place::Outside)),
            Err(_) => return Ok(place(Place::Malformed)),
        };
        if request.segments().is_empty()
            && let Some(query) = query
        {
            if let Some(location) = self.search_page(query) {
                return Ok(place(Place::Elsewhere {
                    location,
                    permanent: false,
                }));
            }
            if let Some(location) = self.feed_page(query) {
                return Ok(place(Place::Elsewhere {
                    location,
                    permanent: true,
                }));
            }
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
        let visitors = Visitors::new(&self.index, moment).with_files(self.site.discovery_files());
        let resolution = match visitors.resolve(&request)? {
            Resolution::File(file) => match self.for_crawlers(&file, moment)? {
                Some(file) => return Ok(place(file)),
                None => Resolution::NotFound,
            },
            resolution => resolution,
        };
        Ok(found(resolution, request, theme.map(ActiveTheme::routes)))
    }

    fn answer(
        &self,
        finding: Finding,
        before: &BeforePage,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        self.answered(finding, (before, false), asked, moment)
    }

    fn sample(
        &self,
        finding: Finding,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        self.answered(finding, (&BeforePage::default(), true), asked, moment)
    }

    fn commit(&self) -> &CommitId {
        &self.state.commit
    }

    fn reading(&self, shown: Option<ContentId>, moment: Timestamp) -> impl Reading {
        SiteReading {
            served: self,
            shown,
            moment,
        }
    }

    fn open(&self, file: &MediaFile, from: u64) -> Result<Self::File, AnswerError> {
        let opened = self.files.open(file).map_err(AnswerError::from);
        opened.map(|file| OpenFile::Media(file, Some(from)))
    }

    fn open_sitemap(
        &self,
        file: &SitemapFile,
        stored: &StoredFile,
    ) -> Result<Option<Self::File>, AnswerError> {
        let text = self.discovery.text(file, &stored.tag);
        text.map(|text| text.map(OpenFile::Sitemap))
            .map_err(AnswerError::from)
    }
}

/// An open file of a [`ServedSite`].
#[derive(Debug)]
pub enum OpenFile<F, T> {
    /// A media file, and where reading it starts, until it did.
    Media(F, Option<u64>),
    /// One of the sitemap.
    Sitemap(T),
}

impl<F: Read + Seek, T: Read> Read for OpenFile<F, T> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Media(file, from) => match from.take() {
                Some(from) => file
                    .seek(SeekFrom::Start(from))
                    .and_then(|_| file.read(bytes)),
                None => file.read(bytes),
            },
            Self::Sitemap(text) => text.read(bytes),
        }
    }
}

/// What a site has for the plugins of one request.
struct SiteReading<'a, T> {
    served: &'a T,
    /// The item that the page shows, if it shows one.
    shown: Option<ContentId>,
    moment: Timestamp,
}

impl<I, F, K, P, M, S, T, E, D, Q> Reading
    for SiteReading<'_, ServedSite<I, F, K, P, M, S, T, E, D, Q>>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
    S: Sandbox,
    E: TemplateEngine,
    D: SitemapStore,
{
    fn look_up(
        &self,
        lookup: &[u8],
        shown: bool,
        asked: &mut Asked,
    ) -> Result<String, LookupRefusal> {
        let view = self.served.view(self.moment);
        let shown = self.shown.as_ref().filter(|_| shown);
        look_up_for_plugin(&view, ShownItems::Page(shown), lookup, asked)
    }
}

/// The redirect to `to` that a plugin proposed.
fn moved(to: &SitePath, permanent: bool) -> Answer {
    Answer::Detour {
        location: to.as_str().to_owned(),
        permanent,
        route: None,
    }
}

/// What a visitor gets of `detour`, which a plugin proposed, instead of a feed.
fn instead_of_a_feed(detour: &Detour) -> Answer {
    match detour {
        Detour::Redirect { to, permanent } => moved(to, *permanent),
        Detour::Status(status) => Answer::NoFeed { status: *status },
    }
}

/// The answer with the feed that was `made`, or why there is none.
fn feed_or_why(made: Result<Shown, FeedError>) -> Result<Answer, AnswerError> {
    match made {
        Ok(shown) => Ok(shown.into()),
        Err(FeedError::Busy) => Ok(Answer::FeedBusy { retry: AGAIN }),
        Err(FeedError::Unread(error)) => Err(error),
    }
}

/// How long a visitor is asked to wait when too many others are searching or asking for feeds.
const AGAIN: Duration = Duration::from_secs(1);

/// The field of the form of a WordPress theme that holds what is searched for, at the home address.
const WORDPRESS_FIELD: &str = "s";

impl<I: ContentIndex, F, K, P, M, S: Sandbox, T, E: TemplateEngine, D: SitemapStore, Q: Places>
    ServedSite<I, F, K, P, M, S, T, E, D, Q>
{
    /// What a crawler gets who asks for `file` at `moment`; `None`: there is no such file.
    fn for_crawlers(
        &self,
        file: &DiscoveryFile,
        moment: Timestamp,
    ) -> Result<Option<Place>, IndexError> {
        Ok(match file {
            DiscoveryFile::Robots => Some(Place::Text(TextFile::Robots(
                self.discovery.robots().clone(),
            ))),
            DiscoveryFile::Sitemap(file) => match self.discovery.sitemap(moment, file)? {
                Stored::File(stored) => {
                    let file = file.clone();
                    Some(Place::Text(TextFile::Sitemap { file, stored }))
                }
                Stored::NoSitemap => Some(Place::Unwritten),
                Stored::NoFile => None,
            },
            DiscoveryFile::FormerSitemap if self.discovery.kept_out().is_none() => {
                let base = self.site.base_address().path();
                Some(Place::Elsewhere {
                    location: format!("{base}{}", SitemapFile::Whole.name()),
                    permanent: true,
                })
            }
            DiscoveryFile::Icon => self.discovery.icon().map(|icon| Place::Elsewhere {
                location: icon.original.address.clone(),
                permanent: false,
            }),
            DiscoveryFile::FormerSitemap => None,
        })
    }

    /// The search page with what `query` searches for as a WordPress theme writes it, if it does and the
    /// site has such a page.
    fn search_page(&self, query: &str) -> Option<String> {
        let typed = Typed::of_form(query, WORDPRESS_FIELD)?;
        let address = self.index.build().addresses().search()?;
        let path = site_path(&address, self.site.base_address());
        let searched = typed.as_form(SEARCH_FIELD);
        (!typed.text().is_empty()).then(|| format!("{path}?{searched}"))
    }

    /// The feed of the site that `query` asks for as a WordPress site has it, with the rest of the
    /// query, if the site has feeds.
    fn feed_page(&self, query: &str) -> Option<String> {
        let (format, rest) = FeedFormat::of_query(query)?;
        let of = FeedOf::Posts;
        let address = self.index.build().addresses().feed(&Feed { of, format })?;
        let path = site_path(&address, self.site.base_address());
        let mark = if rest.is_empty() { "" } else { "?" };
        Some(format!("{path}{mark}{rest}"))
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
                address: matched.address,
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
            Shown::BuiltIn { page, .. } if matches!(page.kind, Some(PageKind::Feed(_))) => {
                Self::Page(page)
            }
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

/// What `resolution` of `path` says is there, or the theme's own `routes`.
fn found(resolution: Resolution, path: RequestPath, routes: Option<&Routes>) -> Finding {
    let place = |feed, place| Finding {
        item: None,
        feed,
        place,
    };
    match resolution {
        Resolution::Found { target, address } => {
            let item = match &target.target {
                Target::Item(id) => Some(FoundItem {
                    kind: id.kind(),
                    address: address.to_string(),
                }),
                _ => None,
            };
            let feed = Wanted::Page(Some(&target)).feed();
            let place = Place::Shown { target, address };
            Finding { item, feed, place }
        }
        // The files that the site has were answered before.
        Resolution::File(_) | Resolution::NotFound => {
            let own = without_content(routes, &path);
            let feed = own.ok().and_then(|wanted| wanted.feed());
            place(feed, Place::Nothing { path })
        }
        Resolution::Redirect { to, permanent, .. } => {
            place(None, Place::Redirect { to, permanent })
        }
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
