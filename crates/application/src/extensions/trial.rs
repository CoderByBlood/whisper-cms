//! Testing an extension as a server runs it: the same checks, grants, start, budgets, quarantine, and
//! invocations, with one extension and the grants that each test chooses
//! (specs/024-extension-sdk research R12). A theme answers for a site that the test file names, through
//! the use case of the server (specs/025-theme-runtime research R16).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use domain::address::{RequestPath, Resolution};
use domain::configuration::SiteConfiguration;
use domain::extension::trial::{
    Answered, Difference, Get, Level, Line, Outcome, Sent, StepResult, TestFile, Trial,
};
use domain::extension::{
    Access, Ending, EntryPoint, EventName, InvocationLimits, Manifest, PackageLimits, PackagePath,
    RequestBudget,
};
use domain::media::{MediaPath, same_name};
use domain::theme::{Assets, RouteMethod};
use jiff::Timestamp;

use super::build::incompatible;
use super::check::{module_problems, parse_manifest};
use super::contents::read_presentation;
use super::invoke::invoke_unsealed;
use super::load::failed_start;
use super::requests::Wanted;
use super::templates::compile_templates;
use super::{
    Call, CheckError, ExtensionStates, Invocable, Invocation, InvokePorts, LineLevel, ModuleError,
    ModuleReader, NoSurroundings, PackageFiles, RequestFacts, Sandbox,
};
use crate::configuration::load::read_problems;
use crate::configuration::{ConfigurationFiles, Invalid, ReadError};
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::serving::{AnswerError, RenderedItems, SiteView, without_content};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{self, ActiveTheme, Shown, Themes, answer_watched};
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
pub struct TrialPorts<'a, S, T, M> {
    /// Runs the extension.
    pub sandbox: &'a S,
    /// Makes the fresh states that each test starts from.
    pub states: fn() -> T,
    /// Where invocations are counted, as on a server.
    pub metrics: &'a M,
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
    /// Keeps what was rendered.
    pub rendered: &'a K,
    /// Reads the bodies of its items.
    pub markup: &'a P,
    /// Its media files, each by its path, such as `media/logo.png`.
    pub media: &'a BTreeSet<String>,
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
}

impl<L, T> TrialPackage<L, T> {
    /// What the extension is.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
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
}

impl TrialReport {
    /// Whether every step gave what it expects.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.steps.iter().all(|step| step.differences.is_empty())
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
    let wanted = Wanted {
        kind: Some(manifest.kind),
        requests: Some(manifest.capabilities.clone()),
        events: Some(manifest.events.iter().copied().collect()),
    };
    let mut problems = module_problems(&module_path, shape, &wanted);
    problems.extend(incompatible(&manifest, &manifest_path));
    let others = u64::try_from(module.len()).unwrap_or(u64::MAX);
    let (contents, _, found) =
        read_presentation(ports.files, folder, others).map_err(CheckError::Refused)?;
    problems.extend(found);
    let (templates, found) = compile_templates(ports.templates, Some(&manifest), &contents, folder);
    problems.extend(found);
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
    })
}

/// Runs every test of `file` on `package`, each from fresh states, as a server with this one
/// extension and the test's grants would run it. It has no site, so no address is asked for.
///
/// Runs in the span `whisper.extension.test`.
pub fn run<S, T, M, C>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module, C>,
    file: &TestFile,
) -> Vec<TrialReport>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    run_with(ports, package, file, |_, _, _| {
        StepResult::not_run(Outcome::NotCalled)
    })
}

/// As [`run`], for a theme that shows `site`: each address is answered as a server answers it.
pub fn run_theme<S, T, M, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module, E::Templates>,
    site: &TrialSite<'_, E, I, K, P>,
    file: &TestFile,
) -> Vec<TrialReport>
where
    S: Sandbox,
    S::Module: Clone,
    T: ExtensionStates,
    M: Metrics,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
{
    run_with(ports, package, file, |run, get, moment| {
        ask(ports, package, site, run, get, moment)
            .unwrap_or_else(|error| failed(&format!("the site cannot be read: {error}")))
    })
}

/// A step that could not run, for `reason`.
fn failed(reason: &str) -> StepResult {
    StepResult {
        fault: Some(reason.to_owned()),
        ..StepResult::not_run(Outcome::Fault)
    }
}

/// What one test runs with.
struct Running<'a, T> {
    access: &'a Access,
    states: &'a T,
    began: Instant,
}

