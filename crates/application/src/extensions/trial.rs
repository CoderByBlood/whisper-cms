//! Testing an extension as a server runs it: the same checks, grants, start, budgets, quarantine, and
//! invocations, with one extension and the grants that each test chooses
//! (specs/024-extension-sdk research R12). A theme answers for a site that the test file names, through
//! the use case of the server (specs/025-theme-runtime research R16). What a plugin proposes is taken, and
//! what plugins propose for a theme's page is judged and applied, by the code that serves
//! (specs/026-plugin-response-proposals FR-028). An event of another plugin comes without that plugin, and
//! nobody is told of what a plugin emits (specs/081-plugin-events contracts/test-file.md). Services answer
//! what the test says (specs/028-outbound-network contracts/test-file.md). A test gives settings, and with
//! any that a server refuses it has no steps (specs/029-extension-configuration contracts/test-file.md). Components
//! are shown as on a site (specs/036-content-components contracts/sdk.md).

mod component;
mod names;
mod request;
mod robots;
mod services;
mod sitemap;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use domain::address::{Paged, RequestPath, Resolution, Target};
use domain::component::Components;
use domain::configuration::{BaseAddress, CrawlerRules, SiteConfiguration};
use domain::content::ContentId;
use domain::discovery::SiteIcon;
use domain::extension::trial::{
    Answered, Difference, Get, Inputs, Level, Line, Outcome, RefusedSetting, Sent, Step,
    StepResult, TestFile, Trial, Unsettled,
};
use domain::extension::{
    Access, Capability, Ending, EntryPoint, EventName, InvocationLimits, Manifest, PackageLimits,
    PackagePath, RequestBudget,
};
use domain::media::{Library, MediaPath, same_name};
use domain::plugin_event::PluginEvent;
use domain::proposal::{Decision, Detour};
use domain::setting::{FileValues, Settings};
use domain::template::Value;
use domain::theme::{Assets, Lookup, PageKind, RouteMethod};
use jiff::Timestamp;
pub use names::{Addressed, page_names};
use request::{Asking, Refused};
use services::{Handled, Played, Script};

use super::build::incompatible;
use super::check::{module_problems, parse_manifest};
use super::contents::read_presentation;
use super::load::failed_start;
use super::outbound::Origin;
use super::requests::Wanted;
use super::templates::compile_templates;
use super::{
    AuthorPorts, Call, CheckError, ExtensionStates, Invocable, Invocation, InvokePorts, Judged,
    LineLevel, LookupRefusal, ModuleError, ModuleReader, NoSurroundings, PackageFiles, Reading,
    RequestFacts, Sandbox, theme_parts,
};
use crate::configuration::load::read_problems;
use crate::configuration::{ConfigurationFiles, Invalid, ReadError};
use crate::content::{Asked, ShownItems, look_up_for_plugin};
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::places::{Alone, Places, Turn};
use crate::proposals::{Collected, Collector, InsertionMarkup, KeptSnippets, Made, Proposing};
use crate::serving::{
    AboutSite, AnswerError, Reader, RenderedItems, Searching, SiteView, without_content,
};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{
    self, ActiveTheme, BuiltInPages, Chosen, Parts, ResolvedTheme, Shown, SitePage, Suggested,
    Themes, answer_watched, inherit,
};
use crate::visibility::Visitors;

/// What loading a package for its tests needs.
#[derive(Debug)]
pub struct TrialLoadPorts<'a, F, D, W, S, E> {
    /// Reads the package's files.
    pub files: &'a F,
    /// Parses its manifest.
    pub documents: &'a D,
    /// Checks its module.
    pub modules: &'a W,
    /// Prepares the module to run.
    pub sandbox: &'a S,
    /// Compiles the templates of a theme.
    pub templates: &'a E,
}

/// What running tests needs.
#[derive(Debug)]
pub struct TrialPorts<'a, S, T, M, X, N> {
    /// Runs the extension.
    pub sandbox: &'a S,
    /// Makes the fresh states that each test starts from.
    pub states: fn() -> T,
    /// Where invocations are counted, as on a server.
    pub metrics: &'a M,
    /// What proposals are checked and judged with: for a theme, its own rules and those of its site.
    pub proposing: &'a Proposing<X, N>,
}

/// The site that a theme shows in its tests.
#[derive(Debug)]
pub struct TrialSite<'a, E, I, K, P> {
    /// Renders the theme's templates.
    pub engine: &'a E,
    /// The site's index.
    pub index: &'a I,
    /// Its configuration.
    pub site: &'a SiteConfiguration,
    /// The components of its content.
    pub components: &'a Components,
    /// The sources of media that it names.
    pub library: &'a Library,
    /// Keeps what was rendered.
    pub rendered: &'a K,
    /// Reads the bodies of its items.
    pub markup: &'a P,
    /// The templates of the built-in pages, for the feeds that the theme does not make: each its name and
    /// its text.
    pub built_in: &'a [(&'a str, &'a str)],
    /// Its media files, each by its path, such as `media/logo.png`.
    pub media: &'a BTreeSet<String>,
    /// Its icon, if it has one.
    pub icon: Option<&'a SiteIcon>,
    /// Whether search engines are kept out of it, which a test of a theme can say itself.
    pub kept_out: bool,
}

