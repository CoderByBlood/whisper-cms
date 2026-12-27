//! Loading the installed extensions when a server starts: each is checked, gets what the site
//! grants it, is prepared, and is tried once (specs/021-extension-sandbox-host research R11).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use domain::component::Components;
use domain::configuration::{CrawlerRules, EnvironmentName, Fingerprint};
use domain::extension::{
    Access, Capability, EXTENSIONS_DIRECTORY, Ending, EntryPoint, ExtensionKind, ExtensionVersion,
    InvocationLimits, Manifest, ModuleLimits, Need, PackagePath, PluginOrder,
};
use domain::policy::{ExtensionId, PolicySet};
use domain::setting::{FileValues, Settings};
use domain::widget::PluginWidget;

use super::check::Watch;
use super::contents::at;
use super::installed::{Candidate, Given, each_portion, sort_refused};
use super::invoke::{Told, count};
use super::matching::settle;
use super::review::not_granted;
use super::{
    Call, CheckError, CheckPorts, CheckedPackage, CheckedSettings, ExtensionState, Invocation,
    ModuleReader, NoSurroundings, PackageFiles, RefusedPackage, Sandbox, SettingsReview,
};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{ConfigurationFiles, Invalid, Problem, ProblemCode};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{Parts, ResolvedTheme, inherit, parent_of, without_parent};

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
    /// Its settings in the environment of the server, also when it may not read them; `None` if it
    /// declares none.
    pub settings: Option<Arc<Settings>>,
    /// Where they come from, in each environment.
    pub sources: CheckedSettings,
}

impl<L, T> LoadedExtension<L, T> {
    /// The extension's name.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        self.package.manifest().id()
    }
}

/// The child theme that shows the site with its parent, which is among the loaded extensions: it has no code
/// that could be invoked. `T` are the compiled templates of the two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedChild<T> {
    /// The package, which passed every check.
    pub package: CheckedPackage,
    /// The child and its parent as one theme.
    pub theme: ResolvedTheme<T>,
    /// Its own settings in the environment of the server, for templates; `None` if it declares none, or may
    /// not read them.
    pub settings: Option<Arc<Settings>>,
    /// Where they come from, in each environment.
    pub sources: CheckedSettings,
}

/// What a server made of the installed packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtensions<L, T = ()> {
    /// Those that may be invoked, in the order of their names.
    pub loaded: Vec<LoadedExtension<L, T>>,
    /// The themes that passed every check and do not show the site, in the order of their names. They
    /// are not prepared, tried, or kept in memory.
    pub installed: Vec<CheckedPackage>,
    /// The theme that shows the site, if it has a parent.
    pub child: Option<LoadedChild<T>>,
    /// The components of all plugins that passed their check, also of those that cannot run: no code shows one
    /// (specs/036-content-components research R6).
    pub components: Components,
    /// Those that are not loaded, in the order of their folders, after anything that is no package.
    pub refused: Vec<RefusedPackage>,
    /// The order in which their handlers run.
    pub order: PluginOrder,
    /// What there is to say of settings that keeps nothing from being loaded.
    pub review: SettingsReview,
}

