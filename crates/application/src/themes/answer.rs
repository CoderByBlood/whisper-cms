//! The answer to a request that a page answers (research R9, R19): the page of the theme, or a built-in
//! one.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use domain::address::{Address, AddressKey, PageNumber, Paged, RequestPath, Target};
use domain::configuration::BaseAddress;
use domain::extension::{Ending, InvocationLimits};
use domain::feed::FeedFormat;
use domain::menu::LocationName;
use domain::policy::ExtensionId;
use domain::proposal::{AddedHeader, Decision, ErrorStatus, Joining, MenuProposal, WidgetProposal};
use domain::template::{RenderFailure, TemplateName, Value};
use domain::theme::hierarchy::{Step, names};
use domain::theme::{
    AnswerProblem, Choice, PAGE_HEADERS, PageHeader, PageKind, RouteMethod, RouteRequest,
    RouteTarget, ThemeAnswer, feed_headers, to_json,
};

use super::compose::Forms;
use super::counted::Counted;
use super::lookup::OfTheme;
use super::{ActiveTheme, Beside, Themes};
use crate::content::{Asker, Asking, ShownItems};
use crate::extensions::{
    Call, ExtensionStates, Invocation, InvokePorts, Judged, RequestFacts, RouteCall, Sandbox,
    invoke_judged,
};
use crate::feeds::{FeedSource, Found, Handed, checked};
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::menus::{Here, PageMenus, for_page};
use crate::places::Places;
use crate::proposals::{InsertionMarkup, Made, decide_entries, decide_widgets};
use crate::regions::{self, PageRegions};
use crate::serving::{AnswerError, Reader, RenderedItems, Searched, SiteView};
use crate::telemetry::catalogue::{THEME_ANSWER_DURATION, THEME_ANSWERS};
use crate::telemetry::{Label, Metrics};
use crate::templates::{RenderSettings, TemplateEngine, render};

/// How long a visitor is asked to wait when there is no place to run the theme.
const NO_PLACE: Duration = Duration::from_secs(1);

/// What plugins suggest for a page before it is made.
#[derive(Clone, Copy, Debug, Default)]
pub struct Suggested<'a> {
    /// A status, with the theme's page of what is not there.
    pub instead: Option<ErrorStatus>,
    /// Entries for its menus, in the order in which one goes before another.
    pub entries: &'a [MenuProposal],
    /// What plugins give for its widgets, in the same order.
    pub widgets: &'a [(ExtensionId, WidgetProposal)],
    /// Whether a failure of the theme does not count against it, as no visitor asked.
    pub uncounted: bool,
}

/// What a page is wanted for.
#[derive(Clone, Debug)]
pub enum Wanted<'a> {
    /// What visitors see, or `None` where they see nothing.
    Page(Option<&'a Paged>),
    /// The search page, for a search that has been made.
    Search(&'a Searched),
    /// An address of the theme's own.
    Own {
        /// The number of its route.
        number: usize,
        /// The target of its route.
        target: &'a RouteTarget,
        /// The address, as the route has it.
        address: Address,
        /// The values of its named segments.
        segments: BTreeMap<String, String>,
    },
}

/// A page or a feed, all of it.
#[derive(Clone, Debug, PartialEq)]
pub struct SitePage {
    /// Its status.
    pub status: u16,
    /// The headers that the theme set.
    pub headers: Vec<PageHeader>,
    /// Its HTML, or the XML of a feed.
    pub html: String,
    /// The route of the theme that answered; `None` for a built-in page.
    pub route: Option<String>,
    /// The kind of the page; `None` for a page at an address of the theme's own.
    pub kind: Option<PageKind>,
    /// The headers that plugins added, in the order in which they are sent.
    pub added: Vec<AddedHeader>,
    /// What a feed was made from, if plugins can add to it: it is the theme's, or the theme has no route for it
    /// and works.
    pub feed: Option<Box<FeedSource>>,
    /// How its template was chosen, for the headers of development mode; `None` for a built-in page.
    pub chosen: Option<Box<Chosen>>,
}

impl SitePage {
    /// This, for the proposals of plugins: none applies to a feed that they cannot add to.
    pub const fn made(&mut self) -> Made<'_> {
        match (&self.kind, &self.feed) {
            (Some(PageKind::Feed(_)), None) => Made::Other,
            _ => Made::Page(self),
        }
    }

    /// The headers that this is sent with when it is the theme's: those of every page, those that the
    /// theme set, and those that plugins added. `Cache-Control` of the theme, or else of a plugin, takes
    /// the place of the page's own.
    pub fn sent_headers(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let caching = "cache-control";
        let said = self.headers.iter().any(|one| one.name() == caching)
            || self
                .added
                .iter()
                .any(|one| one.joining() == Joining::Fallback);
        let own = match self.kind {
            Some(PageKind::Feed(format)) => feed_headers(format),
            _ => PAGE_HEADERS,
        };
        let whole = own
            .into_iter()
            .filter(move |(name, _)| !said || *name != caching);
        whole
            .chain(self.headers.iter().map(|one| (one.name(), one.value())))
            .chain(self.added.iter().map(|one| (one.name(), one.value())))
    }
}