/// What a plugin reads during one step of a test.
struct Seen<'a, E, I, K, P, M> {
    site: &'a TrialSite<'a, E, I, K, P>,
    metrics: &'a M,
    moment: Timestamp,
    /// The item that the page shows, if it shows one.
    shown: Option<ContentId>,
}

impl<E, I, K, P, M> Reading for Seen<'_, E, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    fn look_up(
        &self,
        lookup: &[u8],
        shown: bool,
        asked: &mut Asked,
    ) -> Result<String, LookupRefusal> {
        // One handler after the other: no search ever waits.
        let places = Alone;
        let about = AboutSite::default();
        let view = self
            .site
            .view(&about, (self.metrics, places.turn(), self.moment));
        let shown = self.shown.as_ref().filter(|_| shown);
        look_up_for_plugin(&view, ShownItems::Page(shown), lookup, asked)
    }
}

/// A site without anything, where a test names none.
struct Empty;

impl Reading for Empty {
    fn look_up(&self, lookup: &[u8], _: bool, _: &mut Asked) -> Result<String, LookupRefusal> {
        let lookup = Lookup::parse(lookup).and_then(|lookup| {
            let problem = lookup.problem_of_plugins();
            problem.map_or(Ok(lookup), Err)
        });
        lookup.map_err(LookupRefusal::Bad).map(|lookup| {
            let none = if lookup == Lookup::Listings {
                "[]"
            } else {
                "null"
            };
            none.to_owned()
        })
    }
}

/// The item that visitors find at `address` of `site` at `moment`, or why there is none.
fn item_at<E, I: ContentIndex, K, P>(
    site: &TrialSite<'_, E, I, K, P>,
    address: &str,
    moment: Timestamp,
) -> Result<ContentId, String> {
    let none = || format!("visitors find no item at `{address}`, which `shows` names");
    let request = RequestPath::parse(address, site.site.base_address()).map_err(|_| none())?;
    let visitors = Visitors::new(site.index, moment);
    let resolution = visitors.resolve(&request).map_err(|error| unread(&error))?;
    match resolution {
        Resolution::Found {
            target:
                Paged {
                    target: Target::Item(id),
                    ..
                },
            ..
        } => Ok(id),
        _ => Err(none()),
    }
}

/// Why a step on a site that cannot be read has no result.
fn unread(error: &impl std::fmt::Display) -> String {
    format!("the site cannot be read: {error}")
}

impl<E, I, K, P> TrialSite<'_, E, I, K, P> {
    /// Whether `request` names one of its media files.
    fn has_media(&self, request: &RequestPath) -> bool {
        let asked = MediaPath::of(request).map(|path| path.to_string());
        let has = |asked: String| self.media.iter().any(|written| same_name(written, &asked));
        asked.is_some_and(has)
    }

    /// It, as a visitor sees it at `moment`, with everything counted in `metrics` and searches at `turn`.
    const fn view<'a, M, Q: Places>(
        &'a self,
        about: &'a AboutSite,
        (metrics, turn, moment): (&'a M, Turn<'a, Q>, Timestamp),
    ) -> SiteView<'a, I, K, P, M, Q> {
        SiteView {
            index: self.index,
            site: self.site,
            components: self.components,
            library: self.library,
            about,
            rendered: self.rendered,
            markup: self.markup,
            metrics,
            turn,
            moment,
            reader: Reader::Visitor,
            kept_out: self.kept_out,
            icon: self.icon,
        }
    }
}

/// A built package, checked as a server checks it, but for its list of files and signature, and
/// its module ready to run.
#[derive(Debug)]
pub struct TrialPackage<L, T = ()> {
    manifest: Manifest,
    module: L,
    starts: bool,
    templates: Option<Arc<T>>,
    assets: Assets,
    /// The child theme, if the code is that of its parent.
    child: Option<TrialChild>,
}

/// A child theme, whose tests run with its parent.
#[derive(Debug)]
struct TrialChild {
    /// What the two are as one theme.
    whole: Manifest,
    /// The two as one theme, but for its templates.
    theme: ResolvedTheme<()>,
}

impl<L, T> TrialPackage<L, T> {
    /// What the extension is; a child theme has everything that its parent brings.
    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        { self.child.as_ref() }.map_or(&self.manifest, |child| &child.whole)
    }

    /// The child theme and its parent, if it is one.
    #[must_use]
    pub fn child(&self) -> Option<&ResolvedTheme<()>> {
        self.child.as_ref().map(|child| &child.theme)
    }

    /// Whether its module exports `whispercms_start`.
    #[must_use]
    pub const fn starts(&self) -> bool {
        self.starts
    }
}

/// The result of one step of a test, and how it differs from what the step expects.
#[derive(Clone, Debug, PartialEq)]
pub struct StepReport {
    /// Its number: 0 for the start, then from 1.
    pub step: usize,
    /// What was sent; `None` for the start.
    pub sent: Option<Sent>,
    /// What came of it.
    pub result: StepResult,
    /// What differs from what it expects.
    pub differences: Vec<Difference>,
}