impl<L, T> Default for LoadedExtensions<L, T> {
    fn default() -> Self {
        Self {
            loaded: Vec::new(),
            installed: Vec::new(),
            child: None,
            components: Components::default(),
            refused: Vec::new(),
            order: PluginOrder::default(),
            review: SettingsReview::default(),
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
                    settings: one.settings,
                    sources: one.sources,
                })
                .collect(),
            installed: self.installed,
            child: self.child.map(|child| LoadedChild {
                package: child.package,
                theme: child.theme.without_templates(),
                settings: child.settings,
                sources: child.sources,
            }),
            components: self.components,
            refused: self.refused,
            order: self.order,
            review: self.review,
        }
    }

    /// The extension whose code shows the site that names `theme`: that theme, or its parent. `None` if it is
    /// not loaded.
    #[must_use]
    pub fn showing(&self, theme: &ExtensionId) -> Option<&LoadedExtension<L, T>> {
        let child = self.child.as_ref().map(|child| &child.theme);
        let child = child.filter(|child| child.child.0 == *theme);
        let code = child.map_or(theme, |child| &child.code.0);
        self.loaded.iter().find(|one| one.id() == code)
    }

    /// What those that are loaded say that crawlers may not read, as far as the site lets them, in the order of
    /// their names (specs/038-sitemaps-discovery FR-036).
    #[must_use]
    pub fn crawler_rules(&self) -> Vec<(&ExtensionId, &CrawlerRules)> {
        let granted = |one: &&LoadedExtension<L, T>| {
            let granted = one.access.granted();
            granted.contains(&Capability::GuideCrawlers)
        };
        let loaded = self.loaded.iter().filter(granted);
        let declared = loaded.map(|one| (one.id(), &one.package.manifest().crawlers));
        declared.filter(|(_, rules)| !rules.is_empty()).collect()
    }

    /// Whether a plugin that is loaded offers `widget`.
    #[must_use]
    pub fn offers(&self, widget: &PluginWidget) -> bool {
        let mut loaded = self.loaded.iter();
        let plugin = loaded.find(|one| *one.id() == widget.plugin);
        plugin.is_some_and(|one| {
            let widgets = &one.package.manifest().widgets;
            widgets.all().contains_key(&widget.name)
        })
    }

    /// Identifies which packages are loaded with which capabilities, which are refused for what
    /// reason, who subscribes to which events, which endpoints are registered, and what their settings
    /// are.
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
        let settings = self.loaded.iter().filter_map(|one| {
            let settings = one.settings.as_ref()?;
            Some(format!("{} settings {}\n", one.id(), settings.json()))
        });
        text.extend(settings);
        text.extend(self.child.iter().map(|child| {
            let settings = child.settings.as_ref().map_or_default(|one| one.json());
            let (id, package) = (&child.theme.child.0, child.package.fingerprint());
            format!("{id} {package} over {} {settings}\n", child.theme.code.0)
        }));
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
/// (specs/025-theme-runtime research R14); if it has a parent, that one is, and the two are made one theme.
/// Handlers will run in the `order` of the site.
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
    let site = Site {
        given: Given::find(&ports.check),
        serving: ports.check.settings.and_then(|site| site.serving),
        policy,
    };
    let (files, documents) = (ports.check.files, ports.check.documents);
    let parent = theme.and_then(|theme| parent_of(files, documents, top, theme));
    let mut places = BTreeSet::new();
    let mut elsewhere = Vec::new();
    let mut pair = Vec::new();
    let mut offered = Vec::new();
    let mut found = LoadedExtensions {
        order: order.clone(),
        ..LoadedExtensions::default()
    };
    found.refused = each_portion(&ports.check, top, Some(policy), |candidates| {
        // One after the other, as files of a commit are read so.
        let decided = candidates.into_iter().filter_map(|candidate| {
            let Candidate {
                place,
                folder,
                watch,
                checked,
            } = candidate;
            places.insert(place.clone());
            offered.extend(checked.iter().map(|checked| {
                let manifest = checked.0.manifest();
                (manifest.id().clone(), manifest.components.clone())
            }));
            let in_pair = |manifest: &Manifest| {
                let id = Some(manifest.id());
                id == parent.as_ref() || (id == theme && manifest.parent.is_some())
            };
            let checked = match checked {
                Ok(checked) if in_pair(checked.0.manifest()) => {
                    // The two are made one when all are checked.
                    pair.push(Held {
                        place,
                        folder,
                        watch,
                        checked,
                    });
                    return None;
                }
                checked => checked,
            };
            let manifest = checked.as_ref().ok().map(|checked| checked.0.manifest());
            let shows = manifest
                .is_some_and(|one| one.kind != ExtensionKind::Theme || Some(one.id()) == theme);
            let candidate = Candidate {
                place,
                folder,
                watch,
                checked,
            };
            Some(site.decide(candidate, (shows, &FileValues::default()), &mut elsewhere))
        });
        let decided = decided.collect();
        let tried = in_parallel(decided, |decided: Decided<_>| {
            decided.try_once(ports.sandbox)
        });
        { tried.into_iter() }
            .filter_map(|tried| found.take(tried, metrics))
            .collect()
    });
    if !pair.is_empty() {
        load_pair(ports, (&site, theme), pair, (&mut found, &mut elsewhere));
    }
    leave_out_unfit(&mut found, top);
    found.components = Components::new(offered);
    found.review = site.given.review(&places);
    found.review.problems.extend(elsewhere);
    found
}