/// What the theme in `package` answers to `get` at `moment`, or [`Outcome::NotCalled`] where the host
/// answers itself.
fn ask<S, T, M, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M>,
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
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
{
    let own = || Ok(StepResult::not_run(Outcome::NotCalled));
    let base = site.site.base_address();
    let (path, query) = get.parts();
    let runs = (package.module.clone(), run.access.clone());
    let templates = package.templates.clone();
    let theme = ActiveTheme::of_parts(
        &package.manifest,
        runs,
        templates,
        package.assets.clone(),
        base,
    );
    let (Some(theme), Ok(request)) = (theme, RequestPath::parse(path, base)) else {
        return own();
    };
    let media = MediaPath::of(&request).map(|path| path.to_string());
    let has = |asked: &String| site.media.iter().any(|written| same_name(written, asked));
    if media.as_ref().is_some_and(has) || theme.asset(&request).is_some() {
        return own();
    }
    let themes = Themes {
        sandbox: ports.sandbox,
        states: run.states,
        engine: site.engine,
        active: Some(theme),
        built_in: None,
        began: run.began,
    };
    let resolution = Visitors::new(site.index, moment).resolve(&request)?;
    let wanted = match &resolution {
        Resolution::Found { target, .. } => themes::Wanted::Page(Some(target)),
        Resolution::Redirect { .. } => return own(),
        Resolution::NotFound => {
            let routes = themes.active.as_ref().map(ActiveTheme::routes);
            match without_content(routes, &request) {
                Ok(wanted) => wanted,
                Err(_) => return own(),
            }
        }
    };
    let headers = get.headers.iter();
    let asked = RequestFacts {
        method: RouteMethod::Get.as_str().to_owned(),
        path: path.to_owned(),
        query: query.map(str::to_owned),
        headers: headers
            .map(|(name, value)| (name.clone(), value.as_bytes().to_vec()))
            .collect(),
    };
    let view = SiteView {
        index: site.index,
        site: site.site,
        rendered: site.rendered,
        markup: site.markup,
        metrics: ports.metrics,
        moment,
    };
    let watched = answer_watched(&themes, &view, &wanted, &asked)?;
    let route = watched.route.map(ToString::to_string);
    let answer = match watched.shown {
        Shown::Page(page) => Some(Answered {
            route: route.unwrap_or_default(),
            status: page.status,
            headers: joined(page.sent_headers()),
            template: watched
                .template
                .map(|(name, context)| (name.to_string(), context)),
            page: Some(page.html),
            redirect: None,
        }),
        Shown::Redirect { to, permanent } => Some(Answered {
            route: route.unwrap_or_default(),
            status: if permanent { 301 } else { 302 },
            headers: BTreeMap::new(),
            template: None,
            page: None,
            redirect: Some(to),
        }),
        // A test never takes a page that is not the theme's for its own.
        Shown::BuiltIn { .. } | Shown::Failed { .. } | Shown::Unavailable { .. } => None,
    };
    // Only an extension in quarantine is not run.
    Ok(watched.invocation.map_or_else(
        || StepResult::not_run(Outcome::Quarantined),
        |invocation| StepResult {
            answer,
            ..result(&invocation)
        },
    ))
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

/// As [`run`], where `get` answers an address at the moment of the test.
fn run_with<S, T, M, C>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module, C>,
    file: &TestFile,
    get: impl Fn(&Running<'_, T>, &Get, Timestamp) -> StepResult,
) -> Vec<TrialReport>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    let span = tracing::info_span!(
        "whisper.extension.test",
        extension = %package.manifest.id(),
        tests = file.tests.len(),
        failed = tracing::field::Empty,
    );
    span.in_scope(|| {
        let reports: Vec<TrialReport> = file
            .tests
            .iter()
            .map(|trial| run_one(ports, package, trial, &get))
            .collect();
        let failed = reports.iter().filter(|report| !report.passed()).count();
        span.record("failed", failed);
        reports
    })
}

/// Runs `trial`, whose addresses `get` answers.
fn run_one<S, T, M, C>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module, C>,
    trial: &Trial,
    get: impl Fn(&Running<'_, T>, &Get, Timestamp) -> StepResult,
) -> TrialReport
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    let manifest = &package.manifest;
    let states = (ports.states)();
    let invoke = InvokePorts {
        sandbox: ports.sandbox,
        states: &states,
        metrics: ports.metrics,
    };
    let granted = trial.granted(&manifest.capabilities);
    // A required capability that is not granted, and a failing start, leave the plugin out.
    let access = Access::decide(&manifest.capabilities, &granted).ok();
    let start = access.as_ref().map_or_else(
        || StepResult::not_run(Outcome::NotLoaded),
        |access| {
            let limits = InvocationLimits::STANDARD;
            result(&ports.sandbox.run(
                &package.module,
                &Call::start(&limits),
                access,
                &mut NoSurroundings,
            ))
        },
    );
    let loaded = access.filter(|_| start.outcome == Outcome::Completed);
    let start_report = (package.starts || trial.start.is_some()).then(|| {
        let differences = match (&trial.start, package.starts) {
            (Some(expected), true) => expected.compare(&start),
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
    });
    let began = Instant::now();
    let steps = trial.steps.iter().enumerate().map(|(index, step)| {
        let result = match (&loaded, &step.sent) {
            (None, _) => StepResult::not_run(Outcome::NotLoaded),
            (Some(access), Sent::Get(address)) => {
                let running = Running {
                    access,
                    states: &states,
                    began,
                };
                let moment = trial.moment.unwrap_or(Timestamp::UNIX_EPOCH);
                get(&running, address, moment)
            }
            (Some(_), Sent::Event(inputs)) if !manifest.events.contains(&inputs.name()) => {
                StepResult::not_run(Outcome::NotSubscribed)
            }
            (Some(access), Sent::Event(inputs)) => {
                let (work, time) = share(inputs.name());
                let call = Call::event(inputs.event(), work, time);
                let extension = Invocable {
                    manifest,
                    module: &package.module,
                    access,
                };
                let (_, invocation) = invoke_unsealed(&invoke, &extension, &call, began.elapsed());
                // Only an extension in quarantine is not run.
                invocation.map_or_else(
                    || StepResult::not_run(Outcome::Quarantined),
                    |one| result(&one),
                )
            }
        };
        StepReport {
            step: index + 1,
            sent: Some(step.sent.clone()),
            differences: step.expect.compare(&result),
            result,
        }
    });
    TrialReport {
        name: trial.name.clone(),
        steps: start_report.into_iter().chain(steps).collect(),
    }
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

/// What `invocation` shows a test.
fn result(invocation: &Invocation) -> StepResult {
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
        work: invocation.work,
        answer: None,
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