/// What came of one test.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialReport {
    /// The test's name.
    pub name: String,
    /// Its steps: the start first, for a module that has one.
    pub steps: Vec<StepReport>,
    /// The settings that are refused, for which it has no steps, as a server would not load the extension.
    pub refused_settings: Vec<RefusedSetting>,
    /// What differs from the settings that it expects to be refused, or from what its use of components must give.
    pub differences: Vec<Difference>,
}

impl TrialReport {
    /// Whether every step gave what it expects, and just those settings are refused that it expects to be.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.differences.is_empty() && self.steps.iter().all(|step| step.differences.is_empty())
    }
}

/// Reads and checks the built package at `folder` as a server would, without its list of files
/// and signature, and prepares its module.
///
/// # Errors
///
/// [`CheckError::NotFound`] when the manifest or the module is not there, and
/// [`CheckError::Refused`] with the problems of reading them, of the manifest, of the module, and of a
/// theme's templates and assets.
pub fn load<F, D, W, S, E>(
    ports: &TrialLoadPorts<'_, F, D, W, S, E>,
    folder: &Path,
) -> Result<TrialPackage<S::Module, E::Templates>, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    W: ModuleReader,
    S: Sandbox,
    E: TemplateEngine,
{
    let (manifest_path, module_path) = (
        folder.join(PackagePath::MANIFEST),
        folder.join(PackagePath::MODULE),
    );
    let read = |path: &Path, limit| {
        ports.files.read(path, limit).map_err(|error| match error {
            ReadError::NotFound => CheckError::NotFound,
            other => CheckError::Refused(Invalid::new(read_problems(path, other))),
        })
    };
    let text = read(&manifest_path, PackageLimits::MANIFEST)?;
    let module = read(&module_path, PackageLimits::MODULE)?;
    let manifest =
        parse_manifest(ports.documents, &manifest_path, &text).map_err(CheckError::Refused)?;
    let unchecked = Err(ModuleError::Invalid {
        offset: 0,
        reason: "it was not checked".to_owned(),
    });
    let shape = ports
        .modules
        .check(&[&module])
        .into_iter()
        .next()
        .unwrap_or(unchecked);
    let start = EntryPoint::Start.export();
    let starts = shape
        .as_ref()
        .is_ok_and(|shape| shape.exports.iter().any(|(name, _)| name == start));
    let wanted = Wanted::of(&manifest);
    let mut problems = module_problems(&module_path, shape, &wanted);
    problems.extend(incompatible(&manifest, &manifest_path));
    let others = u64::try_from(module.len()).unwrap_or(u64::MAX);
    let (contents, _, found) =
        read_presentation(ports.files, folder, others).map_err(CheckError::Refused)?;
    problems.extend(found);
    let compiled = compile_templates(ports.templates, Some(&manifest), &contents, folder);
    let templates = compiled.templates;
    problems.extend(compiled.problems);
    if !problems.is_empty() {
        return Err(CheckError::Refused(Invalid::new(problems)));
    }
    let module = ports.sandbox.prepare(&module).map_err(|error| {
        CheckError::Refused(Invalid::new(vec![failed_start(folder, &error.to_string())]))
    })?;
    Ok(TrialPackage {
        manifest,
        module,
        starts,
        templates: templates.map(Arc::new),
        assets: contents.list().map_or_default(|files| Assets::of(&files)),
        child: None,
    })
}

/// Reads and checks the built package of a child theme at `folder` as [`load`] does, and makes one theme of it and
/// `parent`, whose module is prepared.
///
/// # Errors
///
/// As [`load`], also for what does not fit.
pub fn load_child<F, D, W, S, E>(
    ports: &TrialLoadPorts<'_, F, D, W, S, E>,
    folder: &Path,
    parent: &Parts,
) -> Result<TrialPackage<S::Module, E::Templates>, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    W: ModuleReader,
    S: Sandbox,
    E: TemplateEngine,
{
    let reading = AuthorPorts {
        files: ports.files,
        documents: ports.documents,
        modules: ports.modules,
        templates: ports.templates,
    };
    let child = theme_parts(&reading, folder)?;
    let theme = inherit(ports.templates, &child, parent);
    let mut theme = theme.map_err(|unfit| CheckError::Refused(unfit.problems))?;
    let code = load(ports, &parent.folder)?;
    let whole = theme.manifest(child.manifest, &code.manifest);
    Ok(TrialPackage {
        templates: theme.templates.take(),
        assets: theme.assets.clone(),
        child: Some(TrialChild {
            whole,
            theme: theme.without_templates(),
        }),
        ..code
    })
}

/// Runs every test of `file` on `package`, each from fresh states, as a server with this one
/// extension and the test's grants would run it. It has no site, so no address is asked for, and a plugin that looks
/// for content finds none.
///
/// A test of components is shown by `markup`, and runs nothing.
///
/// Runs in the span `whisper.extension.test`.
pub fn run<S, T, M, X, N, C>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    markup: &impl ContentMarkup,
    package: &TrialPackage<S::Module, C>,
    file: &TestFile,
) -> Vec<TrialReport>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let of_site = |run: &Running<'_, T>, wanted: OfSite<'_>, _| match wanted {
        OfSite::Robots => {
            let nobody = CrawlerRules::default();
            robots::said(&package.manifest, run.access, &nobody)
        }
        OfSite::Get(_) | OfSite::Sitemap => StepResult::not_run(Outcome::NotCalled),
    };
    run_with(ports, markup, package, file, (of_site, |_, _| Ok(Empty)))
}