/// Why a page is not the theme's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WithoutTheme {
    /// No theme is active.
    None,
    /// It has no route for feeds of this format.
    NoRoute,
    /// Its handler, its answer, or its template failed.
    Failed,
    /// It is in quarantine.
    Quarantined,
    /// There was no free place for it.
    Busy,
}

impl WithoutTheme {
    /// The name in telemetry.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "no-theme",
            Self::NoRoute => "no-route",
            Self::Failed => "failed",
            Self::Quarantined => "quarantined",
            Self::Busy => "busy",
        }
    }
}

/// What a visitor is shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// A page of the theme.
    Page(SitePage),
    /// Another address of the site to ask at, as the theme says.
    Redirect {
        /// The address, with its query if it has one.
        to: String,
        /// Whether it is for good.
        permanent: bool,
        /// The route of the theme that answered.
        route: String,
    },
    /// A built-in page.
    BuiltIn {
        /// The page.
        page: SitePage,
        /// Why it is not the theme's.
        why: WithoutTheme,
    },
    /// Nothing: a page of the theme's own failed, or a built-in one.
    Failed {
        /// Why, for the log and never for a visitor.
        reason: String,
    },
    /// Nothing for now: a page of the theme's own, which cannot run.
    Unavailable {
        /// How long to wait before asking again.
        retry: Duration,
    },
}

/// What visitors are shown, and how it came about, for the harness.
#[derive(Debug)]
pub(crate) struct Watched<'a> {
    /// What they are shown.
    pub(crate) shown: Shown,
    /// The route that answered.
    pub(crate) route: Option<&'a RouteTarget>,
    /// The template of the theme's page, and what it got.
    pub(crate) template: Option<(Box<Chosen>, Value)>,
    /// What the sandbox gave; `None` when the handler did not run.
    pub(crate) invocation: Option<Invocation>,
}

/// The template of a page of the theme, and how it was chosen. It is for the harness and the authors of
/// themes, and never in a page (specs/032-default-theme).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// The theme that has the template: the one that the site names, or its parent.
    pub theme: ExtensionId,
    /// The template.
    pub template: TemplateName,
    /// The names that were tried, in their order; the last one is the template's.
    pub tried: Vec<TemplateName>,
}

/// The template of a page of the theme, and what that got.
type Of = Option<(Box<Chosen>, Value)>;

/// What came of asking the theme.
enum Told {
    /// A page or a redirect, and what it was made from.
    Good(Shown, Of),
    /// The site itself could not be read, for which the theme is not to blame.
    Unread(AnswerError),
    Without(WithoutTheme, Without),
}

/// What an address of the theme's own is answered without a page.
enum Without {
    Reason(String),
    Retry(Duration),
}

