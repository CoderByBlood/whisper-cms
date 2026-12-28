//! Starting a server: everything that must hold before it listens, in one fixed order
//! (specs/018-server-runtime research R4).

use std::path::Path;

use domain::configuration::{
    BranchName, EnvironmentName, Environments, Fingerprint, InstanceSettings, SiteConfiguration,
    StateFingerprint,
};
use domain::discovery::SiteIcon;
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::media::Library;
use domain::policy::{ExtensionId, PolicyFingerprint};
use domain::repository::{
    BranchUpdate, CommitId, EnvironmentHead, IntegrityReport, PullOutcome, UpdateStatus,
};
use domain::setting::SETTINGS_DIRECTORY;
use domain::theme::Route;
use tracing::Span;

use crate::configuration::{ConfigurationFiles, Invalid, Problem, load_site, load_site_at};
use crate::content::{Formats, FrontMatter, SiteRules, site_icon};
use crate::extensions::{
    CheckPorts, CommitPackages, LeftOut, LoadPorts, LoadedExtensions, ModuleReader, Notice,
    RefusedPackage, Sandbox, SiteSettings, Unfit, load_installed, plugin_events_left_out,
    subscriptions_left_out,
};
use crate::index::{
    CommitContent, ContentIndex, IndexBuild, IndexStore, RebuildError, UsesNotShown, index_commit,
    update,
};
use crate::live::changed_configuration;
use crate::markup::ContentMarkup;
use crate::media::{PictureReader, UnusableSource, site_library, unusable};
use crate::menus::missing_targets;
use crate::policy::{LoadedPolicy, PolicyEngine, load_policy_at};
use crate::proposals::InsertionMarkup;
use crate::regions::{self, WhyNotShown};
use crate::repository::{
    GitError, RemoteCredentials, SignatureVerifier, SiteRepositories, SiteRepository, Verification,
    check_integrity, environment_head, open_or_clone, pull, verify_environments,
};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{NotShown, hidden_routes};
use crate::visibility::same_site;
use domain::widget::PluginWidget;

/// What starting needs.
#[derive(Debug)]
pub struct StartPorts<'a, R, S, F, E, P, K, W, X, I, M, Y> {
    /// Opens and clones the site's repository.
    pub repositories: &'a R,
    /// Verifies the signatures of commits and extensions.
    pub verifier: &'a S,
    /// Reads the configuration, the policy files, and the manifests of extensions.
    pub files: &'a F,
    /// Decides who may change which paths.
    pub engine: &'a E,
    /// Reads the content's front matter and bodies.
    pub formats: Formats<'a, P, K>,
    /// Checks the modules of extensions.
    pub modules: &'a W,
    /// Runs extensions.
    pub sandbox: &'a X,
    /// Holds the index.
    pub store: &'a I,
    /// Where operations are counted.
    pub metrics: &'a M,
    /// Compiles the templates of themes.
    pub templates: &'a Y,
}

/// What a server serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedState {
    /// The environment.
    pub environment: EnvironmentName,
    /// Its verified commit, which every answer comes from.
    pub commit: CommitId,
    /// Identifies everything the answers come from.
    pub fingerprint: StateFingerprint,
    /// What stays the same for as long as the server runs.
    pub settled: Settled,
}

/// The fingerprints of what a server takes up only when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    /// Of the configuration.
    pub configuration: Fingerprint,
    /// Of the policy.
    pub policy: PolicyFingerprint,
    /// Of the extensions.
    pub extensions: Fingerprint,
}

impl ServedState {
    /// The state of `environment` at `commit`, whose content has this `digest`.
    #[must_use]
    pub fn new(
        environment: EnvironmentName,
        settled: Settled,
        (commit, digest): (CommitId, &Fingerprint),
    ) -> Self {
        let fingerprint = StateFingerprint::of(
            &environment,
            &commit,
            &settled.configuration,
            &settled.policy,
            &settled.extensions,
            digest,
        );
        Self {
            environment,
            commit,
            fingerprint,
            settled,
        }
    }

    /// The same server at another `commit`, whose content has this `digest`.
    #[must_use]
    pub fn at(&self, commit: CommitId, digest: &Fingerprint) -> Self {
        let (environment, settled) = (self.environment.clone(), self.settled.clone());
        Self::new(environment, settled, (commit, digest))
    }
}

/// Whether the index there was is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IndexUse {
    /// It is of the served commit.
    Reused,
    /// It was of another commit with the same configuration, and was brought to the served one.
    Updated,
    /// There was none, or it could not be used.
    Built,
}