/// As [`run`], for a plugin that reads `site`.
pub fn run_plugin<S, T, M, X, N, C, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, C>,
    site: &TrialSite<'_, E, I, K, P>,
    file: &TestFile,
) -> Vec<TrialReport>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
{
    let of_site = |run: &Running<'_, T>, wanted: OfSite<'_>, moment| match wanted {
        OfSite::Get(_) => StepResult::not_run(Outcome::NotCalled),
        OfSite::Sitemap => {
            sitemap::decided(ports, invocable(package, run.access), site, run, moment)
        }
        OfSite::Robots => robots::said(&package.manifest, run.access, site.site.crawlers()),
    };
    let reads = |shows: Option<&str>, moment| {
        let shown = shows.map(|address| item_at(site, address, moment));
        Ok(Seen {
            site,
            metrics: ports.metrics,
            moment,
            shown: shown.transpose()?,
        })
    };
    run_with(ports, site.markup, package, file, (of_site, reads))
}

/// As [`run`], for a theme that shows `site`: each address is answered as a server answers it.
pub fn run_theme<S, T, M, X, N, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, E::Templates>,
    site: &TrialSite<'_, E, I, K, P>,
    file: &TestFile,
) -> Vec<TrialReport>
where
    S: Sandbox,
    S::Module: Clone,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
{
    let of_site = |run: &Running<'_, T>, wanted: OfSite<'_>, moment| match wanted {
        OfSite::Get(get) => {
            let site = &TrialSite {
                kept_out: run.trial.kept_out,
                ..*site
            };
            ask_with_proposals(ports, package, site, run, get, moment)
                .unwrap_or_else(|error| failed(&unread(&error)))
        }
        OfSite::Sitemap => {
            sitemap::decided(ports, invocable(package, run.access), site, run, moment)
        }
        OfSite::Robots => robots::said(&package.manifest, run.access, site.site.crawlers()),
    };
    let markup = site.markup;
    run_with(ports, markup, package, file, (of_site, |_, _| Ok(Empty)))
}

/// A step that could not run, for `reason`.
fn failed(reason: &str) -> StepResult {
    StepResult {
        fault: Some(reason.to_owned()),
        ..StepResult::not_run(Outcome::Fault)
    }
}

/// What a step wants to know of the site of its test.
#[derive(Clone, Copy)]
enum OfSite<'a> {
    /// What the theme answers.
    Get(&'a Get),
    /// What the extension decides about the sitemap.
    Sitemap,
    /// What robots.txt says because of it.
    Robots,
}

/// What one test runs with.
struct Running<'a, T> {
    trial: &'a Trial,
    access: &'a Access,
    /// All settings for the templates of a child theme, if it may read them.
    settings: Option<&'a Settings>,
    states: &'a T,
    began: Instant,
}

/// As [`ask`], with what became of the proposals of `get`. Where the host answers itself, it is
/// [`Outcome::NotCalled`], and no proposal applies.
fn ask_with_proposals<S, T, M, X, N, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, E::Templates>,
    site: &TrialSite<'_, E, I, K, P>,
    run: &Running<'_, T>,
    get: &Get,
    moment: Timestamp,
) -> Result<StepResult, AnswerError>
where
    S: Sandbox,
    S::Module: Clone,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
{
    let mut collected = Collected::default();
    for (at, (plugin, proposal)) in get.proposals.iter().enumerate() {
        collected.add((at, 0), plugin, vec![proposal.clone()]);
    }
    let answered = ask(ports, package, site, run, (get, moment), &mut collected)?;
    let result = answered.unwrap_or_else(|| {
        collected.settle(ports.proposing, "", &mut Made::Other);
        StepResult::not_run(Outcome::NotCalled)
    });
    let decisions: Vec<Decision> = collected.decided().map(|(_, _, one)| one).collect();
    Ok(StepResult {
        decisions,
        ..result
    })
}

/// What a visitor who asks with `query` finds, if `resolution` is the search page.
fn searched<I: ContentIndex, K: RenderedItems, P: ContentMarkup, M: Metrics, Q: Places>(
    view: &SiteView<'_, I, K, P, M, Q>,
    resolution: &Resolution,
    query: Option<&str>,
) -> Result<Option<Searching>, IndexError> {
    match resolution {
        Resolution::Found { target, .. } if target.target == Target::Search => {
            view.searched(query, target.page).map(Some)
        }
        _ => Ok(None),
    }
}

/// What a theme is told of `get`.
fn facts(get: &Get) -> RequestFacts {
    let (path, query) = get.parts();
    let headers = get.headers.iter();
    RequestFacts {
        method: RouteMethod::Get.as_str().to_owned(),
        path: path.to_owned(),
        query: query.map(str::to_owned),
        headers: headers
            .map(|(name, value)| (name.clone(), value.as_bytes().to_vec()))
            .collect(),
    }
}