/// What visitors who asked for `wanted` with `asked` are shown of `site`: the page that the handler of
/// the active theme answers with, or a built-in one. An address of the theme's own has no built-in page.
///
/// With the status `instead`, which a plugin proposed, the theme is asked for the page of what is not
/// there, and is told the status and nothing of what is there. Its page has this status. If it gives
/// none, visitors are shown what they would be shown without the status
/// (specs/026-plugin-response-proposals research R8).
///
/// Runs in the span `whisper.theme.answer` with the route and the outcome, and counts and times the
/// answer. A theme that gives no page is the warning `a theme failed to answer`, with its name and the
/// route. Nothing of the request or of the page is ever recorded.
///
/// # Errors
///
/// [`AnswerError`] when the site itself cannot be read.
pub fn answer<S, T, E, I, K, P, M, Q>(
    themes: &Themes<S, T, E>,
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
    asked: &RequestFacts,
    suggested: Suggested<'_>,
) -> Result<Shown, AnswerError>
where
    Q: Places,
    S: Sandbox,
    T: ExtensionStates,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    answer_watched(themes, site, wanted, asked, suggested).map(|watched| watched.shown)
}

/// As [`answer`], and also how it came about.
pub(crate) fn answer_watched<'a, S, T, E, I, K, P, M, Q>(
    themes: &'a Themes<S, T, E>,
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'a>,
    asked: &RequestFacts,
    suggested: Suggested<'_>,
) -> Result<Watched<'a>, AnswerError>
where
    Q: Places,
    S: Sandbox,
    T: ExtensionStates,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let nothing = Wanted::Page(None);
    let instead = suggested.instead;
    let of_theme = if instead.is_some() { &nothing } else { wanted };
    let kind = of_theme.kind();
    let route = route(themes.active.as_ref(), kind.as_ref(), of_theme);
    let feed = wanted.feed().is_some();
    let reader = if feed {
        Reader::Subscriber
    } else {
        site.reader
    };
    let site = &SiteView { reader, ..*site };
    let span = answer_span(route.map(|(_, target)| target), feed);
    span.in_scope(|| {
        let started = Instant::now();
        let Found {
            value,
            feed: handed,
            step,
        } = found(site, kind.as_ref(), of_theme, route.is_some())?;
        let theme = themes.active.as_ref().filter(|_| route.is_some());
        let page = (of_theme, kind.as_ref(), &value);
        let places = page_places((theme, suggested), site, page, asked)?;
        let page = Page {
            themes,
            site,
            places,
            about: site.about.of(reader, || site.about()),
            found: value,
            feed: handed,
            step,
            instead,
            uncounted: suggested.uncounted,
            span: &span,
        };
        let (told, invocation) = if let (Some(theme), Some(route)) = (&themes.active, route) {
            page.ask(theme, route, of_theme, asked)
        } else {
            let (why, reason) = if themes.active.is_some() {
                (
                    WithoutTheme::NoRoute,
                    "the theme has no route for this feed",
                )
            } else {
                (WithoutTheme::None, "there is no active theme")
            };
            let reason = Without::Reason(reason.to_owned());
            (Told::Without(why, reason), None)
        };
        let outcome = match &told {
            Told::Good(Shown::Redirect { .. }, _) => "redirect",
            Told::Good(..) => "page",
            Told::Unread(_) => "unread",
            Told::Without(why, _) => why.as_str(),
        };
        let shown = match (told, wanted.kind()) {
            (Told::Good(shown, of), _) => Ok((shown, of)),
            (Told::Unread(error), _) => Err(error),
            (Told::Without(why, _), Some(kind)) => {
                let found = if instead.is_some() {
                    found(site, Some(&kind), wanted, false)
                } else {
                    let feed = page.feed.clone();
                    Ok(Found {
                        feed,
                        ..Found::from(page.found.clone())
                    })
                };
                found.and_then(|Found { value, feed, .. }| {
                    let works = why == WithoutTheme::NoRoute && themes.works();
                    let source = feed.filter(|_| works).map(|handed| {
                        let entries = handed.entries.clone();
                        Box::new(FeedSource::new(handed, entries, vec![value.clone()]))
                    });
                    beside(site, wanted, asked, &value)
                        .map(|beside| (page.built_in(kind, (&value, beside, source), why), None))
                })
            }
            (Told::Without(_, Without::Reason(reason)), None) => {
                Ok((Shown::Failed { reason }, None))
            }
            (Told::Without(_, Without::Retry(retry)), None) => {
                Ok((Shown::Unavailable { retry }, None))
            }
        };
        span.record("outcome", outcome);
        let labels = [Label::new("outcome", outcome)];
        site.metrics.add(&THEME_ANSWERS, 1, &labels);
        let time = started.elapsed().as_secs_f64();
        site.metrics.record(&THEME_ANSWER_DURATION, time, &labels);
        shown.map(|(shown, template)| Watched {
            shown,
            route: route.map(|(_, target)| target),
            template,
            invocation,
        })
    })
}