/// Something that went wrong but does not stop the server from starting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartWarning {
    /// A branch was not moved, or was moved back, as a commit of it was refused.
    Refused(Box<BranchUpdate>),
    /// An installed extension is not loaded.
    Extension(RefusedPackage),
    /// A loaded extension does not get some of the events it subscribes to, as the policy does not
    /// grant what they need (specs/022-event-bus-phases US4).
    EventsLeftOut(LeftOut),
    /// A loaded plugin does not get an event of another, as it does not fit
    /// (specs/081-plugin-events US5).
    PluginEventLeftOut(Unfit),
    /// A settings file that nothing reads, or a mistake in one for another environment
    /// (specs/029-extension-configuration).
    Settings(Problem),
    /// There are settings for an extension that is not installed.
    SettingsNotInstalled(Notice),
    /// The theme that the site names does not show it (specs/025-theme-runtime US3).
    Theme {
        /// Its name.
        theme: ExtensionId,
        /// Why.
        why: NotShown,
    },
    /// Entries of the site's menus lead to an item or a term that is not there: where each is, and what it names.
    /// The menus are shown without them (specs/034-navigation-menus FR-031).
    MenusLeadNowhere(Vec<(String, String)>),
    /// Widgets of the site cannot be shown until something is corrected: the setting that is wrong of each, and why
    /// (specs/035-theme-regions-widgets FR-012).
    WidgetsNotShown(Vec<(String, WhyNotShown)>),
    /// Components and patterns in the content cannot be shown (specs/036-content-components FR-011, FR-012).
    ComponentsNotShown(UsesNotShown),
    /// A source of media cannot be used (specs/037-media-references FR-020).
    LibraryNotUsable(UnusableSource),
    /// Content or a redirect has the addresses of these routes of the theme's own, and wins
    /// (specs/025-theme-runtime US6).
    RoutesHidden {
        /// The theme.
        theme: ExtensionId,
        /// Its routes that visitors never get to.
        routes: Vec<Route>,
    },
}

/// What an observer is told, as it happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StartStep<'a, L, T = ()> {
    /// The repository is there, up to date, and its commits are verified.
    Repository {
        /// The environment to be served.
        environment: &'a EnvironmentName,
        /// Its branch.
        branch: &'a BranchName,
        /// The commit to be served.
        commit: &'a CommitId,
    },
    /// The repository has no problem.
    Integrity,
    /// The configuration and the policy of the commit are valid.
    Configuration,
    /// Every installed extension of the commit is loaded or refused. Each that is refused is also
    /// told of as a warning.
    Extensions(&'a LoadedExtensions<L, T>),
    /// Which theme shows the site, if any, is known.
    Theme {
        /// The theme that the site names.
        named: Option<&'a ExtensionId>,
        /// The packages, among which it may be.
        extensions: &'a LoadedExtensions<L, T>,
    },
    /// The content is valid and indexed.
    Content {
        /// What the index holds.
        build: &'a IndexBuild,
        /// Whether it was there already.
        index: IndexUse,
    },
    /// Something went wrong that does not stop the start.
    Warning(&'a StartWarning),
}

/// Why a server does not start. Nothing has listened.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum StartError {
    /// The repository cannot be used, or the environment is not one of the site's.
    #[error(transparent)]
    Git(#[from] GitError),
    /// The site has several environments, and none was named.
    #[error(
        "the site has several environments ({}); name the one to serve with --environment, \
         WHISPER_ENVIRONMENT, or `environment` under `[server]` in the instance settings",
        defined.iter().map(EnvironmentName::as_str).collect::<Vec<_>>().join(", ")
    )]
    EnvironmentRequired {
        /// The site's environments, in name order.
        defined: Vec<EnvironmentName>,
    },
    /// The repository has problems.
    #[error("the repository is not sound")]
    Damaged(IntegrityReport),
    /// The site configuration is not valid.
    #[error("the site configuration is not valid")]
    Configuration(Invalid),
    /// The policy is not valid.
    #[error("the policy is not valid")]
    Policy(Invalid),
    /// The index cannot be used or built; [`RebuildError::Invalid`] for content that is not valid.
    #[error(transparent)]
    Index(#[from] RebuildError),
}

impl StartError {
    /// A short, stable name for the error: the JSON `reason` of `whisper serve`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Git(error) => error.kind(),
            Self::EnvironmentRequired { .. } => "environment_required",
            Self::Damaged(_) => "not_sound",
            Self::Configuration(_) | Self::Policy(_) => "invalid",
            Self::Index(error) => error.kind(),
        }
    }
}