/// What a visitor gets of `detour` without a page, for a `feed` or for a page: of a feed only the status.
fn detoured(detour: &Detour, feed: bool) -> Option<Answered> {
    match detour {
        Detour::Redirect { to, permanent } => {
            Some(moved(String::new(), to.as_str().to_owned(), *permanent))
        }
        Detour::Status(status) if feed => Some(Answered {
            status: status.get(),
            redirect: None,
            ..moved(String::new(), String::new(), false)
        }),
        Detour::Status(_) => None,
    }
}

/// What the theme in `package` answers to a request at a moment, or a plugin instead of it, with those
/// of `collected` that are accepted; `None` where the host answers itself.
fn ask<S, T, M, X, N, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, E::Templates>,
    site: &TrialSite<'_, E, I, K, P>,
    run: &Running<'_, T>,
    (get, moment): (&Get, Timestamp),
    collected: &mut Collected,
) -> Result<Option<StepResult>, AnswerError>
where
    S: Sandbox,
    S::Module: Clone,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
{
    let base = site.site.base_address();
    let (path, query) = get.parts();
    let runs = (package.module.clone(), run.access.clone());
    let manifest = &package.manifest;
    let templates = package.templates.clone();
    let theme = match package.child() {
        Some(child) => {
            let theme = ResolvedTheme {
                templates,
                ..child.clone().without_templates()
            };
            ActiveTheme::of_pair(manifest, runs, theme, run.settings, base)
        }
        None => ActiveTheme::of_parts(manifest, runs, templates, package.assets.clone(), base),
    };
    let (Some(theme), Ok(request)) = (theme, RequestPath::parse(path, base)) else {
        return Ok(None);
    };
    if site.has_media(&request) || theme.asset(&request).is_some() {
        return Ok(None);
    }
    let resolution = Visitors::new(site.index, moment)
        .with_files(site.site.discovery_files())
        .resolve(&request)?;
    let themes = Themes {
        sandbox: ports.sandbox,
        states: run.states,
        engine: site.engine,
        built_in: built_in(site, &theme, &resolution),
        active: Some(theme),
        began: run.began,
    };
    // One request after the other: no search ever waits.
    let places = Alone;
    let about = AboutSite::default();
    let view = site.view(&about, (ports.metrics, places.turn(), moment));
    let searched = searched(&view, &resolution, query)?;
    let wanted = match &resolution {
        Resolution::Found { target, .. } => match &searched {
            None => themes::Wanted::Page(Some(target)),
            Some(Searching::Page(page)) => themes::Wanted::Search(page),
            Some(_) => themes::Wanted::Page(None),
        },
        Resolution::Redirect { .. } | Resolution::File(_) => return Ok(None),
        Resolution::NotFound => {
            let routes = themes.active.as_ref().map(ActiveTheme::routes);
            match without_content(routes, &request) {
                Ok(wanted) => wanted,
                Err(_) => return Ok(None),
            }
        }
    };
    let feed = wanted.feed().is_some();
    let before = collected.before(ports.proposing.rules.as_ref(), feed);
    let detour = before.detour;
    if let Some(answer) = detour.as_ref().and_then(|one| detoured(one, feed)) {
        collected.settle(ports.proposing, path, &mut Made::Detour(None));
        return Ok(Some(StepResult {
            answer: Some(answer),
            ..StepResult::not_run(Outcome::NotCalled)
        }));
    }
    let instead = match detour {
        Some(Detour::Status(status)) => Some(status),
        _ => None,
    };
    let suggested = Suggested {
        instead,
        entries: &before.entries,
        widgets: &before.widgets,
        uncounted: false,
    };
    let watched = answer_watched(&themes, &view, &wanted, &facts(get), suggested)?;
    let route = watched.route.map_or_default(ToString::to_string);
    let mut settle = |mut made: Made<'_>| collected.settle(ports.proposing, path, &mut made);
    let answer = match watched.shown {
        Shown::Page(mut page) => {
            settle(Made::Page(&mut page));
            Some(sent(route, page, watched.template, base))
        }
        Shown::Redirect { to, permanent, .. } => {
            settle(Made::Detour(Some(&route)));
            Some(moved(route, to, permanent))
        }
        // A feed that the theme has no route for.
        Shown::BuiltIn { mut page, .. } => {
            settle(page.made());
            Some(sent(route, page, None, base))
        }
        // A test never takes a page that is not the theme's for its own.
        Shown::Failed { .. } | Shown::Unavailable { .. } => {
            settle(Made::Other);
            None
        }
    };
    // Besides one without a route, only an extension in quarantine is not run.
    let result = match &watched.invocation {
        None if answer.is_some() => StepResult::not_run(Outcome::NotCalled),
        invocation => result(invocation.as_ref()),
    };
    Ok(Some(StepResult { answer, ..result }))
}