/// The span of an answer of `route`, if the active theme has one for it; of the built-in `feed` otherwise.
fn answer_span(route: Option<&RouteTarget>, feed: bool) -> tracing::Span {
    let built_in = feed.then(|| "feed".to_owned());
    tracing::info_span!(
        "whisper.theme.answer",
        route = route.map(ToString::to_string).or(built_in),
        outcome = tracing::field::Empty,
        template = tracing::field::Empty,
        template_theme = tracing::field::Empty,
        lookups = tracing::field::Empty,
    )
}

impl Wanted<'_> {
    /// The kind of the page, unless it is of the theme's own.
    fn kind(&self) -> Option<PageKind> {
        match self {
            Self::Page(shown) => Some(PageKind::of(shown.map(|paged| &paged.target))),
            Self::Search(_) => Some(PageKind::Search),
            Self::Own { .. } => None,
        }
    }

    /// The format of the feed that it is, if it is one, also at an address of the theme's own.
    pub(crate) const fn feed(&self) -> Option<FeedFormat> {
        match self {
            Self::Page(Some(paged)) => match &paged.target {
                Target::Feed(feed) => Some(feed.format),
                _ => None,
            },
            Self::Own {
                target: RouteTarget::OwnFeed(format, _),
                ..
            } => Some(*format),
            _ => None,
        }
    }
}

/// What a page of a theme shows beside what was found.
#[derive(Default)]
struct PagePlaces {
    /// Its locations; `None` when it has none.
    menus: Option<PageMenus>,
    /// Its regions; `None` when it has none.
    regions: Option<PageRegions>,
    /// What the page tells search engines; `None` in a feed.
    discovery: Option<Value>,
}

impl PagePlaces {
    /// The values that templates get of them.
    fn values(&self) -> Vec<(&'static str, Value)> {
        let menus = self.menus.as_ref().map(|menus| ("menus", menus.value()));
        let regions = self.regions.as_ref();
        let regions = regions.map(|regions| ("regions", regions.value()));
        let discovery = self.discovery.clone().map(|value| ("discovery", value));
        menus.into_iter().chain(regions).chain(discovery).collect()
    }
}

/// What the locations and regions of `theme` show to those who asked for `wanted`, a page of `kind`, with
/// `asked`, and with which entries and widgets that plugins have `suggested`, and what the page tells search
/// engines, with what was `found`. Nothing in a feed.
fn page_places<L, C, I, K, P, M, Q>(
    (theme, suggested): (Option<&ActiveTheme<L, C>>, Suggested<'_>),
    site: &SiteView<'_, I, K, P, M, Q>,
    (wanted, kind, found): (&Wanted<'_>, Option<&PageKind>, &Value),
    asked: &RequestFacts,
) -> Result<PagePlaces, AnswerError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let Some(theme) = theme.filter(|_| wanted.feed().is_none()) else {
        return Ok(PagePlaces::default());
    };
    let discovery = discovery(site, wanted, found)?;
    let said = theme.templates_said();
    let (locations, regions) = (&said.locations, &said.regions);
    if locations.all().is_empty() && regions.all().is_empty() {
        return Ok(PagePlaces {
            discovery,
            ..PagePlaces::default()
        });
    }
    let base = site.site.base_address();
    let page = here(wanted, &asked.path, base);
    let here = at(page.as_ref(), asked);
    let prepared = site.prepared()?;
    let menus = (!locations.all().is_empty()).then(|| {
        let entries = suggested.entries;
        let decisions = decide_entries(entries, (theme.accepts(), locations), kind, &asked.path);
        let decided = entries.iter().zip(decisions);
        let added = decided.filter(|(_, decision)| *decision == Decision::Applied);
        let added: Vec<_> = added.map(|(entry, _)| entry).collect();
        for_page(&prepared.menus, locations.all().keys(), here).with(&added, base, here)
    });
    let regions = (!regions.all().is_empty()).then(|| {
        let given = suggested.widgets.iter().map(|(plugin, one)| (plugin, one));
        let given: Vec<_> = if suggested.widgets.is_empty() {
            Vec::new()
        } else {
            let placed = site.site.regions().of_plugins(regions);
            let rules = (theme.accepts(), &placed);
            let decisions = decide_widgets(given.clone(), rules, kind, &asked.path);
            let decided = given.zip(decisions);
            let applied = decided.filter(|(_, decision)| *decision == Decision::Applied);
            applied.map(|(one, _)| one).collect()
        };
        regions::for_page(&prepared.regions, regions.all().keys(), &given, here)
    });
    Ok(PagePlaces {
        menus,
        regions,
        discovery,
    })
}

/// The `page` that was `asked` for, if a link can lead to it.
fn at<'a>(page: Option<&'a AddressKey>, asked: &'a RequestFacts) -> Option<Here<'a>> {
    page.map(|page| Here {
        page,
        query: asked.query.as_deref(),
    })
}

/// What the page for `wanted` tells search engines, with what was `found`; `None` in a feed.
fn discovery<I, K, P, M, Q>(
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
    found: &Value,
) -> Result<Option<Value>, IndexError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    let page = wanted.feed().is_none();
    page.then(|| {
        site.metadata(wanted, found)
            .map(|metadata| metadata.value())
    })
    .transpose()
}

