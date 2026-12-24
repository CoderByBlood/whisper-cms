//! Loading the installed extensions when a server starts: each is checked, gets what the site
//! grants it, is prepared, and is tried once (specs/021-extension-sandbox-host research R11).

use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use domain::configuration::Fingerprint;
use domain::extension::{
    Access, EXTENSIONS_DIRECTORY, Ending, EntryPoint, ExtensionKind, InvocationLimits,
    ModuleLimits, Need, PackagePath, PluginOrder,
};
use domain::policy::{ExtensionId, PolicySet};

use super::contents::at;
use super::installed::{Candidate, each_portion};
use super::invoke::{Told, count};
use super::matching::settle;
use super::review::not_granted;
use super::{
    Call, CheckError, CheckPorts, CheckedPackage, ExtensionState, Invocation, ModuleReader,
    NoSurroundings, PackageFiles, RefusedPackage, Sandbox,
};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{ConfigurationFiles, Invalid, Problem, ProblemCode};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;

/// What loading extensions needs.
#[derive(Debug)]
pub struct LoadPorts<'a, F, D, V, W, M, T, S> {
    /// What checking them needs.
    pub check: CheckPorts<'a, F, D, V, W, M, T>,
    /// Prepares and tries them.
    pub sandbox: &'a S,
}

/// An extension that may be invoked: `L` is its module as the sandbox prepared it, and `T` the
/// compiled templates of a theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtension<L, T = ()> {
    /// The package, which passed every check.
    pub package: CheckedPackage,
    /// What it may use.
    pub access: Access,
    /// The module of the package.
    pub module: L,
    /// The compiled templates of a theme that has them.
    pub templates: Option<T>,
}

impl<L, T> LoadedExtension<L, T> {
    /// The extension's name.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        self.package.manifest().id()
    }
}

/// What a server made of the installed packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtensions<L, T = ()> {
    /// Those that may be invoked, in the order of their names.
    pub loaded: Vec<LoadedExtension<L, T>>,
    /// The themes that passed every check and do not show the site, in the order of their names. They
    /// are not prepared, tried, or kept in memory.
    pub installed: Vec<CheckedPackage>,
    /// Those that are not loaded, in the order of their folders, after anything that is no package.
    pub refused: Vec<RefusedPackage>,
    /// The order in which their handlers run.
    pub order: PluginOrder,
}

impl<L, T> Default for LoadedExtensions<L, T> {
    fn default() -> Self {
        Self {
            loaded: Vec::new(),
            installed: Vec::new(),
            refused: Vec::new(),
            order: PluginOrder::default(),
        }
    }
}

impl<L, T> LoadedExtensions<L, T> {
    /// These extensions without their compiled templates, for what does not show pages.
    #[must_use]
    pub fn without_templates(self) -> LoadedExtensions<L> {
        LoadedExtensions {
            loaded: self
                .loaded
                .into_iter()
                .map(|one| LoadedExtension {
                    package: one.package,
                    access: one.access,
                    module: one.module,
                    templates: None,
                })
                .collect(),
            installed: self.installed,
            refused: self.refused,
            order: self.order,
        }
    }

    /// Identifies which packages are loaded with which capabilities, which are refused for what
    /// reason, who subscribes to which events, and which endpoints
    /// are registered.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        let loaded = self.loaded.iter().map(|one| {
            let granted = names(&one.access, " ");
            format!("{} {} {granted}\n", one.id(), one.package.fingerprint())
        });
        let refused = self
            .refused
            .iter()
            .map(|package| format!("{} refused {}\n", package.place, package.reason));
        let mut text: String = loaded.chain(refused).collect();
        text.push_str(&super::subscriptions(self).text());
        text.push_str(&super::endpoint_table(self).text());
        Fingerprint::of(text.as_bytes())
    }
}