/// The answer `page` of `route`, made of `template`, on the site at `base`.
fn sent(
    route: String,
    page: SitePage,
    template: Option<(Box<Chosen>, Value)>,
    base: &BaseAddress,
) -> Answered {
    let tried = template.as_ref().map_or_default(|(chosen, _)| {
        let names = chosen.tried.iter();
        names.map(ToString::to_string).collect()
    });
    Answered {
        route,
        status: page.status,
        headers: joined(page.sent_headers()),
        built_in: template.is_none(),
        theme: { template.as_ref() }.map(|(chosen, _)| chosen.theme.to_string()),
        template: template.map(|(chosen, context)| (chosen.template.to_string(), context)),
        tried,
        entries: page.feed.as_ref().map(|feed| feed.addresses(base)),
        page: Some(page.html),
        redirect: None,
    }
}

/// The built-in pages, if `resolution` is a feed that `theme` has no route for.
fn built_in<E: TemplateEngine, I, K, P, L>(
    site: &TrialSite<'_, E, I, K, P>,
    theme: &ActiveTheme<L, E::Templates>,
    resolution: &Resolution,
) -> Option<BuiltInPages<E::Templates>> {
    let Resolution::Found { target, .. } = resolution else {
        return None;
    };
    let Target::Feed(feed) = &target.target else {
        return None;
    };
    let kind = PageKind::Feed(feed.format);
    let none = theme.routes().choose(&kind).is_none();
    none.then(|| BuiltInPages::compile(&site.engine, site.built_in))?
}

/// The answer that sends a visitor on to `to`, as `route` of the theme says, or a plugin when that is
/// empty.
const fn moved(route: String, to: String, permanent: bool) -> Answered {
    Answered {
        route,
        status: if permanent { 301 } else { 302 },
        headers: BTreeMap::new(),
        template: None,
        theme: None,
        tried: Vec::new(),
        page: None,
        redirect: Some(to),
        built_in: false,
        entries: None,
    }
}

/// `headers` by their names, those with the same name joined as HTTP joins them.
fn joined<'a>(headers: impl Iterator<Item = (&'static str, &'a str)>) -> BTreeMap<String, String> {
    headers.fold(BTreeMap::new(), |mut all, (name, value)| {
        all.entry(name.to_owned())
            .and_modify(|before: &mut String| {
                before.push_str(", ");
                before.push_str(value);
            })
            .or_insert_with(|| value.to_owned());
        all
    })
}

/// As [`run`], where `of_site` says what a step wants to know of the site at the moment of the test, and
/// `reads` gives what a plugin reads then,
/// while the page shows the item at an address, or says why it cannot.
fn run_with<S, T, M, X, N, C, R: Reading>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    markup: &impl ContentMarkup,
    package: &TrialPackage<S::Module, C>,
    file: &TestFile,
    (of_site, reads): (
        impl Fn(&Running<'_, T>, OfSite<'_>, Timestamp) -> StepResult,
        impl Fn(Option<&str>, Timestamp) -> Result<R, String>,
    ),
) -> Vec<TrialReport>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let span = tracing::info_span!(
        "whisper.extension.test",
        extension = %package.manifest().id(),
        tests = file.tests.len(),
        failed = tracing::field::Empty,
    );
    span.in_scope(|| {
        let reports: Vec<TrialReport> = file
            .tests
            .iter()
            .map(|trial| match &trial.component {
                Some(test) => TrialReport {
                    name: trial.name.clone(),
                    steps: Vec::new(),
                    refused_settings: Vec::new(),
                    differences: component::compared(markup, package.manifest(), test),
                },
                None => run_one(ports, package, trial, (&of_site, &reads)),
            })
            .collect();
        let failed = reports.iter().filter(|report| !report.passed()).count();
        span.record("failed", failed);
        reports
    })
}

/// What the code in `package` may use in `trial`, whose `settings` are those of all of it, on a site at `base`,
/// unless something that it needs is not granted.
fn access<L, T>(
    package: &TrialPackage<L, T>,
    trial: &Trial,
    settings: &Settings,
    base: &BaseAddress,
) -> Option<Access> {
    let manifest = &package.manifest;
    let granted = trial.granted(&manifest.capabilities);
    let access = Access::decide(&manifest.capabilities, &granted).ok()?;
    let sources = trial.scripts.as_ref().unwrap_or(&manifest.scripts);
    let services = services::grants(manifest);
    let access = access.with_scripts(sources).with_services(services);
    let settings = match package.child() {
        None => Some(settings.clone()),
        // The code of a parent knows nothing of the settings of a child.
        Some(theme) => {
            let values = trial.settings.values.over(&theme.defaults);
            Settings::new(&manifest.settings, &values, base, Library::NONE).ok()
        }
    };
    Some(match settings.filter(|_| !manifest.settings.is_empty()) {
        None => access,
        Some(settings) => access.with_settings(Arc::new(settings)),
    })
}

/// Whether the templates in `package` may read settings in `trial`.
fn may_read_settings<L, T>(package: &TrialPackage<L, T>, trial: &Trial) -> bool {
    let granted = trial.granted(&package.manifest().capabilities);
    granted.contains(&Capability::ReadSettings)
}