/// A site ready to be served: `I` is its open index, `C` its policy as the engine compiled it, `L` a
/// module as the sandbox prepared it, and `T` the compiled templates of a theme.
#[derive(Debug)]
pub struct Started<I, C, L, T = ()> {
    /// The index of the served commit.
    pub index: I,
    /// The configuration of the served commit.
    pub site: SiteConfiguration,
    /// The policy of the served commit.
    pub policy: LoadedPolicy<C>,
    /// The extensions of the served commit, each checked completely and tried once.
    pub extensions: LoadedExtensions<L, T>,
    /// The sources of media that the configuration names, by these extensions and the policy.
    pub library: Library,
    /// What visitors get of its icon, if it has one.
    pub icon: Option<SiteIcon>,
    /// What is served.
    pub state: ServedState,
}

/// What [`start`] gives with the ports `I`, `E`, `X`, and `Y`.
pub type Ready<I, E, X, Y> = Started<
    <I as IndexStore>::Index,
    <E as PolicyEngine>::Compiled,
    <X as Sandbox>::Module,
    <Y as TemplateEngine>::Templates,
>;

/// What the operator is told of `extensions`: those that are left out, the site's settings files, and
/// events that nobody gets.
fn warnings_of<T, L>(extensions: &LoadedExtensions<T, L>) -> Vec<StartWarning> {
    let refused = extensions.refused.iter().cloned();
    let left_out = subscriptions_left_out(extensions).into_iter();
    let unfit = plugin_events_left_out(extensions).into_iter();
    let settings = extensions.review.clone();
    let warnings = refused
        .map(StartWarning::Extension)
        .chain(settings.problems.into_iter().map(StartWarning::Settings))
        .chain(
            settings
                .notices
                .into_iter()
                .map(StartWarning::SettingsNotInstalled),
        )
        .chain(left_out.map(StartWarning::EventsLeftOut))
        .chain(unfit.map(StartWarning::PluginEventLeftOut));
    warnings.collect()
}

/// What the operator is told of the `theme` that the site names, if it cannot show the site.
fn warning_of_theme<T, L>(
    theme: &ExtensionId,
    extensions: &LoadedExtensions<T, L>,
) -> Option<StartWarning> {
    let why = NotShown::at_start(theme, extensions);
    why.map(|why| StartWarning::Theme {
        theme: theme.clone(),
        why,
    })
}

/// What the operator is told of the content: the entries of menus that are `missing`, the widgets that are `unshown`,
/// how many components are `not_shown`, and the routes of the theme that are hidden.
fn warnings_of_content(
    missing: Vec<(String, String)>,
    unshown: Vec<(String, WhyNotShown)>,
    not_shown: UsesNotShown,
    theme: Option<(&ExtensionId, Vec<Route>)>,
) -> Vec<StartWarning> {
    let menus = Some(missing).filter(|missing| !missing.is_empty());
    let widgets = Some(unshown).filter(|unshown| !unshown.is_empty());
    let uses = Some(not_shown).filter(|uses| *uses != UsesNotShown::default());
    let theme = theme.filter(|(_, routes)| !routes.is_empty());
    { menus.into_iter() }
        .map(StartWarning::MenusLeadNowhere)
        .chain(widgets.map(StartWarning::WidgetsNotShown))
        .chain(uses.map(StartWarning::ComponentsNotShown))
        .chain(theme.map(|(theme, routes)| StartWarning::RoutesHidden {
            theme: theme.clone(),
            routes,
        }))
        .collect()
}