/// A package that passed its checks, its module, and its compiled templates.
type Checked<T> = (CheckedPackage, Vec<u8>, Option<T>);

/// An extension that is not tried yet, with the bytes of its module.
type Untried<T> = (LoadedExtension<(), T>, Vec<u8>);

/// `T` of a package that is used, or the package of a theme that does not show the site.
type Used<T> = Result<T, Box<CheckedPackage>>;

/// A package for which it is decided whether it may be invoked, and if so with what, and its module.
struct Decided<T> {
    place: String,
    folder: PathBuf,
    watch: Watch,
    package: Result<Used<Untried<T>>, CheckError>,
}

/// A package that was tried, unless it is not used.
struct TriedPackage<L, T> {
    place: String,
    watch: Watch,
    tried: Result<Used<Tried<L, T>>, CheckError>,
}

impl<T> Decided<T> {
    /// Prepares and tries it, if it is used.
    fn try_once<S: Sandbox>(self, sandbox: &S) -> TriedPackage<S::Module, T> {
        let Self {
            place,
            folder,
            watch,
            package,
        } = self;
        let tried = package.map(|decided| {
            decided.map(|(extension, module)| try_once(sandbox, &folder, extension, &module))
        });
        TriedPackage {
            place,
            watch,
            tried,
        }
    }
}

/// What a site gives its extensions.
struct Site<'a, F, D> {
    given: Given<'a, F, D>,
    serving: Option<&'a EnvironmentName>,
    policy: &'a PolicySet,
}

/// What a site gives one extension.
struct Allowed {
    /// What it may use; `None` if that is not granted, and it is not used.
    access: Option<Access>,
    settings: Option<Arc<Settings>>,
    sources: CheckedSettings,
}

impl<F: PackageFiles, D: ConfigurationFiles> Site<'_, F, D> {
    /// What the extension with `manifest` at `folder` gets, if it `shows` something or handles events, and
    /// where a child theme gives it the values `child`. Adds to `elsewhere` the problems of its settings in
    /// other environments.
    fn allow(
        &self,
        folder: &Path,
        manifest: &Manifest,
        (shows, child): (bool, &FileValues),
        elsewhere: &mut Vec<Problem>,
    ) -> Result<Allowed, CheckError> {
        let sources = self.given.check(manifest, child);
        let serving = self.serving;
        let (wrong, others) = serving.map_or_default(|environment| sources.split(environment));
        elsewhere.extend(others);
        let policy = self.policy;
        let access = match Access::of(manifest, policy.grants_for(manifest.id())) {
            Err(missing) if shows => {
                let file = at(folder, PackagePath::MANIFEST);
                Err(not_granted(&file, policy, manifest, &missing))
            }
            decided => Ok(decided.ok()),
        };
        let (access, missing) = match access {
            Ok(access) => (access, Vec::new()),
            Err(missing) => (None, missing),
        };
        let problems = [missing, wrong].concat();
        if !problems.is_empty() {
            return Err(CheckError::Refused(Invalid::new(problems)));
        }
        let settings = serving.and_then(|name| sources.settings(name)).cloned();
        let settings = settings.filter(|_| !manifest.settings.is_empty());
        let access = access.map(|access| match &settings {
            Some(settings) => access.with_settings(Arc::clone(settings)),
            None => access,
        });
        Ok(Allowed {
            access,
            settings,
            sources,
        })
    }

    /// Decides what the package `candidate` gets, as [`Self::allow`] does.
    fn decide<T>(
        &self,
        candidate: Candidate<T>,
        (shows, child): (bool, &FileValues),
        elsewhere: &mut Vec<Problem>,
    ) -> Decided<T> {
        let Candidate {
            place,
            folder,
            watch,
            checked,
        } = candidate;
        let package = checked.and_then(|(package, module, templates): Checked<T>| {
            let manifest = package.manifest();
            let count = manifest.settings.all().len();
            watch.span.record("settings", count);
            let allowed = self.allow(&folder, manifest, (shows, child), elsewhere)?;
            Ok(match allowed.access.filter(|_| shows) {
                None => Err(Box::new(package)),
                Some(access) => {
                    let extension = LoadedExtension {
                        package,
                        access,
                        module: (),
                        templates,
                        settings: allowed.settings,
                        sources: allowed.sources,
                    };
                    Ok((extension, module))
                }
            })
        });
        Decided {
            place,
            folder,
            watch,
            package,
        }
    }
}