/// Runs `trial` with what is `given`: what says what a step wants to know of the site, and what gives what
/// a plugin reads.
fn run_one<S, T, M, X, N, C, R: Reading>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, C>,
    trial: &Trial,
    given: (
        impl Fn(&Running<'_, T>, OfSite<'_>, Timestamp) -> StepResult,
        impl Fn(Option<&str>, Timestamp) -> Result<R, String>,
    ),
) -> TrialReport
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let nothing = FileValues::default();
    let child = package.child().map_or(&nothing, |theme| &theme.defaults);
    let declared = &package.manifest().settings;
    match trial.settle((declared, child), &ports.proposing.base) {
        Ok(settings) => run_steps(ports, package, trial, &settings, given),
        Err(Unsettled {
            refused,
            differences,
        }) => TrialReport {
            name: trial.name.clone(),
            steps: Vec::new(),
            refused_settings: refused,
            differences,
        },
    }
}

/// Runs the start and the steps of `trial` for the extension with `settings`.
fn run_steps<S, T, M, X, N, C, R: Reading>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    package: &TrialPackage<S::Module, C>,
    trial: &Trial,
    settings: &Settings,
    (of_site, reads): (
        impl Fn(&Running<'_, T>, OfSite<'_>, Timestamp) -> StepResult,
        impl Fn(Option<&str>, Timestamp) -> Result<R, String>,
    ),
) -> TrialReport
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let manifest = &package.manifest;
    let states = (ports.states)();
    let invoke = InvokePorts {
        sandbox: ports.sandbox,
        states: &states,
        metrics: ports.metrics,
    };
    // A required capability that is not granted, and a failing start, leave the plugin out.
    let access = access(package, trial, settings, &ports.proposing.base);
    let settings = may_read_settings(package, trial).then_some(settings);
    let start = started(ports.sandbox, &package.module, access.as_ref());
    let loaded = access.filter(|_| start.outcome == Outcome::Completed);
    let start_report = start_report(package.starts, trial, &start);
    let began = Instant::now();
    let moment = trial.moment.unwrap_or(Timestamp::UNIX_EPOCH);
    let run = |(access, reading): (&Access, &R), step: &Step, call: &Call, inputs: &Inputs| {
        let extension = invocable(package, access);
        let played = Played::new(manifest, access, trial, &step.services);
        let sent = (call, inputs, began.elapsed());
        send(
            &invoke,
            ports.proposing,
            &extension,
            sent,
            (reading, played),
        )
    };
    let running = |access| Running {
        trial,
        access,
        settings,
        states: &states,
        began,
    };
    let reported = |number: usize, step: &Step, reading: &R| {
        let result = match (&loaded, &step.sent) {
            // Of a plugin that is not loaded, a server has no endpoints.
            (None, Sent::Endpoint(_)) => Refused::nothing(Outcome::NotLoaded, 404).into_result(),
            (None, _) => StepResult::not_run(Outcome::NotLoaded),
            (Some(access), Sent::Get(get)) => of_site(&running(access), OfSite::Get(get), moment),
            (Some(access), Sent::Sitemap) => of_site(&running(access), OfSite::Sitemap, moment),
            (Some(access), Sent::Robots) => of_site(&running(access), OfSite::Robots, moment),
            (Some(access), Sent::Endpoint(sent)) => {
                let extension = invocable(package, access);
                let asking = Asking {
                    sent,
                    secrets: &trial.secrets,
                    moment,
                    now: began.elapsed(),
                };
                let played = Played::new(manifest, access, trial, &step.services);
                let given = (reading, played);
                request::ask(&invoke, ports.proposing, &extension, &asking, given)
            }
            (Some(_), Sent::Event(inputs)) if !manifest.events.contains(&inputs.name()) => {
                StepResult::not_run(Outcome::NotSubscribed)
            }
            (Some(access), Sent::PluginEvent { event, during })
                if !manifest.listens.contains_key(event.name())
                    || during.of_a_request()
                        && !access.granted().contains(&Capability::ObserveRequests) =>
            {
                StepResult::not_run(Outcome::NotSubscribed)
            }
            (Some(access), Sent::Event(inputs)) => {
                let (work, time) = share(inputs.name());
                let call = Call::event(inputs.event(), work, time);
                run((access, reading), step, &call, inputs)
            }
            (Some(access), Sent::PluginEvent { event, during }) => {
                let call = plugin_event(event, *during);
                run((access, reading), step, &call, &Inputs::defaults(*during))
            }
        };
        StepReport {
            step: number,
            sent: Some(step.sent.clone()),
            differences: step.compare(&result),
            result,
        }
    };
    let steps = (1..).zip(&trial.steps).map(|(number, step)| {
        reads(step.shows.as_deref(), moment).map_or_else(
            |reason| without_page(number, step, reason),
            |reading| reported(number, step, &reading),
        )
    });
    TrialReport {
        name: trial.name.clone(),
        steps: start_report.into_iter().chain(steps).collect(),
        refused_settings: Vec::new(),
        differences: Vec::new(),
    }
}

/// The report on `step`, the one with `number`, whose page visitors do not find for `reason`: it never holds.
fn without_page(number: usize, step: &Step, reason: String) -> StepReport {
    StepReport {
        step: number,
        sent: Some(step.sent.clone()),
        result: failed(&reason),
        differences: vec![Difference {
            field: "shows".to_owned(),
            expected: "an item that visitors find".to_owned(),
            found: reason,
        }],
    }
}

