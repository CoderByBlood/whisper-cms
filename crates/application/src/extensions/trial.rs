//! Testing a plugin as a server runs it: the same checks, grants, start, budgets, quarantine, and
//! invocations, with one plugin and the grants that each test chooses
//! (specs/024-extension-sdk research R12).

use std::path::Path;
use std::time::{Duration, Instant};

use domain::extension::trial::{Difference, Level, Line, Outcome, StepResult, TestFile, Trial};
use domain::extension::{
    Access, Ending, EntryPoint, EventName, InvocationLimits, Manifest, PackageLimits, PackagePath,
    RequestBudget,
};

use super::build::incompatible;
use super::check::{module_problems, parse_manifest};
use super::invoke::{Unsealed, invoke_unsealed};
use super::load::failed_start;
use super::requests::Wanted;
use super::{
    Call, CheckError, ExtensionStates, Invocation, InvokePorts, LineLevel, ModuleError,
    ModuleReader, PackageFiles, Sandbox,
};
use crate::configuration::load::read_problems;
use crate::configuration::{ConfigurationFiles, Invalid, ReadError};
use crate::telemetry::Metrics;

/// What loading a package for its tests needs.
#[derive(Debug)]
pub struct TrialLoadPorts<'a, F, D, W, S> {
    /// Reads the package's files.
    pub files: &'a F,
    /// Parses its manifest.
    pub documents: &'a D,
    /// Checks its module.
    pub modules: &'a W,
    /// Prepares the module to run.
    pub sandbox: &'a S,
}

/// What running tests needs.
#[derive(Debug)]
pub struct TrialPorts<'a, S, T, M> {
    /// Runs the plugin.
    pub sandbox: &'a S,
    /// Makes the fresh states that each test starts from.
    pub states: fn() -> T,
    /// Where invocations are counted, as on a server.
    pub metrics: &'a M,
}

/// A built package, checked as a server checks it, but for its list of files and signature, and
/// its module ready to run.
#[derive(Debug)]
pub struct TrialPackage<L> {
    manifest: Manifest,
    module: L,
    starts: bool,
}

impl<L> TrialPackage<L> {
    /// What the plugin is.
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReport {
    /// Its number: 0 for the start, then from 1.
    pub step: usize,
    /// The event sent; `None` for the start.
    pub send: Option<EventName>,
    /// What came of it.
    pub result: StepResult,
    /// What differs from what it expects.
    pub differences: Vec<Difference>,
}

/// What came of one test.
#[derive(Clone, Debug, PartialEq, Eq)]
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
/// [`CheckError::Refused`] with the problems of reading them, of the manifest, and of the module.
pub fn load<F, D, W, S>(
    ports: &TrialLoadPorts<'_, F, D, W, S>,
    folder: &Path,
) -> Result<TrialPackage<S::Module>, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    W: ModuleReader,
    S: Sandbox,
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
        requests: Some(manifest.capabilities.clone()),
        events: Some(manifest.events.iter().copied().collect()),
    };
    let mut problems = module_problems(&module_path, shape, &wanted);
    problems.extend(incompatible(&manifest, &manifest_path));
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
    })
}

/// Runs every test of `file` on `package`, each from fresh states, as a server with this one
/// plugin and the test's grants would run it.
///
/// Runs in the span `whisper.extension.test`.
pub fn run<S, T, M>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module>,
    file: &TestFile,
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
            .map(|trial| run_one(ports, package, trial))
            .collect();
        let failed = reports.iter().filter(|report| !report.passed()).count();
        span.record("failed", failed);
        reports
    })
}

/// Runs `trial`.
fn run_one<S, T, M>(
    ports: &TrialPorts<'_, S, T, M>,
    package: &TrialPackage<S::Module>,
    trial: &Trial,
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
            result(
                &ports
                    .sandbox
                    .run(&package.module, &Call::start(&limits), access),
            )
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
            send: None,
            result: start.clone(),
            differences,
        }
    });
    let began = Instant::now();
    let steps = trial.steps.iter().enumerate().map(|(index, step)| {
        let name = step.inputs.name();
        let result = match &loaded {
            None => StepResult::not_run(Outcome::NotLoaded),
            Some(_) if !manifest.events.contains(&name) => {
                StepResult::not_run(Outcome::NotSubscribed)
            }
            Some(access) => {
                let (work, time) = share(name);
                let call = Call::event(step.inputs.event(), work, time);
                let extension = Unsealed {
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
            send: Some(name),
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
        Ending::Fault { reason } => Some(reason.clone()),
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