/// Prepares the site of `settings` to be served, in this order, telling `observer` of each step once
/// it is done: gets the repository, cloned or brought up to date with the configured remote, and
/// verifies every environment's commits; checks its integrity; loads the configuration and the
/// policy of the served commit; loads its installed extensions, of which one that is refused is a
/// warning; and opens the index, building it when it is not of that commit. Once
/// the site's environments are read, the working copy is not read again but by the integrity check.
/// A remote that cannot be used is a warning when the repository is there. `credentials` gives those
/// for the remote, from the site's environments once they are known. Runs in the span
/// `whisper.server.start`, with a span for each step.
///
/// # Errors
///
/// [`StartError`], of the first step that fails.
pub fn start<R, S, F, E, P, K, W, X, I, M, Y, C>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    settings: &InstanceSettings,
    credentials: impl Fn(Option<&Environments>) -> C,
    mut observer: impl FnMut(StartStep<'_, X::Module, Y::Templates>),
) -> Result<Ready<I, E, X, Y>, StartError>
where
    R: SiteRepositories,
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    P: FrontMatter,
    K: ContentMarkup + InsertionMarkup + PictureReader,
    W: ModuleReader,
    X: Sandbox,
    I: IndexStore,
    M: Metrics,
    Y: TemplateEngine,
    C: RemoteCredentials,
{
    let span = start_span();
    let result = span.in_scope(|| {
        let (repository, environments, served) = step_span("repository")
            .in_scope(|| get_repository(ports, settings, credentials, &mut observer))?;
        observer(StartStep::Repository {
            environment: &served.environment,
            branch: &served.branch,
            commit: &served.commit,
        });
        let trusted = settings.trusted_commit();
        step_span("integrity").in_scope(|| {
            check_integrity(&repository, &environments, trusted, ports.metrics)
                .map_err(StartError::from)
                .and_then(sound)
        })?;
        observer(StartStep::Integrity);
        let (site, configuration, policy) = step_span("configuration")
            .in_scope(|| load_settled(ports, &repository, &served.commit))?;
        observer(StartStep::Configuration);
        let of = (&served.environment, &served.commit);
        let (extensions, library) = step_span("extensions")
            .in_scope(|| load_extensions(ports, &repository, of, &policy, &site))?;
        observer(StartStep::Extensions(&extensions));
        for warning in warnings_of(&extensions) {
            observer(StartStep::Warning(&warning));
        }
        let theme = site.theme();
        observer(StartStep::Theme {
            named: theme,
            extensions: &extensions,
        });
        if let Some(warning) = theme.and_then(|theme| warning_of_theme(theme, &extensions)) {
            observer(StartStep::Warning(&warning));
        }
        let active = site.theme().and_then(|theme| extensions.showing(theme));
        let routes = active.and_then(|one| one.package.manifest().routes.as_ref());
        let ((index, index_use), hidden, missing, unshown) =
            step_span("content").in_scope(|| {
                {
                    let rules = SiteRules::of(&site)
                        .with_components(&extensions.components)
                        .with_library(&library);
                    open_index(ports, &repository, &served.commit, rules, &policy)
                }
                .and_then(|opened| {
                    let hidden = routes.map_or(Ok(Vec::new()), |routes| {
                        hidden_routes(routes, &opened.0, &site)
                    });
                    let missing = missing_targets(&opened.0, &site);
                    let offers = |widget: &PluginWidget| extensions.offers(widget);
                    let unshown =
                        regions::not_shown(&opened.0, &site, ports.formats.markup, offers);
                    hidden
                        .and_then(|hidden| missing.map(|missing| (hidden, missing)))
                        .and_then(|(hidden, missing)| {
                            unshown.map(|unshown| (opened, hidden, missing, unshown))
                        })
                        .map_err(RebuildError::from)
                })
                .map_err(StartError::Index)
            })?;
        observer(StartStep::Content {
            build: index.build(),
            index: index_use,
        });
        let theme = theme.map(|theme| (theme, hidden));
        let unusable = unusable(&library, &index.build().from_library);
        let unusable = unusable.into_iter().map(StartWarning::LibraryNotUsable);
        let warnings = warnings_of_content(missing, unshown, index.build().not_shown, theme);
        for warning in warnings.into_iter().chain(unusable) {
            observer(StartStep::Warning(&warning));
        }
        let settled = Settled {
            configuration,
            policy: policy.fingerprint,
            extensions: extensions.fingerprint(),
        };
        let of = (served.commit.clone(), &index.build().digest);
        let state = ServedState::new(served.environment, settled, of);
        Ok(Started {
            icon: icon_of(
                (&repository, &served.commit),
                ports.formats.markup,
                (&site, &library),
            ),
            index,
            site,
            policy,
            extensions,
            library,
            state,
        })
    });
    record(&span, result.as_ref().err());
    result
}

/// What visitors get of the icon that `site` names, as it is in `commit`, with the sources of `library`.
pub fn icon_of(
    (repository, commit): (&impl SiteRepository, &CommitId),
    pictures: &impl PictureReader,
    (site, library): (&SiteConfiguration, &Library),
) -> Option<SiteIcon> {
    let content = CommitContent::new(repository, commit.clone());
    let rules = SiteRules::of(site).with_library(library);
    site_icon(&content, Path::new(""), pictures, rules)
}