impl<L, T> LoadedExtensions<L, T> {
    /// Takes in the package that was `tried`. Gives it back if it is refused.
    fn take(
        &mut self,
        package: TriedPackage<L, T>,
        metrics: &impl Metrics,
    ) -> Option<RefusedPackage> {
        let TriedPackage {
            place,
            watch,
            tried,
        } = package;
        let result = watch.span.in_scope(|| {
            tried.and_then(|tried| match tried {
                Ok(tried) => tried.tell(metrics).map(Ok),
                Err(unused) => Ok(Err(unused)),
            })
        });
        watch.stop(metrics, result.as_ref().err());
        match result {
            Ok(Ok(extension)) => self.loaded.push(extension),
            Ok(Err(unused)) => self.installed.push(*unused),
            Err(error) => return Some(RefusedPackage::of(place, error)),
        }
        None
    }
}

/// A package that passed its checks and that is held back until all are checked.
struct Held<T> {
    place: String,
    folder: PathBuf,
    watch: Watch,
    checked: Checked<T>,
}

impl<T> From<Held<T>> for Candidate<T> {
    fn from(held: Held<T>) -> Self {
        Self {
            place: held.place,
            folder: held.folder,
            watch: held.watch,
            checked: Ok(held.checked),
        }
    }
}

/// A child theme joined with its parent: what is in its package, the two as one theme, and what it gets.
type Joined<T> = (Parts, ResolvedTheme<T>, Allowed);

/// Joins the `child` with its `parent`, which is not among those that passed their checks if it is an error:
/// refused, or not there.
fn join<F, D, V, W, M, T, S>(
    ports: &LoadPorts<'_, F, D, V, W, M, T, S>,
    site: &Site<'_, F, D>,
    child: &Held<T::Templates>,
    parent: Result<&Held<T::Templates>, &[RefusedPackage]>,
    elsewhere: &mut Vec<Problem>,
) -> Result<Joined<T::Templates>, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    T: TemplateEngine,
{
    let read = |one: &Held<_>| {
        let (files, documents) = (ports.check.files, ports.check.documents);
        Parts::read(files, documents, &one.folder, &one.checked.0)
    };
    let own = read(child)?;
    let nothing = FileValues::default();
    let allowed = site.allow(&child.folder, &own.manifest, (true, &nothing), elsewhere)?;
    let theme = match parent {
        Ok(parent) => inherit(ports.check.templates, &own, &read(parent)?),
        Err(refused) => Err(without_parent(&own, refused)),
    };
    let theme = theme.map_err(|unfit| CheckError::Refused(unfit.problems))?;
    Ok((own, theme, allowed))
}