/// Loads every package below `top`, the site's folder `extensions`: checks it as
/// [`super::check_package`] does, decides by `policy` what it may use, prepares its module, and
/// runs its entry point `start` once, if it has one. The module is the very bytes that were checked.
///
/// A package that does not pass one of these steps is refused with the reason, and nothing more is
/// done with it. Never fails because of a package. Several are tried at a time.
///
/// Of the themes, only `theme`, the one that shows the site, is prepared and tried
/// (specs/025-theme-runtime research R14). Handlers will run in the `order` of the site.
#[must_use]
pub fn load_installed<F, D, V, W, M, T, S>(
    ports: &LoadPorts<'_, F, D, V, W, M, T, S>,
    top: &Path,
    policy: &PolicySet,
    (theme, order): (Option<&ExtensionId>, &PluginOrder),
) -> LoadedExtensions<S::Module, T::Templates>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
    S: Sandbox,
{
    let metrics = ports.check.metrics;
    let mut found = LoadedExtensions {
        order: order.clone(),
        ..LoadedExtensions::default()
    };
    found.refused = each_portion(&ports.check, top, Some(policy), |candidates| {
        let tried = in_parallel(candidates, |candidate| {
            let Candidate {
                place,
                folder,
                watch,
                checked,
            } = candidate;
            let tried = checked.map(|(package, module, templates)| {
                let manifest = package.manifest();
                if manifest.kind == ExtensionKind::Theme && Some(manifest.id()) != theme {
                    return Err(Box::new(package));
                }
                Ok(try_once(
                    ports.sandbox,
                    &folder,
                    policy,
                    (package, templates),
                    &module,
                ))
            });
            (place, watch, tried)
        });
        let mut refused = Vec::new();
        for (place, watch, tried) in tried {
            let result = watch.span.in_scope(|| {
                tried.and_then(|tried| match tried {
                    Ok(tried) => tried.tell(metrics).map(Ok),
                    Err(unused) => Ok(Err(unused)),
                })
            });
            watch.stop(metrics, result.as_ref().err());
            match result {
                Ok(Ok(extension)) => found.loaded.push(extension),
                Ok(Err(unused)) => found.installed.push(*unused),
                Err(error) => refused.push(RefusedPackage::of(place, error)),
            }
        }
        refused
    });
    leave_out_unfit(&mut found, top);
    found
}

/// Takes the plugins out of `found`, which was loaded from `top`, that require events of others that
/// do not fit.
fn leave_out_unfit<L, T>(found: &mut LoadedExtensions<L, T>, top: &Path) {
    let settled = settle(found.loaded.iter().map(|one| one.package.manifest()));
    found
        .loaded
        .retain(|one| !settled.without.contains(one.id()));
    for id in &settled.without {
        let place = format!("{EXTENSIONS_DIRECTORY}/{id}");
        let folder = top.join(id.publisher().as_str()).join(id.name().as_str());
        let file = at(&folder, PackagePath::MANIFEST);
        let unfit = settled.unfit.iter();
        let unfit = unfit.filter(|one| one.subscriber == *id && one.need == Need::Required);
        let problems = unfit.map(|one| one.problem(&file)).collect();
        let error = CheckError::Refused(Invalid::new(problems));
        found.refused.push(RefusedPackage::of(place, error));
    }
    // By folder, as the parts of its path and not their text decide.
    let parts = |one: &RefusedPackage| -> Vec<String> {
        one.place.split('/').map(ToOwned::to_owned).collect()
    };
    found.refused.sort_by_key(parts);
}

/// What `access` grants, with `between` in between.
fn names(access: &Access, between: &str) -> String {
    let granted: Vec<_> = access.granted().iter().map(|one| one.as_str()).collect();
    granted.join(between)
}

/// What came of preparing and trying an extension.
struct Tried<L, T> {
    id: ExtensionId,
    /// The trial and how long it took, if it came to that.
    trial: Option<(Invocation, Duration)>,
    result: Result<LoadedExtension<L, T>, CheckError>,
}