/// What a built-in page for `wanted` gets beside what was `found`.
fn beside<I, K, P, M, Q>(
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
    asked: &RequestFacts,
    found: &Value,
) -> Result<Beside, AnswerError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    main_menu(site, wanted, asked).and_then(|menu| {
        let discovery = discovery(site, wanted, found);
        discovery
            .map(|discovery| [("menu", menu), ("discovery", discovery)])
            .map_err(AnswerError::from)
    })
}

/// The entries of the menu in the header of a built-in page, if the site assigned one to `primary`. None in a feed.
fn main_menu<I, K, P, M, Q>(
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
    asked: &RequestFacts,
) -> Result<Option<Value>, AnswerError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let primary = LocationName::primary();
    if wanted.feed().is_some() || site.site.menus().at(&primary).is_none() {
        return Ok(None);
    }
    let page = here(wanted, &asked.path, site.site.base_address());
    let menus = for_page(
        &site.prepared()?.menus,
        [&primary],
        at(page.as_ref(), asked),
    );
    Ok(menus.entries(primary.as_str()).cloned())
}

/// The key of the page that menus lead to when `path`, below `base`, was asked for and shows `wanted`: on a further
/// page of a listing, of its first one. `None` for what is not there.
fn here(wanted: &Wanted<'_>, path: &str, base: &BaseAddress) -> Option<AddressKey> {
    let page = match wanted {
        Wanted::Page(shown) => shown.map(|shown| shown.page),
        Wanted::Search(searched) => Some(searched.page),
        Wanted::Own { .. } => Some(PageNumber::FIRST),
    };
    let request = page.zip(RequestPath::parse(path, base).ok());
    request.map(|(page, request)| {
        let key = request.key();
        if page == PageNumber::FIRST {
            key
        } else {
            key.first_page()
        }
    })
}

/// The number and the target of the route that answers `wanted`, a page of `kind` if it has one.
fn route<'a, L, C>(
    theme: Option<&'a ActiveTheme<L, C>>,
    kind: Option<&PageKind>,
    wanted: &Wanted<'a>,
) -> Option<(usize, &'a RouteTarget)> {
    match (wanted, kind) {
        (Wanted::Own { number, target, .. }, _) => Some((*number, *target)),
        (Wanted::Page(_) | Wanted::Search(_), kind) => theme
            .zip(kind)
            .and_then(|(theme, kind)| theme.routes().choose(kind)),
    }
}