/// Loads the child theme that shows the site and its parent, which are the packages `pair`: makes them one
/// theme, prepares and tries the code of the parent with what the child gives its settings, and adds both to
/// `found`. When the two do not fit, or one of them is refused, the child is refused, and the parent is only
/// installed (specs/033-child-themes research R3, R9).
fn load_pair<F, D, V, W, M, T, S>(
    ports: &LoadPorts<'_, F, D, V, W, M, T, S>,
    (site, theme): (&Site<'_, F, D>, Option<&ExtensionId>),
    pair: Vec<Held<T::Templates>>,
    (found, elsewhere): (
        &mut LoadedExtensions<S::Module, T::Templates>,
        &mut Vec<Problem>,
    ),
) where
    F: PackageFiles,
    D: ConfigurationFiles,
    M: Metrics,
    T: TemplateEngine,
    S: Sandbox,
{
    let metrics = ports.check.metrics;
    let is_child = |one: &Held<_>| Some(one.checked.0.manifest().id()) == theme;
    let (children, parents): (Vec<_>, Vec<_>) = pair.into_iter().partition(is_child);
    let mut child = children.into_iter().next().map(|child| {
        let parent = parents.first().ok_or(found.refused.as_slice());
        let joined = join(ports, site, &child, parent, elsewhere);
        (child, joined)
    });
    for parent in parents {
        let joined = child.as_ref().and_then(|(_, joined)| joined.as_ref().ok());
        let defaults = joined.map(|(_, theme, _)| theme.defaults.clone());
        // A plugin is no parent, and handles its events whoever names it.
        let plugin = parent.checked.0.manifest().kind != ExtensionKind::Theme;
        let given = (plugin || defaults.is_some(), &defaults.unwrap_or_default());
        let decided = site.decide(parent.into(), given, elsewhere);
        if let Some(refused) = found.take(decided.try_once(ports.sandbox), metrics) {
            child = child.map(|(child, joined)| {
                let joined = joined.and_then(|(own, _, _)| {
                    let unfit = without_parent(&own, std::slice::from_ref(&refused));
                    Err(CheckError::Refused(unfit.problems))
                });
                (child, joined)
            });
            found.refused.push(refused);
        }
    }
    if let Some((child, joined)) = child {
        child.watch.stop(metrics, joined.as_ref().err());
        match joined {
            Ok((_, theme, allowed)) => {
                let counts = [&theme.overrides, &theme.adds].map(Vec::len);
                tell_pair(&theme.child, &theme.code, counts);
                found.child = Some(LoadedChild {
                    package: child.checked.0,
                    theme,
                    settings: allowed.settings.filter(|_| {
                        let granted = allowed.access.as_ref().map(Access::granted);
                        granted.is_some_and(|all| all.contains(&Capability::ReadSettings))
                    }),
                    sources: allowed.sources,
                });
            }
            Err(error) => found.refused.push(RefusedPackage::of(child.place, error)),
        }
    }
    found.loaded.sort_by(|one, other| one.id().cmp(other.id()));
    let id = |one: &CheckedPackage| one.manifest().id().clone();
    found.installed.sort_by_key(id);
}

/// Tells which theme shows the site with the code of which other, and how many files of its own take the place of
/// one of the parent, and how many it adds.
fn tell_pair(
    child: &(ExtensionId, ExtensionVersion),
    parent: &(ExtensionId, ExtensionVersion),
    [overrides, adds]: [usize; 2],
) {
    tracing::info!(
        theme = %child.0,
        version = %child.1,
        parent = %parent.0,
        parent_version = %parent.1,
        overrides,
        adds,
        "a theme is shown with its parent"
    );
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
    sort_refused(&mut found.refused);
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

/// Prepares and tries the `module` of `extension`, which is at `folder`.
fn try_once<S: Sandbox, T>(
    sandbox: &S,
    folder: &Path,
    extension: LoadedExtension<(), T>,
    module: &[u8],
) -> Tried<S::Module, T> {
    let id = extension.id().clone();
    let refused = |problems, trial| Tried {
        id: id.clone(),
        trial,
        result: Err(CheckError::Refused(Invalid::new(problems))),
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
        &extension.access,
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
            package: extension.package,
            access: extension.access,
            module,
            templates: extension.templates,
            settings: extension.settings,
            sources: extension.sources,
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

/// Writes to the log and counts what the `trial` of the extension `id` came to, if there was one.
fn tell_trial(id: &ExtensionId, trial: Option<&(Invocation, Duration)>, metrics: &impl Metrics) {
    if let Some((trial, time)) = trial {
        let (_, told) = Told::decide(ExtensionState::default(), Duration::ZERO, trial);
        told.write(metrics, id, EntryPoint::Start, trial);
        let ending = trial.ending.as_str();
        count(metrics, EntryPoint::Start, ending, Some(*time));
    }
}

impl<L, T> Tried<L, T> {
    /// Writes to the log and counts what happened, and gives the extension.
    fn tell(self, metrics: &impl Metrics) -> Result<LoadedExtension<L, T>, CheckError> {
        tell_trial(&self.id, self.trial.as_ref(), metrics);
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