/// Decides what `package` at `folder` may use, and prepares and tries its `module`.
fn try_once<S: Sandbox, T>(
    sandbox: &S,
    folder: &Path,
    policy: &PolicySet,
    (package, templates): (CheckedPackage, Option<T>),
    module: &[u8],
) -> Tried<S::Module, T> {
    let manifest = package.manifest();
    let id = manifest.id().clone();
    let requests = &manifest.capabilities;
    let refused = |problems, trial| Tried {
        id: id.clone(),
        trial,
        result: Err(CheckError::Refused(Invalid::new(problems))),
    };
    let access = match Access::decide(requests, &policy.granted(&id)) {
        Ok(access) => access.with_scripts(&policy.scripts(&id)),
        Err(missing) => {
            let file = at(folder, PackagePath::MANIFEST);
            return refused(
                not_granted(&file, policy, package.manifest(), &missing),
                None,
            );
        }
    };
    let module = match sandbox.prepare(module) {
        Ok(module) => module,
        Err(error) => {
            return refused(vec![failed_start(folder, &error.to_string())], None);
        }
    };
    let started = Instant::now();
    let trial = sandbox.run(
        &module,
        &Call::start(&InvocationLimits::STANDARD),
        &access,
        &mut NoSurroundings,
    );
    let time = started.elapsed();
    if trial.ending != Ending::Completed {
        let what = format!("when it was tried, it {}", trial.ending);
        return refused(vec![failed_start(folder, &what)], Some((trial, time)));
    }
    Tried {
        id: id.clone(),
        trial: Some((trial, time)),
        result: Ok(LoadedExtension {
            package,
            access,
            module,
            templates,
        }),
    }
}

/// The problem that the extension at `folder` cannot be started.
pub(super) fn failed_start(folder: &Path, what: &str) -> Problem {
    // What ended it may quote the module.
    let what = shown_up_to(what, 300);
    Problem::new(
        ProblemCode::FailedStart,
        &at(folder, PackagePath::MODULE),
        format!("the extension cannot be started: {what}"),
    )
    .help(Some(
        "tell its publisher, or install another version; until then the site runs without it"
            .to_owned(),
    ))
}

impl<L, T> Tried<L, T> {
    /// Writes to the log and counts what happened, and gives the extension.
    fn tell(self, metrics: &impl Metrics) -> Result<LoadedExtension<L, T>, CheckError> {
        if let Some((trial, time)) = self.trial {
            let (_, told) = Told::decide(ExtensionState::default(), Duration::ZERO, &trial, time);
            told.write(metrics, &self.id, EntryPoint::Start, &trial);
            count(
                metrics,
                EntryPoint::Start,
                trial.ending.as_str(),
                Some(time),
            );
        }
        let extension = self.result?;
        let requested: Vec<_> = extension
            .package
            .manifest()
            .capabilities
            .iter()
            .map(|(one, need)| match need {
                Need::Required => one.to_string(),
                Need::Optional => format!("{one} (optional)"),
            })
            .collect();
        tracing::info!(
            extension = %self.id,
            version = %extension.package.manifest().version,
            requested = requested.join(", "),
            granted = names(&extension.access, ", "),
            "an extension is loaded"
        );
        Ok(extension)
    }
}

/// What `work` makes of each of `items`, in their order, several at a time.
fn in_parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let mut shares: Vec<Vec<(usize, T)>> = Vec::new();
    for (index, item) in items.into_iter().enumerate() {
        match shares.get_mut(index % ModuleLimits::AT_ONCE) {
            Some(share) => share.push((index, item)),
            None => shares.push(vec![(index, item)]),
        }
    }
    let (sender, results) = mpsc::channel();
    let work = &work;
    thread::scope(|scope| {
        for share in shares {
            let sender = sender.clone();
            scope.spawn(move || {
                for (index, item) in share {
                    // The receiver is there until all have ended.
                    let _ = sender.send((index, work(item)));
                }
            });
        }
    });
    drop(sender);
    let mut done: Vec<_> = results.into_iter().collect();
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}