/// The span of a start.
fn start_span() -> Span {
    tracing::info_span!("whisper.server.start", outcome = tracing::field::Empty)
}

/// The span of one step of a start.
fn step_span(step: &'static str) -> Span {
    tracing::info_span!("whisper.server.start.step", step)
}

/// Records in the `span` of a start that the site is ready, or the kind of `error`.
fn record(span: &Span, error: Option<&StartError>) {
    span.record("outcome", error.map_or("ready", StartError::kind));
}

/// The environment to be served, its branch, and that branch's commit.
struct Served {
    environment: EnvironmentName,
    branch: BranchName,
    commit: CommitId,
}

/// The repository, cloned if there is none, and otherwise as it is, with every environment's commits verified; the
/// site's environments; and what is to be served.
fn get_repository<R, S, F, E, P, K, W, X, I, M, Y, C>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    settings: &InstanceSettings,
    credentials: impl Fn(Option<&Environments>) -> C,
    observer: &mut impl FnMut(StartStep<'_, X::Module, Y::Templates>),
) -> Result<(R::Repository, Environments, Served), StartError>
where
    R: SiteRepositories,
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    X: Sandbox,
    M: Metrics,
    Y: TemplateEngine,
    C: RemoteCredentials,
{
    let trusted = settings.trusted_commit().ok_or(GitError::NoTrustedCommit)?;
    let (repository, _) = open_or_clone(
        ports.repositories,
        settings,
        &credentials(None),
        ports.metrics,
    )?;
    let top = settings.site_directory().repository();
    let (site, _) =
        load_site(ports.files, ports.metrics, &top).map_err(StartError::Configuration)?;
    let environments = site.environments().clone();
    let environment = chosen(settings.server().environment.as_ref(), &environments)?;
    let verification = Verification {
        verifier: ports.verifier,
        files: ports.files,
        engine: ports.engine,
        trusted,
        metrics: ports.metrics,
    };
    // A new clone has only the branch that its remote names so far, also when it is from a start that was ended. Any other
    // start leaves the remote alone.
    let first = repository.unfinished() && settings.repository().is_some();
    let outcome = if first {
        let credentials = credentials(Some(&environments));
        pull(
            &repository,
            settings.repository(),
            &environments,
            &credentials,
            &verification,
        )?
    } else {
        verify_environments(&repository, &environments, &verification)?
    };
    for warning in &refused(outcome) {
        observer(StartStep::Warning(warning));
    }
    let head = environment_head(&repository, &environments, environment.as_str())?;
    Ok((repository, environments, head_commit(head)?))
}

/// The environment to serve: the one `named`, or else the site's only one.
fn chosen(
    named: Option<&EnvironmentName>,
    environments: &Environments,
) -> Result<EnvironmentName, StartError> {
    let defined: Vec<EnvironmentName> = environments.iter().map(|(name, _)| name.clone()).collect();
    match (named, defined.as_slice()) {
        (Some(name), _) if defined.contains(name) => Ok(name.clone()),
        (Some(name), _) => Err(StartError::Git(GitError::UnknownEnvironment {
            environment: name.to_string(),
            defined,
        })),
        (None, [only]) => Ok(only.clone()),
        (None, _) => Err(StartError::EnvironmentRequired { defined }),
    }
}

/// A warning for each branch of `outcome` that stopped at a commit before one that was refused.
fn refused(outcome: PullOutcome) -> Vec<StartWarning> {
    outcome
        .updates
        .into_iter()
        .filter(|update| {
            update.refusal.is_some() || matches!(update.status, UpdateStatus::Refused { .. })
        })
        .map(|update| StartWarning::Refused(Box::new(update)))
        .collect()
}

/// What `head` serves, if its branch exists.
fn head_commit(head: EnvironmentHead) -> Result<Served, GitError> {
    let EnvironmentHead {
        environment,
        branch,
        commit,
    } = head;
    match commit {
        Some(commit) => Ok(Served {
            environment,
            branch,
            commit,
        }),
        None => Err(GitError::MissingBranch {
            environment,
            branch,
        }),
    }
}

/// Refuses a repository with problems.
fn sound(report: IntegrityReport) -> Result<(), StartError> {
    if report.is_sound() {
        Ok(())
    } else {
        Err(StartError::Damaged(report))
    }
}

/// The configuration of `commit`, its fingerprint, and the policy.
type Loaded<C> = (SiteConfiguration, Fingerprint, LoadedPolicy<C>);