/// The value of what was found, with what only themes show if it is `for_theme`.
fn found<I, K, P, M, Q>(
    site: &SiteView<'_, I, K, P, M, Q>,
    kind: Option<&PageKind>,
    wanted: &Wanted<'_>,
    for_theme: bool,
) -> Result<Found, AnswerError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let only = |kind: &str| Value::fields([("kind", Value::text(kind))]);
    match (wanted, kind) {
        (Wanted::Page(Some(shown)), Some(kind)) => site.found(kind, shown, for_theme),
        (Wanted::Page(_), _) => Ok(Found::from(only("not-found")).at(Step::of(None))),
        (Wanted::Search(searched), _) => site.found_by(searched),
        (
            Wanted::Own {
                target: RouteTarget::OwnFeed(format, _),
                address,
                ..
            },
            _,
        ) => Ok(site.own_feed(*format, address)),
        (Wanted::Own { .. }, _) => Ok(only("address").into()),
    }
}

/// The step of `wanted` in the template hierarchy; `None` for a feed, and for an address of a theme's own.
pub(crate) fn step_of<I, K, P, M, Q>(
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
) -> Result<Option<Step>, AnswerError>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    found(site, wanted.kind().as_ref(), wanted, false).map(|found| found.step)
}

/// What one page is made from.
struct Page<'a, S: Sandbox, T, E: TemplateEngine, I, K, P, M, Q: Places> {
    themes: &'a Themes<S, T, E>,
    site: &'a SiteView<'a, I, K, P, M, Q>,
    /// The value of the site.
    about: Value,
    /// The value of what was found.
    found: Value,
    /// What its feed is compared with, if it is one.
    feed: Option<Handed>,
    /// Its step in the template hierarchy, if it is a page of the site.
    step: Option<Step>,
    /// What the locations and regions of the theme show.
    places: PagePlaces,
    /// The status that a plugin proposed.
    instead: Option<ErrorStatus>,
    /// Whether a failure does not count.
    uncounted: bool,
    /// The span of the answer.
    span: &'a tracing::Span,
}