/// The extension in `package`, with `access`.
const fn invocable<'a, L, T>(
    package: &'a TrialPackage<L, T>,
    access: &'a Access,
) -> Invocable<'a, L> {
    Invocable {
        manifest: &package.manifest,
        module: &package.module,
        access,
    }
}

/// What the start of `module` gives, if it is loaded with `access`.
fn started<S: Sandbox>(sandbox: &S, module: &S::Module, access: Option<&Access>) -> StepResult {
    access.map_or_else(
        || StepResult::not_run(Outcome::NotLoaded),
        |access| {
            let start = Call::start(&InvocationLimits::STANDARD);
            let ran = sandbox.run(module, &start, access, &mut NoSurroundings);
            result(Some(&ran))
        },
    )
}

/// The call that tells of `event`, with all that an emitter that did nothing `during` an event leaves to its only
/// subscriber.
fn plugin_event(event: &PluginEvent, during: EventName) -> Call {
    let left = share(during);
    let part = RequestBudget::parts(left, 1, &InvocationLimits::STANDARD);
    let (work, time) = part.unwrap_or(left);
    Call::plugin_event(event.clone(), during, work, time)
}

/// The report on the `start` of a module that `starts`, or that the test expects one that is not there.
fn start_report(starts: bool, trial: &Trial, start: &StepResult) -> Option<StepReport> {
    (starts || trial.start.is_some()).then(|| {
        let differences = match (&trial.start, starts) {
            (Some(expected), true) => expected.compare(start),
            (Some(_), false) => vec![Difference {
                field: "start".to_owned(),
                expected: "a module that exports `whispercms_start`".to_owned(),
                found: "a module without it".to_owned(),
            }],
            (None, _) => Vec::new(),
        };
        StepReport {
            step: 0,
            sent: None,
            result: start.clone(),
            differences,
        }
    })
}

/// What `extension` makes of `call`, during the host's event of `inputs`, at `now`, when it reads `reading`, with the
/// services that are `played`.
fn send<S, T, M, X, N>(
    invoke: &InvokePorts<'_, S, T, M>,
    proposing: &Proposing<X, N>,
    extension: &Invocable<'_, S::Module>,
    (call, inputs, now): (&Call, &Inputs, Duration),
    (reading, mut played): (&impl Reading, Played<T::Shared<Script>>),
) -> StepResult
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
{
    let (sources, made) = (extension.access.scripts(), inputs.page_is_made());
    let mut collector = Collector::new(
        proposing,
        sources,
        inputs.path(),
        (made, 0),
        extension.manifest,
    );
    let origin = Origin::first(inputs.name().of_a_request());
    let handled = Handled {
        call,
        message: &[],
        outcome: None,
        origin,
        // Before the content is resolved, nothing is found yet.
        reading: (reading, inputs.name() != EventName::RequestReceived),
        now,
    };
    let done = |_: &_| Ok(());
    let (judged, ran, calls) = played.handle(invoke, extension, &handled, &mut collector, done);
    let (taken, emitted) = collector.into_taken();
    // What failed proposes nothing, and nobody is told of its events.
    let (proposals, emitted) = match judged {
        Judged::Done(()) => (taken, emitted),
        _ => (Vec::new(), Vec::new()),
    };
    let found = StepResult {
        proposals,
        emitted,
        ..result(ran.as_ref())
    };
    let calls = (calls, origin, now);
    played.conclude(invoke, proposing, extension, calls, found)
}

/// The work and time of a handler of `event`: a request's share for the one plugin of a server,
/// and the limits of an invocation for the system's events.
fn share(event: EventName) -> (u64, Duration) {
    let limits = InvocationLimits::STANDARD;
    if event.of_a_request() {
        RequestBudget::STANDARD.share(1, &limits)
    } else {
        (limits.work, limits.time)
    }
}

/// What `invocation` shows a test. Only an extension in quarantine is not run.
fn result(invocation: Option<&Invocation>) -> StepResult {
    let Some(invocation) = invocation else {
        return StepResult::not_run(Outcome::Quarantined);
    };
    let fault = match &invocation.ending {
        Ending::Fault { reason } | Ending::BadAnswer { reason } => Some(reason.clone()),
        _ => None,
    };
    StepResult {
        outcome: Outcome::of(&invocation.ending),
        fault,
        lines: invocation
            .lines
            .iter()
            .map(|line| Line {
                level: level(line.level),
                text: line.text.clone(),
            })
            .collect(),
        lines_left_out: invocation.lines_left_out,
        denied: invocation.denied.clone(),
        out_of_phase: invocation.out_of_phase.clone(),
        proposals: Vec::new(),
        refused: invocation.refused.clone(),
        emitted: Vec::new(),
        not_emitted: invocation.not_emitted.clone(),
        refused_calls: invocation.not_called.clone(),
        calls: Vec::new(),
        decisions: Vec::new(),
        work: invocation.work,
        answer: None,
        reply: None,
        sitemap: None,
        robots: None,
    }
}

const fn level(level: LineLevel) -> Level {
    match level {
        LineLevel::Debug => Level::Debug,
        LineLevel::Info => Level::Info,
        LineLevel::Warning => Level::Warning,
        LineLevel::Error => Level::Error,
    }
}