/// The configuration and the policy of `commit`, whatever the working copy holds.
pub(super) fn load_settled<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    commit: &CommitId,
) -> Result<Loaded<E::Compiled>, StartError>
where
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let (site, configuration) = load_site_at(repository, ports.files, ports.metrics, commit)?
        .map_err(StartError::Configuration)?;
    let policy = load_policy_at(repository, ports.files, ports.engine, commit)?
        .map_err(StartError::Policy)?;
    Ok((site, configuration, policy))
}

/// The installed extensions, and the sources of media.
type WithLibrary<M, T> = (LoadedExtensions<M, T>, Library);

/// The installed extensions of `commit`, loaded as its `policy` says, and the sources of media that `site` names,
/// whatever the working copy holds.
fn load_extensions<R, S, F, E, P, K, W, X, I, M, Y, C>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    (environment, commit): (&EnvironmentName, &CommitId),
    policy: &LoadedPolicy<C>,
    site: &SiteConfiguration,
) -> Result<WithLibrary<X::Module, Y::Templates>, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    W: ModuleReader,
    X: Sandbox,
    M: Metrics,
    Y: TemplateEngine,
{
    let packages = CommitPackages::new(repository, commit.clone());
    let check = CheckPorts {
        files: &packages,
        documents: ports.files,
        verifier: ports.verifier,
        modules: ports.modules,
        metrics: ports.metrics,
        templates: ports.templates,
        settings: None,
    };
    let top = Path::new(EXTENSIONS_DIRECTORY);
    let library = site_library(&check, top, Some(&policy.set), site);
    let installed = load_installed(
        &LoadPorts {
            check: CheckPorts {
                settings: Some(SiteSettings {
                    folder: Path::new(SETTINGS_DIRECTORY),
                    environments: site.environments(),
                    serving: Some(environment),
                    theme: site.theme(),
                    base: site.base_address(),
                    library: &library,
                }),
                ..check
            },
            sandbox: ports.sandbox,
        },
        top,
        &policy.set,
        (site.theme(), site.plugin_order()),
    );
    packages.failure().map_or(Ok((installed, library)), Err)
}

/// Whether `commit` has the configuration of the commit `former`, with which what does not differ in the content was
/// checked then. One that the repository does not have any more is not like any.
fn is_configured_alike(
    repository: &impl SiteRepository,
    former: &CommitId,
    commit: &CommitId,
) -> Result<bool, GitError> {
    let changed = repository.holds(former).and_then(|holds| {
        holds
            .then(|| changed_configuration(repository, former, commit))
            .transpose()
    });
    changed.map(|changed| changed.is_some_and(|changed| changed.is_empty()))
}

/// The index of `commit` made with `rules`: the one there is, or a new one.
fn open_index<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    commit: &CommitId,
    rules: SiteRules<'_>,
    policy: &LoadedPolicy<E::Compiled>,
) -> Result<(I::Index, IndexUse), RebuildError>
where
    F: ConfigurationFiles,
    E: PolicyEngine,
    P: FrontMatter,
    K: ContentMarkup + PictureReader,
    I: IndexStore,
    M: Metrics,
{
    // One that is missing, damaged, of another version, or of something else is replaced.
    let opened = ports.store.open().ok();
    let is_current = |index: &I::Index| same_site(index.build(), commit, rules).is_ok();
    let opened = match opened {
        Some(index) if is_current(&index) => return Ok((index, IndexUse::Reused)),
        opened => opened,
    };
    let (store, metrics) = (ports.store, ports.metrics);
    let content = CommitContent::new(repository, commit.clone());
    let former = opened
        .map(|index| {
            let alike = is_configured_alike(repository, &index.build().commit, commit);
            alike.map(|alike| alike.then_some(index))
        })
        .transpose();
    let (files, formats, policy) = (ports.files, ports.formats, Some(&policy.set));
    let made = former
        .map_err(RebuildError::from)
        .and_then(|former| match former.flatten() {
            Some(former) => {
                let served = (store, &former);
                update(&content, files, formats, served, metrics, rules, policy).map(|updated| {
                    if updated.rebuilt {
                        IndexUse::Built
                    } else {
                        IndexUse::Updated
                    }
                })
            }
            None => index_commit(&content, files, formats, store, metrics, rules, policy)
                .map(|_| IndexUse::Built),
        });
    made.and_then(|made| {
        let index = store.open().map_err(RebuildError::from);
        index.map(|index| (index, made))
    })
}