impl<S, T, E, I, K, P, M, Q> Page<'_, S, T, E, I, K, P, M, Q>
where
    Q: Places,
    S: Sandbox,
    T: ExtensionStates,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    /// What the handler of the route `number` of `theme` says.
    fn ask(
        &self,
        theme: &ActiveTheme<S::Module, E::Templates>,
        (number, target): (usize, &RouteTarget),
        wanted: &Wanted<'_>,
        asked: &RequestFacts,
    ) -> (Told, Option<Invocation>) {
        let headers = asked.headers.iter();
        let headers: Vec<(&str, &[u8])> = headers
            .map(|(name, value)| (name.as_str(), value.as_slice()))
            .collect();
        let none = BTreeMap::new();
        let segments = match wanted {
            Wanted::Own { segments, .. } => segments,
            Wanted::Page(_) | Wanted::Search(_) => &none,
        };
        let own = self.feed.as_ref().map(|feed| PageKind::Feed(feed.format));
        let kind = wanted.kind().or(own);
        let found = kind.as_ref().map(ToString::to_string);
        let route = target.to_string();
        let menus = self.places.menus.as_ref().map(PageMenus::counts);
        let request = RouteRequest {
            route: &route,
            method: RouteMethod::Get.as_str(),
            path: &asked.path,
            query: asked.query.as_deref(),
            headers: &headers,
            segments,
            moment: self.site.moment,
            site: &self.about,
            found: found.as_deref().unwrap_or("address"),
            status: self.instead.map(ErrorStatus::get),
            menus: menus.as_ref(),
        };
        let call = Call::route(
            RouteCall {
                number,
                request: request.to_json(),
                found: to_json(&self.found, "found"),
            },
            &InvocationLimits::STANDARD,
        );
        let ports = InvokePorts {
            sandbox: &self.themes.sandbox,
            states: &Counted {
                states: &self.themes.states,
                uncounted: self.uncounted,
            },
            metrics: self.site.metrics,
        };
        let shown = match wanted {
            Wanted::Page(Some(Paged {
                target: Target::Item(id),
                ..
            })) => Some(id),
            _ => None,
        };
        let theirs = Asker::Theme(self.places.menus.as_ref());
        let asking = Asking::new(self.site, theirs, ShownItems::Page(shown));
        let mut asking = OfTheme::new(asking, theme.assets());
        let now = self.themes.began.elapsed();
        let (judged, invocation) = invoke_judged(
            &ports,
            &theme.as_invocable(),
            &call,
            &mut asking,
            now,
            |result, asking| match asking.asked.failed() {
                Some(error) => Ok(Err(error.clone())),
                None => self.judge(theme, result, asking, (route, kind)).map(Ok),
            },
        );
        self.span.record("lookups", asking.lookups.len());
        let told = match judged {
            Judged::Done(Ok((shown, of))) => Told::Good(shown, of),
            Judged::Done(Err(error)) => Told::Unread(error),
            Judged::Failed(ending) => {
                failed(theme, target, &ending);
                Told::Without(WithoutTheme::Failed, Without::Reason(ending.to_string()))
            }
            Judged::Busy => Told::Without(WithoutTheme::Busy, Without::Retry(NO_PLACE)),
            Judged::Quarantined { until } => {
                let wait = until.saturating_sub(self.themes.began.elapsed());
                Told::Without(WithoutTheme::Quarantined, Without::Retry(wait))
            }
        };
        (told, invocation)
    }

    /// What the answer in `result` of `route` shows, for a page of `kind` if it has one, or why it cannot
    /// be used.
    fn judge(
        &self,
        theme: &ActiveTheme<S::Module, E::Templates>,
        result: &Invocation,
        asking: &OfTheme<'_, I, K, P, M, Q>,
        (route, kind): (String, Option<PageKind>),
    ) -> Result<(Shown, Of), String> {
        let says = |problem: AnswerProblem| problem.to_string();
        let bytes = result.answer.as_deref();
        let answer = bytes
            .ok_or(AnswerProblem::Missing)
            .and_then(ThemeAnswer::parse)
            .map_err(says)?;
        let places = self.places.values();
        let (site, settings) = (&self.about, theme.settings());
        let context = answer
            .context(&self.found, &asking.lookups, site, settings, places)
            .map_err(says)?;
        match answer {
            ThemeAnswer::Redirect { to, permanent } => {
                RequestPath::parse(to.as_str(), self.site.site.base_address())
                    .map(|_| {
                        let to = to.as_str().to_owned();
                        let shown = Shown::Redirect {
                            to,
                            permanent,
                            route,
                        };
                        (shown, None)
                    })
                    .map_err(|_| says(AnswerProblem::Elsewhere))
            }
            ThemeAnswer::Page {
                status: own,
                headers,
                template,
                ..
            } => {
                let templates = theme
                    .templates()
                    .ok_or_else(|| "the theme has no templates".to_owned())?;
                let chosen = self.choose(theme, templates, template).map_err(says)?;
                match (&self.feed, chosen.template.is_xml()) {
                    (Some(_), false) => return Err(says(AnswerProblem::FeedTemplate)),
                    (None, true) => return Err(says(AnswerProblem::PageTemplate)),
                    _ => {}
                }
                let settings = RenderSettings {
                    time_zone: self.site.site.time_zone(),
                    assets: theme.assets(),
                };
                let (engine, metrics) = (&self.themes.engine, self.site.metrics);
                // The bodies of a feed have no components that can get a form.
                let forms = Forms::new((engine, metrics), theme, templates, settings);
                let context = forms.within(context);
                render(
                    engine,
                    metrics,
                    &|name, original| theme.whose(name, original),
                    templates,
                    &chosen.template,
                    &context,
                    &settings,
                )
                .map_err(|failure| of_theme(theme, &failure))
                .and_then(|made| self.sendable(made, asking))
                .map(|(html, feed)| {
                    let usual = kind.as_ref().map_or(200, PageKind::status);
                    let instead = self.instead.map(ErrorStatus::get);
                    let own = own.map(domain::theme::PageStatus::get);
                    let chosen = Box::new(chosen);
                    let page = SitePage {
                        status: instead.or(own).unwrap_or(usual),
                        headers,
                        html,
                        route: Some(route),
                        kind,
                        added: Vec::new(),
                        feed,
                        chosen: Some(chosen.clone()),
                    };
                    (Shown::Page(page), Some((chosen, context)))
                })
            }
        }
    }

    /// The template of a page that is answered with `choice`: the one that it names, or the most specific one of
    /// `templates` that fits the page. Only names of compiled templates are compared, so nothing is read,
    /// and nothing that a visitor sends can name a file.
    fn choose(
        &self,
        theme: &ActiveTheme<S::Module, E::Templates>,
        templates: &E::Templates,
        choice: Choice,
    ) -> Result<Chosen, AnswerProblem> {
        let step = match choice {
            Choice::Named(template) => {
                let tried = vec![template.clone()];
                return Ok(self.chosen(theme, template, tried));
            }
            Choice::Hierarchy if !theme.templates_said().hierarchy => {
                return Err(AnswerProblem::NoHierarchy);
            }
            Choice::Hierarchy => self.step.clone().ok_or(AnswerProblem::NoStep)?,
        };
        let step = step.within(&theme.templates_said().offers);
        let mut tried = Vec::new();
        for template in names(&step) {
            tried.push(template.clone());
            if self.themes.engine.has(templates, &template) {
                self.span.record("template", step.reason(&template));
                return Ok(self.chosen(theme, template, tried));
            }
        }
        Err(AnswerProblem::NoTemplate)
    }

    /// `template` of `theme`, which was chosen after those that were `tried`.
    fn chosen(
        &self,
        theme: &ActiveTheme<S::Module, E::Templates>,
        template: TemplateName,
        tried: Vec<TemplateName>,
    ) -> Chosen {
        let of = theme.theme_of_template(&template);
        self.span
            .record("template_theme", tracing::field::display(of));
        Chosen {
            theme: of.clone(),
            template,
            tried,
        }
    }

    /// What a template `made`, which for a feed keeps to the rules of feeds, with what it was made from, or the
    /// rule that it breaks.
    fn sendable(
        &self,
        made: String,
        asking: &OfTheme<'_, I, K, P, M, Q>,
    ) -> Result<(String, Option<Box<FeedSource>>), String> {
        let Some(feed) = &self.feed else {
            return Ok((made, None));
        };
        let found = asking.lookups.iter().flatten();
        let values = || std::iter::once(&self.found).chain(found.clone());
        let given = (asking.entries.as_slice(), values());
        checked(self.site.markup, made, feed, given, self.site.site.html())
            .map(|(checked, given)| {
                let (text, entries, places) = checked.into_parts();
                let values = values().cloned().collect();
                let source = FeedSource::new(feed.clone(), entries, values);
                let source = source.with_checked(places, given);
                (text, Some(Box::new(source)))
            })
            .map_err(|fault| format!("the feed breaks a rule at {fault}"))
    }

    /// The built-in page of `kind` with what was `found` and other values `beside` it, which is shown because of
    /// `why`. A `feed` is for one that plugins can add to.
    fn built_in(
        &self,
        kind: PageKind,
        (found, beside, feed): (&Value, Beside, Option<Box<FeedSource>>),
        why: WithoutTheme,
    ) -> Shown {
        let Some(pages) = &self.themes.built_in else {
            return Shown::Failed {
                reason: "there are no built-in pages".to_owned(),
            };
        };
        let values = (found, &self.about, beside);
        let zone = self.site.site.time_zone();
        pages
            .render(&self.themes.engine, self.site.metrics, &kind, values, zone)
            .map_or_else(
                |failure| Shown::Failed {
                    reason: format!("a built-in page cannot be made: {failure}"),
                },
                |html| Shown::BuiltIn {
                    page: SitePage {
                        status: kind.status(),
                        headers: Vec::new(),
                        html,
                        route: None,
                        kind: Some(kind),
                        added: Vec::new(),
                        feed,
                        chosen: None,
                    },
                    why,
                },
            )
    }
}

/// What `failure` was, and whose template it was in if `theme` has a parent.
fn of_theme<L, C>(theme: &ActiveTheme<L, C>, failure: &RenderFailure) -> String {
    let of = theme.whose(&failure.template, failure.original);
    if theme.has_parent() {
        format!("{failure}, in a template of `{of}`")
    } else {
        failure.to_string()
    }
}

/// Says in the log that `theme` gave no answer for the route of `target`.
fn failed<L, C>(theme: &ActiveTheme<L, C>, target: &RouteTarget, ending: &Ending) {
    tracing::warn!(
        theme = %theme.id(),
        route = %target,
        reason = %ending,
        "a theme failed to answer"
    );
}
