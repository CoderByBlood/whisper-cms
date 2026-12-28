//! `whisper serve`: prepares the site and answers its visitors until it is asked to stop
//! (specs/018-server-runtime/contracts/whisper-cli.md).

use std::collections::BTreeSet;
use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::num::NonZero;
use std::sync::Arc;
use std::thread::available_parallelism;
use std::time::{Duration, Instant};

use adapter_cache::{MemoryItems, MemorySnippets};
use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::{CommitFiles, GixRepositories};
use adapter_http::{
    IngressRules, Limits, Listening, Notices, Server, ServingCertificates, Stopped,
};
use adapter_index::{SiteIndex, SiteSitemap};
use adapter_markup::{Insertions, Markdown};
use adapter_outbound::OutboundServices;
use adapter_policy::CedarEngine;
use adapter_sandbox::{FairPlaces, MemoryStates, PreparedModule, WasmSandbox};
use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_signing::SshSignatures;
use adapter_telemetry::OtelMetrics;
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::certificates::Step;
use application::configuration::ProblemCode;
use application::configuration::{OutboundProxy, Overrides, load_settings};
use application::content::Formats;
use application::discovery::{ServedDiscovery, Sources};
use application::extensions::outbound::{ServiceKeys, service_table};
use application::extensions::{
    CheckedSettings, EventBus, LoadedExtensions, Registered, SecretProblem, SecretWarning,
    endpoint_table, subscriptions, take_secrets,
};
use application::index::{ContentIndex as _, IndexStore, RebuildError};
use application::places::CostlyPlaces;
use application::proposals::{Mode, Proposing};
use application::regions::WhyNotShown;
use application::repository::SecretCredentials;
use application::secrets::{TrustedReader, notice_key, read_secret};
use application::serving::{
    AboutSite, Answers as _, IndexUse, ServedSite, ServedState, StartError, StartPorts, StartStep,
    StartWarning, Started, start,
};
use application::themes::{ActiveTheme, BuiltInPages, NotShown, Themes};
use domain::address::NOTICE_ADDRESS;
use domain::certificate::CertificateFacts;
use domain::configuration::{
    EnvironmentName, Environments, InstanceSettings, KeptOut, SiteConfiguration, SiteDirectory,
};
use domain::discovery::SiteIcon;
use domain::extension::{
    Capability, EXTENSIONS_DIRECTORY, EventName, ExtensionVersion, FileRole, Manifest, Subscriber,
    Templates as Said,
};
use domain::ingress::TrustedProxies;
use domain::notice::NoticeSender;
use domain::plugin_event::PluginEventName;
use domain::policy::{ExtensionId, PolicySet};
use domain::repository::{BranchUpdate, CommitId, IntegrityReport, UpdateStatus};
use domain::secrets::SecretName;
use domain::serving_way::{CertificateSource, ServingWay, WayProblem};
use domain::theme::{Locations, Routes};
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::certificate::{Keeper, KeptFor, NoCertificate};
use crate::cli::{ReportFormat, ServeArgs};
use crate::component;
use crate::extension::endpoints::{json, lines};
use crate::extension::{places, services, settings};
use crate::fetch::{Remote, Told};
use crate::follow::{LiveSite, Source, follow};
use crate::instance::{current_directory, overrides, settings_location, variable};
use crate::library;
use crate::memory::give_back;
use crate::outbound::{self, Calling};
use crate::proxy;
use crate::rebuild_index::{items, rebuild_status, refuse_invalid};
use crate::report::{ExitStatus, render};
use crate::repository::{git_status, problem_lines, repositories, token_environment};
use crate::secret::{key_source, secrets_status};
use crate::sitemap;
use crate::tell::Teller;
use crate::validate::detail;

/// The most memory that rendered content is kept in, in bytes. More would take an idle server over its
/// 50 MB (specs/025-theme-runtime research R20).
const RENDERED_BYTES: usize = 4 * 1024 * 1024;

/// The most memory that cleaned snippets of plugins are kept in, in bytes
/// (specs/026-plugin-response-proposals research R6).
const SNIPPET_BYTES: usize = 1024 * 1024;

/// The built-in pages, which show a site when no theme does (specs/025-theme-runtime research R19).
pub const PAGES: [(&str, &str); 7] = [
    ("layout", include_str!("../pages/layout.html")),
    ("item", include_str!("../pages/item.html")),
    ("listing", include_str!("../pages/listing.html")),
    ("search", include_str!("../pages/search.html")),
    ("not-found", include_str!("../pages/not-found.html")),
    ("feed.rss.xml", include_str!("../pages/feed.rss.xml")),
    ("feed.atom.xml", include_str!("../pages/feed.atom.xml")),
];

/// The index as a server reads it.
pub type Index = <SiteIndex as IndexStore>::Index;

/// The extensions of the site, ready to be invoked.
type Extensions = LoadedExtensions<PreparedModule, Compiled>;

/// What runs the extensions' handlers of events.
pub type Bus = EventBus<
    WasmSandbox,
    MemoryStates,
    OtelMetrics,
    Insertions,
    MemorySnippets,
    Compiled,
    OutboundServices,
>;

/// The site as this server answers from it.
pub type Site = ServedSite<
    Index,
    CommitFiles,
    MemoryItems,
    Markdown,
    OtelMetrics,
    WasmSandbox,
    MemoryStates,
    Templates,
    SiteSitemap,
    FairPlaces,
>;

/// `whisper serve`.
pub fn run(args: &ServeArgs, metrics: &OtelMetrics) -> ExitStatus {
    let (Ok(status) | Err(status)) = settings(args, metrics).and_then(|settings| {
        let alone = only_server(args.format, &settings)?;
        let ready = prepare((args.format, mode(args)), &settings, metrics)?;
        let minute = Duration::from_millis(args.minute.get().into());
        let status = serve(args.format, ready, minute, metrics);
        drop(alone);
        Ok(status)
    });
    status
}

/// The places for searches and feeds on this machine.
fn places() -> FairPlaces {
    let processors = available_parallelism().unwrap_or(NonZero::<usize>::MIN);
    FairPlaces::new(CostlyPlaces::new(processors))
}

/// The lock that only one server of a site directory has. The system frees it when the process ends,
/// however it ends.
fn only_server(format: ReportFormat, settings: &InstanceSettings) -> Result<File, ExitStatus> {
    let path = settings.site_directory().path();
    fs::create_dir_all(path)
        .and_then(|()| File::create(path.join("serve.lock")))
        .map_err(TryLockError::Error)
        .and_then(|lock| lock.try_lock().map(|()| lock))
        .map_err(|error| {
            let (status, reason, message) = match error {
                TryLockError::WouldBlock => (
                    ExitStatus::TemporaryFailure,
                    "in_use",
                    "another server is running on this site directory; stop it, or give this one a \
                     site directory of its own"
                        .to_owned(),
                ),
                TryLockError::Error(error) => (
                    ExitStatus::CannotCreate,
                    "unwritable",
                    format!("cannot write to {}: {error}", path.display()),
                ),
            };
            refuse(format, reason, &format!("error: {message}\n"), &message);
            status
        })
}

/// How the server shows what plugins do.
const fn mode(args: &ServeArgs) -> Mode {
    if args.development {
        Mode::Development {
            dry_run: args.dry_run,
        }
    } else {
        Mode::Serving
    }
}

/// The instance's settings, with the options and variables of `whisper serve`.
fn settings(args: &ServeArgs, metrics: &OtelMetrics) -> Result<InstanceSettings, ExitStatus> {
    let base = current_directory();
    let location =
        settings_location(args.instance.settings.as_deref(), &base).map_err(|error| {
            refuse(
                args.format,
                "no_settings",
                &render(&error),
                &error.to_string(),
            );
            ExitStatus::Usage
        })?;
    let text = |name| variable(name).map(|value| value.to_string_lossy().into_owned());
    let overrides = Overrides {
        listen: args
            .listen
            .map(|address| address.to_string())
            .or_else(|| text("WHISPER_LISTEN")),
        environment: args
            .environment
            .as_ref()
            .map(ToString::to_string)
            .or_else(|| text("WHISPER_ENVIRONMENT")),
        ..overrides(&args.instance, base)
    };
    load_settings(&TomlFiles, metrics, &location, &overrides)
        .map_err(|invalid| refuse_invalid(args.format, &invalid, "configuration"))
}

/// A server that listens, and the site it will answer from.
struct Ready {
    server: Server,
    site: Site,
    trusted_proxies: TrustedProxies,
    announcement: Announcement,
    /// What keeps the certificate, and what its first step did.
    keeper: Option<(Keeper, Step)>,
    /// The loaded extensions, which stay loaded for as long as the server runs.
    events: Bus,
    /// What keeps the content in step with the repository.
    source: Source,
    /// What gets something from the remote of the repository.
    remote: Remote,
    /// What says when to do so, if the server takes notices.
    told: Option<Told>,
}

/// What is told once the site is served.
pub struct Announcement {
    format: ReportFormat,
    way: &'static str,
    mode: Mode,
    /// Whom a certificate may have to be waited for from.
    authority: String,
    url: String,
    address: SocketAddr,
    state: ServedState,
    index: IndexUse,
    /// The theme that shows the site, and the installed extensions, as JSON has them.
    theme: Value,
    proxy: Value,
    extensions: Value,
    /// Whose notices are taken, and where, if any are.
    notices: Value,
    /// Why search engines are asked not to list the site, and which environment they may list.
    kept_out: Option<KeptOut>,
    public: String,
}

impl Announcement {
    /// Says that the site is served, with `certificate` if it is encrypted here.
    pub fn tell(&self, certificate: Option<&CertificateFacts>) {
        print(&match self.format {
            ReportFormat::Human => {
                let certificate = certificate.map_or_else(String::new, |facts| {
                    format!(
                        "certificate {}, by {}, until {}\n",
                        facts.names().join(", "),
                        facts.issuer(),
                        facts.not_after()
                    )
                });
                let (url, fingerprint) = (&self.url, &self.state.fingerprint);
                let mode = match self.mode {
                    Mode::Serving => "",
                    Mode::Development { dry_run: false } => {
                        "development answers show what plugins do\n"
                    }
                    Mode::Development { dry_run: true } => {
                        "development dry run: answers show what plugins would do\n"
                    }
                };
                let engines = self.search_engines();
                format!(
                    "{certificate}{mode}{engines}serving     {url}  fingerprint {fingerprint}\n"
                )
            }
            ReportFormat::Json => format!("{}\n", self.json(certificate)),
        });
    }

    /// The line that says whether search engines may list the site.
    fn search_engines(&self) -> String {
        let (public, environment) = (&self.public, &self.state.environment);
        let reason = match self.kept_out {
            None => return "search engines  may list this site\n".to_owned(),
            Some(KeptOut::Setting) => "`discovery.search_engines` is `false`".to_owned(),
            Some(KeptOut::Environment) => {
                format!("this is `{environment}`, and the public environment is `{public}`")
            }
        };
        format!("search engines  are asked not to list this site: {reason}\n")
    }

    /// Says that the site is not served yet. The log tells why when it takes long.
    fn wait(&self) {
        if self.format == ReportFormat::Human {
            let authority = &self.authority;
            print(&format!("waiting     for a certificate from {authority}\n"));
        }
    }

    fn json(&self, certificate: Option<&CertificateFacts>) -> Value {
        json!({
            "outcome": "serving",
            "way": self.way,
            "url": self.url,
            "address": self.address.to_string(),
            "environment": self.state.environment.as_str(),
            "commit": self.state.commit.as_str(),
            "fingerprint": self.state.fingerprint.to_string(),
            "certificate": certificate.map(|facts| json!({
                "names": facts.names(),
                "issuer": facts.issuer(),
                "ends": facts.not_after().to_string(),
            })),
            "index": index_word(self.index),
            "mode": match self.mode {
                Mode::Serving => "serving",
                Mode::Development { dry_run: false } => "development",
                Mode::Development { dry_run: true } => "dry-run",
            },
            "theme": self.theme,
            "proxy": self.proxy,
            "extensions": self.extensions,
            "notices": self.notices,
            "kept_out": self.kept_out.map(KeptOut::as_str),
        })
    }
}

/// Does everything that must succeed before the server answers; listening comes last.
fn prepare(
    (format, mode): (ReportFormat, Mode),
    settings: &InstanceSettings,
    metrics: &OtelMetrics,
) -> Result<Ready, ExitStatus> {
    let repositories =
        repositories(settings).map_err(|error| refuse_start(format, &StartError::Git(error)))?;
    let directory = settings.site_directory();
    let store = FileSecretsStore::new(directory.path());
    let keys = key_source(settings);
    let named = settings.server().environment.as_ref();
    let mut used = IndexUse::Built;
    let Started {
        index,
        site,
        state,
        mut extensions,
        library,
        icon,
        policy,
    } = start(
        &StartPorts {
            repositories: &repositories,
            verifier: &SshSignatures,
            files: &TomlFiles,
            engine: &CedarEngine,
            formats: Formats {
                front_matter: &DocumentFrontMatter,
                markup: &Markdown,
            },
            modules: &WasmModules::default(),
            sandbox: &WasmSandbox::default(),
            store: &SiteIndex::new(directory.index()),
            metrics,
            templates: &Templates,
        },
        settings,
        |environments: Option<&Environments>| {
            SecretCredentials::new(
                &store,
                &keys,
                metrics,
                token_environment(named, environments),
            )
        },
        |step| {
            if let StartStep::Content { index, .. } = step {
                used = index;
            }
            tell(format, &step);
        },
    )
    .map_err(|error| refuse_start(format, &error))?;
    let files = media_files(format, directory, &state.commit)?;
    let named = site.theme().cloned();
    let registered = endpoints(&extensions, &state.environment, (&store, &keys), metrics);
    let origin = site.base_address().origin();
    let secrets = (&state.environment, &store, &keys);
    let table = service_table(&extensions);
    let proxy = proxy::proxy(settings, !table.is_empty(), secrets, metrics);
    let (service_keys, services) = outbound::services(&table, secrets, proxy.as_ref(), metrics);
    if format == ReportFormat::Human {
        print(&(proxy::line(proxy.as_ref()) + &endpoints_lines(&registered, &origin)));
        print(&(services_lines(&extensions, &service_keys) + &settings_lines(&extensions)));
    }
    let told = extensions_json(&extensions, &registered, &origin, &service_keys);
    let told = (theme_json(named.as_ref(), &extensions), told);
    let discovery = discovery(directory, (&site, icon), &state, (&index, &extensions));
    let themes = themes(named.as_ref(), &mut extensions, site.base_address());
    let proposing = proposing(mode, &site, themes.active.as_ref());
    let site = ServedSite {
        index,
        site,
        components: std::mem::take(&mut extensions.components),
        library,
        about: AboutSite::default(),
        files,
        rendered: MemoryItems::new(RENDERED_BYTES),
        markup: Markdown,
        metrics: metrics.clone(),
        places: Arc::new(places()),
        themes: Arc::new(themes),
        discovery,
        state: state.clone(),
        since: Timestamp::now(),
    };
    let events = EventBus::new(
        WasmSandbox::default(),
        MemoryStates::default(),
        metrics.clone(),
        extensions,
        proposing,
    )
    .with_endpoints(WasmSandbox::default(), registered)
    .with_sitemap(WasmSandbox::default())
    .with_services(services);
    let notices = notices(format, settings, (&site, &state), metrics)?;
    let source = source(settings, (repositories, policy.set), &state.commit, metrics);
    open(
        (format, mode),
        settings,
        (site, source, notices),
        ((state, used, told), events),
        (store, keys, proxy),
    )
}

/// What keeps the content in step with the repository that `settings` name. The server started with this `commit`, whose
/// policy this is.
fn source(
    settings: &InstanceSettings,
    (repositories, policy): (GixRepositories, PolicySet),
    commit: &CommitId,
    metrics: &OtelMetrics,
) -> Source {
    let directory = settings.site_directory();
    Source {
        repositories,
        directory: directory.clone(),
        // Every start needs one: without, it was refused.
        trusted: settings.trusted_commit().unwrap_or(commit).clone(),
        store: SiteIndex::new(directory.index()),
        policy,
        metrics: metrics.clone(),
    }
}

/// Whose notices are taken on the site at `origin`, if any are, as docs/schemas/serve.schema.json describes it.
fn notices_json(from: Option<NoticeSender>, origin: &str) -> Value {
    from.map_or(
        Value::Null,
        |from| json!({ "from": from.as_str(), "address": format!("{origin}{NOTICE_ADDRESS}") }),
    )
}

/// What takes the notices that `settings` ask for, and where they arrive. The server has this `site`
/// in this `state`.
///
/// # Errors
///
/// When there is no secret to prove them with, or one that could be guessed.
fn notices(
    format: ReportFormat,
    settings: &InstanceSettings,
    (site, state): (&Site, &ServedState),
    metrics: &OtelMetrics,
) -> Result<Option<(Notices, Told)>, ExitStatus> {
    let Some(from) = settings.server().notices else {
        return Ok(None);
    };
    let environment = &state.environment;
    let store = FileSecretsStore::new(settings.site_directory().path());
    let keys = key_source(settings);
    let key = notice_key(&store, &keys, metrics, environment, from).map_err(|error| {
        let help = format!(
            "store the secret that {from} has for this with `whisper secret set {} --environment \
             {environment}`, or remove `[server.notices]` from the settings",
            SecretName::notice()
        );
        let text = format!("{}  = help: {help}\n", render(&error));
        refuse(format, "notice_secret", &text, &error.to_string());
        secrets_status(&error)
    })?;
    if format == ReportFormat::Human {
        let origin = site.site.base_address().origin();
        print(&format!(
            "notices     from {from}, at {origin}{NOTICE_ADDRESS}\n"
        ));
    }
    Ok(Some(Told::by(key)))
}

/// The remote that `settings` name, of a server that serves this `site` and keeps it in step with this `source`.
fn remote(settings: &InstanceSettings, site: &Site, source: &Source) -> Remote {
    let directory = &source.directory;
    Remote {
        repositories: source.repositories.clone(),
        path: directory.repository(),
        source: settings.repository().cloned(),
        environments: site.site.environments().clone(),
        environment: site.state.environment.clone(),
        store: FileSecretsStore::new(directory.path()),
        keys: key_source(settings),
        metrics: source.metrics.clone(),
    }
}

/// The media files and assets of `commit` in the site's `directory`.
fn media_files(
    format: ReportFormat,
    directory: &SiteDirectory,
    commit: &CommitId,
) -> Result<CommitFiles, ExitStatus> {
    let folders = (&directory.repository(), &directory.media_cache());
    CommitFiles::open(folders.0, commit, folders.1).map_err(|error| {
        // The repository was read a moment ago, so it is the folder that cannot be used.
        refuse(format, "unwritable", &render(&error), &error.to_string());
        ExitStatus::CannotCreate
    })
}

/// What crawlers and browsers get of `site` with its `icon` in its environment, whose sitemap is in its `directory`. The
/// site has the content of this `index` and these `extensions`.
fn discovery(
    directory: &SiteDirectory,
    (site, icon): (&SiteConfiguration, Option<SiteIcon>),
    ServedState { environment, .. }: &ServedState,
    (index, extensions): (&Index, &Extensions),
) -> ServedDiscovery<SiteSitemap> {
    let sources = Sources {
        site,
        environment,
        extensions: &extensions.fingerprint(),
        content: &index.build().digest,
        version: env!("CARGO_PKG_VERSION"),
    };
    let served = ServedDiscovery::new(
        SiteSitemap::new(&SiteIndex::new(directory.index())),
        sources.key(),
        (site, &extensions.crawler_rules()),
        environment,
    );
    served.with_icon(icon)
}

/// What shows the site at `base`: the theme that it `named`, taken from its `extensions`, or the
/// built-in pages.
fn themes(
    named: Option<&ExtensionId>,
    extensions: &mut Extensions,
    base: &domain::configuration::BaseAddress,
) -> Themes<WasmSandbox, MemoryStates, Templates> {
    Themes {
        sandbox: WasmSandbox::default(),
        states: MemoryStates::default(),
        engine: Templates,
        active: named.and_then(|named| ActiveTheme::of(extensions, named, base)),
        built_in: BuiltInPages::compile(&Templates, &PAGES),
        began: Instant::now(),
    }
}

/// The endpoints that `extensions` may have, with the secrets of `environment` that their proofs need.
/// Warns of those that are not there: such an endpoint is not available.
fn endpoints(
    extensions: &Extensions,
    environment: &EnvironmentName,
    (store, keys): (&FileSecretsStore, &AnyKeySource),
    metrics: &OtelMetrics,
) -> Registered {
    let table = endpoint_table(extensions);
    let reader = TrustedReader::EndpointProofs;
    let (proofs, warnings) = take_secrets(&table, |name| {
        read_secret(store, keys, metrics, reader, environment, name)
    });
    for warning in &warnings {
        warn(&secret_text(warning, environment));
    }
    Registered::new(table, proofs)
}

/// The endpoints that are `registered` on the site at `origin`, each with what callers need, and
/// whether the server has it.
fn endpoints_lines(registered: &Registered, origin: &str) -> String {
    let plugins = registered.table().plugins().iter();
    let plugins = plugins.filter(|(_, endpoints)| !endpoints.is_empty());
    let lines = plugins.map(|(id, endpoints)| {
        let state = |name: &_| {
            if registered.has_secret(id, name) {
                ""
            } else {
                ", which is not there"
            }
        };
        format!(
            "endpoints   {id}\n{}",
            lines(id, endpoints, Some(origin), state)
        )
    });
    lines.collect::<Vec<_>>().concat()
}

/// The same as docs/schemas/serve.schema.json describes it.
fn endpoints_json(registered: &Registered, origin: &str) -> Value {
    let plugins = registered.table().plugins().iter();
    let all = plugins.flat_map(|(id, endpoints)| {
        let all = endpoints.all().iter();
        all.map(move |(name, endpoint)| {
            let available = endpoint.proof().is_none() || registered.has_secret(id, name);
            let mut one = json(id, (name, endpoint), Some(origin));
            one.as_object_mut().into_iter().for_each(|one| {
                one.insert("extension".to_owned(), json!(id.to_string()));
                one.insert("available".to_owned(), json!(available));
            });
            one
        })
    });
    all.collect()
}

/// The services that the loaded plugins declare, each with what the site grants, and whether the server
/// has its key.
fn services_lines(found: &Extensions, keys: &ServiceKeys) -> String {
    let plugins = found.loaded.iter();
    let plugins = plugins.filter(|one| !one.package.manifest().services.is_empty());
    let lines = plugins.map(|one| {
        let (id, granted) = (one.id(), one.access.services());
        let state = |host: &_| {
            if granted.get(host).is_none() || keys.has(id, host) {
                ""
            } else {
                ", which is not there"
            }
        };
        let services = &one.package.manifest().services;
        let lines = services::lines(id, services, Some(granted), state);
        format!("services    {id}\n{lines}")
    });
    lines.collect::<Vec<_>>().concat()
}

/// The same as docs/schemas/serve.schema.json describes it.
fn services_json(found: &Extensions, keys: &ServiceKeys) -> Value {
    let all = found.loaded.iter().flat_map(|one| {
        let (id, granted) = (one.id(), one.access.services());
        let all = one.package.manifest().services.all().iter();
        all.map(move |(host, service)| {
            let has_key = service.key().is_none() || keys.has(id, host);
            let mut json = services::json(id, (host, service), Some(granted));
            json.as_object_mut().into_iter().for_each(|json| {
                let available = granted.get(host).is_some() && has_key;
                json.insert("extension".to_owned(), json!(id.to_string()));
                json.insert("available".to_owned(), json!(available));
            });
            json
        })
    });
    all.collect()
}

/// The settings that the loaded extensions declare, each with where its value comes from.
fn settings_lines(found: &Extensions) -> String {
    settings::lines_of_all(with_settings(found))
}

/// The manifest of each extension that is used, with where its settings come from: those that are loaded, and
/// the child theme that shows the site.
fn with_settings(found: &Extensions) -> impl Iterator<Item = (&Manifest, &CheckedSettings)> {
    let loaded = found.loaded.iter().map(|one| (&one.package, &one.sources));
    let child = found.child.iter().map(|one| (&one.package, &one.sources));
    let all = loaded.chain(child);
    all.map(|(package, sources)| (package.manifest(), sources))
}

/// The same as docs/schemas/serve.schema.json describes it.
fn settings_json(found: &Extensions) -> Value {
    let all = with_settings(found).flat_map(|(manifest, sources)| {
        let id = manifest.id().to_string();
        let all = settings::json_of(manifest, Some(sources));
        all.into_iter().map(move |mut json| {
            json.as_object_mut().into_iter().for_each(|json| {
                json.insert("extension".to_owned(), json!(id));
            });
            json
        })
    });
    all.collect()
}

/// What the operator is told of an endpoint without its secret for `environment`, and what they can do.
fn secret_text(warning: &SecretWarning, environment: &EnvironmentName) -> String {
    let SecretWarning {
        plugin,
        endpoint,
        secret,
        problem,
    } = warning;
    let problem = match problem {
        SecretProblem::Unread(error) => error.to_string(),
        SecretProblem::Unfit(error) => format!("the secret `{secret}` {error}"),
    };
    format!(
        "warning: the endpoint `{endpoint}` of {plugin} is not available, as it cannot check proofs: \
         {problem}\n  = help: store the secret with `whisper secret set {secret} --environment \
         {environment}`, and start the server again\n"
    )
}

/// What proposals for `site`, which `theme` shows, are checked and judged with.
fn proposing(
    mode: Mode,
    site: &SiteConfiguration,
    theme: Option<&ActiveTheme<PreparedModule, Compiled>>,
) -> Proposing<Insertions, MemorySnippets> {
    Proposing {
        rules: theme.map(|theme| theme.accepts().clone()),
        locations: theme.map_or_default(|theme| theme.templates_said().locations.clone()),
        placed: theme
            .map_or_default(|theme| site.regions().of_plugins(&theme.templates_said().regions)),
        base: site.base_address().clone(),
        html: site.html().clone(),
        mode,
        markup: Insertions,
        snippets: MemorySnippets::new(SNIPPET_BYTES),
    }
}

/// Finds the way to serve `site`, with its certificate if it needs one, and listens.
fn open(
    (format, mode): (ReportFormat, Mode),
    settings: &InstanceSettings,
    (site, source, notices): (Site, Source, Option<(Notices, Told)>),
    ((state, index, (theme, extensions)), events): ((ServedState, IndexUse, (Value, Value)), Bus),
    (store, keys, proxy): (FileSecretsStore, AnyKeySource, Option<OutboundProxy>),
) -> Result<Ready, ExitStatus> {
    let base_address = site.site.base_address();
    let way = ServingWay::of(settings.server(), base_address)
        .map_err(|problems| refuse_way(format, &problems))?;
    // A proxy on this machine may be there for others.
    let proxied = settings.server().behind_proxy;
    let own = matches!(way, ServingWay::SameMachine { .. }) && !proxied;
    if mode.traces() && !own {
        return Err(refuse_development(format));
    }
    let certificates = ServingCertificates::default();
    let keeper = if let ServingWay::Encrypted {
        source,
        hosts,
        http_listen,
        ..
    } = &way
    {
        let kept = KeptFor {
            hosts: hosts.clone(),
            http: http_listen.is_some(),
            environment: state.environment.clone(),
            store: Arc::new(store),
            keys: Arc::new(keys),
        };
        Keeper::start(source, kept, proxy.as_ref(), &certificates, &site.metrics)
            .map(Some)
            .map_err(|error| refuse_certificate(format, &error))?
    } else {
        None
    };
    let authority = match &settings.server().certificate {
        Some(CertificateSource::Automatic(automatic)) => automatic.authority.as_str().to_owned(),
        _ => String::new(),
    };
    let (way, listening) = listening(way, certificates);
    let server = Server::bind(listening).map_err(|error| {
        let help = "stop the program that uses it, or choose another with --listen, \
                    WHISPER_LISTEN, or `listen` under `[server]` in the instance settings\n";
        let text = format!("{}{help}", render(&error));
        refuse(format, "address_unavailable", &text, &error.to_string());
        ExitStatus::Unavailable
    })?;
    let (server, told) = match notices {
        Some((notices, told)) => (server.taking(notices), Some(told)),
        None => (server, None),
    };
    let address = server.address();
    let url = if keeper.is_some() {
        base_address.as_str().to_owned()
    } else {
        format!("http://{address}/")
    };
    let origin = base_address.origin();
    let kept_out = site.discovery.kept_out();
    let public = site.site.public_environment();
    let public = public.map_or_default(ToString::to_string);
    let remote = remote(settings, &site, &source);
    Ok(Ready {
        server,
        site,
        trusted_proxies: settings.server().trusted_proxies.clone(),
        announcement: Announcement {
            format,
            way,
            mode,
            authority,
            url,
            address,
            state,
            index,
            theme,
            proxy: proxy::report(proxy.as_ref()),
            extensions,
            notices: notices_json(settings.server().notices, &origin),
            kept_out,
            public,
        },
        keeper,
        events,
        source,
        remote,
        told,
    })
}

/// The name of `way`, and where a server listens for it.
fn listening(way: ServingWay, certificates: ServingCertificates) -> (&'static str, Listening) {
    match way {
        ServingWay::SameMachine { listen } => ("same_machine", Listening::SameMachine(listen)),
        ServingWay::BehindProxy { listen, .. } => ("behind_proxy", Listening::BehindProxy(listen)),
        ServingWay::Encrypted {
            listen,
            http_listen,
            source,
            hosts,
        } => (
            match source {
                CertificateSource::Own { .. } => "own_certificate",
                CertificateSource::Automatic(_) => "automatic_certificate",
            },
            Listening::Encrypted {
                listen,
                http: http_listen,
                hosts,
                certificates,
            },
        ),
    }
}

/// Reports why the settings describe no way to serve.
fn refuse_way(format: ReportFormat, problems: &[WayProblem]) -> ExitStatus {
    let reason = problems.first().map_or("invalid", |problem| problem.kind());
    let text: String = problems.iter().map(render).collect();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    refuse(format, reason, &text, &messages.join("; "));
    ExitStatus::InvalidConfiguration
}

/// Reports that others could see what a developer is shown.
fn refuse_development(format: ReportFormat) -> ExitStatus {
    let message = "in development mode, answers show which plugins the site has and what they do, and \
                   this server is not only for this machine";
    let help = "listen for this machine only, such as at `127.0.0.1:8080`, without a certificate and \
                without `behind_proxy`; or leave out --development";
    let text = format!("error: {message}\n  = help: {help}\n");
    refuse(format, "development_exposed", &text, message);
    ExitStatus::InvalidConfiguration
}

/// Reports why there is no certificate to serve with, and none can be obtained.
fn refuse_certificate(format: ReportFormat, error: &NoCertificate) -> ExitStatus {
    refuse(format, error.reason(), &render(error), &error.to_string());
    error.status()
}

/// Answers visitors until the server is asked to stop, and looks each `minute` whether the content changed.
fn serve(
    format: ReportFormat,
    ready: Ready,
    minute: Duration,
    metrics: &OtelMetrics,
) -> ExitStatus {
    let Ready {
        server,
        site,
        trusted_proxies,
        announcement,
        keeper,
        events,
        source,
        remote,
        told,
    } = ready;
    let events = Arc::new(events);
    let calling = Calling::start(&events);
    // Before the first request is answered (specs/022-event-bus-phases research R10).
    events.started(&site.state.commit, &site.reading(None, Timestamp::now()));
    match keeper {
        None => announcement.tell(None),
        Some((keeper, first)) => {
            let waiting = if let Some(facts) = &first.in_use {
                announcement.tell(Some(facts));
                None
            } else {
                announcement.wait();
                Some(announcement)
            };
            keeper.keep(first.next, waiting);
        }
    }
    let rules = IngressRules {
        trusted_proxies,
        rate_limit: site.site.rate_limit(),
        cors: site.site.cors().clone(),
        base_address: site.site.base_address().clone(),
        kept_out: site.discovery.kept_out().is_some(),
    };
    let site = LiveSite::new(Arc::new(site));
    let sitemap = SiteSitemap::new(&source.store);
    sitemap::keep((site.clone(), &events), sitemap, metrics.clone());
    let teller = Teller {
        site: site.clone(),
        events: Arc::clone(&events),
        directory: source.directory.clone(),
        repositories: source.repositories.clone(),
        minute,
        metrics: metrics.clone(),
    };
    teller.start();
    let brought = follow(site.clone(), source, minute);
    let remote = Arc::new(remote);
    remote.ask();
    if let Some(told) = told {
        remote.follow(told, minute, brought);
    }
    give_back();
    let stopped = server.run(
        Limits::default(),
        rules,
        site,
        events,
        Timestamp::now,
        metrics.clone(),
    );
    calling.stop();
    if format == ReportFormat::Human {
        print(&stopped_line(stopped));
    }
    ExitStatus::Success
}

/// What is said after a stop.
fn stopped_line(stopped: Stopped) -> String {
    match stopped.closed {
        0 => "stopped\n".to_owned(),
        closed => format!("stopped; connections closed before they were finished: {closed}\n"),
    }
}

const fn index_word(index: IndexUse) -> &'static str {
    match index {
        IndexUse::Reused => "reused",
        IndexUse::Updated => "updated",
        IndexUse::Built => "built",
    }
}

/// Says that `step` is done, or what it warns of.
fn tell(format: ReportFormat, step: &StartStep<'_, PreparedModule, Compiled>) {
    let line = match step {
        StartStep::Warning(warning) => {
            warn(&warning_text(warning));
            return;
        }
        StartStep::Repository {
            environment,
            branch,
            commit,
        } => format!("repository  {environment}  {branch}  {}\n", commit.short()),
        StartStep::Integrity => "integrity   no problems\n".to_owned(),
        // The content is checked with the configuration, and the next line tells of both.
        StartStep::Configuration => return,
        StartStep::Extensions(found) => match extensions_line(found) {
            Some(line) => line,
            None => return,
        },
        StartStep::Theme { named, extensions } => theme_line(*named, extensions),
        StartStep::Content { build, index } => {
            format!("index       {}, {}\n", index_word(*index), items(build))
        }
    };
    if format == ReportFormat::Human {
        print(&line);
    }
}

/// That widgets cannot be shown, each `unshown` with the setting that is wrong, and why.
fn unshown_text(unshown: &[(String, WhyNotShown)]) -> String {
    let unshown = unshown
        .iter()
        .map(|(setting, why)| format!("`{setting}` ({why})"));
    let unshown: Vec<_> = unshown.collect();
    format!(
        "warning: a widget cannot be shown: {}; everything else is shown, and `whisper validate` tells more\n",
        unshown.join(", ")
    )
}

/// What the operator is told of `warning`, and what they can do.
fn warning_text(warning: &StartWarning) -> String {
    match warning {
        StartWarning::Refused(update) => format!(
            "warning: {} ({}): {}; `whisper pull` tells more\n",
            update.environment,
            update.branch,
            refusal_text(update)
        ),
        StartWarning::EventsLeftOut(left) => {
            let events: Vec<_> = left.events.iter().map(|event| event.as_str()).collect();
            let needed: BTreeSet<_> = left
                .events
                .iter()
                .filter_map(|event| event.needs())
                .collect();
            let needed: Vec<_> = needed.iter().map(|one| format!("`{one}`")).collect();
            format!(
                "warning: the extension {} does not get {}, as the policy does not grant it {}; \
                 `whisper validate` tells how to grant it\n",
                left.extension,
                events.join(", "),
                needed.join(", ")
            )
        }
        StartWarning::PluginEventLeftOut(unfit) => {
            format!("warning: {unfit}; `whisper validate` tells more\n")
        }
        StartWarning::Theme { theme, why } => {
            let why = match why {
                NotShown::NotInstalled => "is not installed",
                NotShown::NotATheme => "is a plugin",
                NotShown::Refused => "is not loaded",
            };
            format!(
                "warning: the theme {theme} {why}, so the site is shown on the built-in pages; \
                 `whisper validate` tells more\n"
            )
        }
        StartWarning::Settings(problem) => format!(
            "warning: {}: {} ({}); `whisper validate` tells more\n",
            problem.file.display(),
            problem.message,
            problem.code
        ),
        StartWarning::SettingsNotInstalled(notice) => format!(
            "warning: {}: {}; `whisper validate` tells more\n",
            notice.file.display(),
            notice.message
        ),
        StartWarning::MenusLeadNowhere(missing) => {
            let missing: Vec<_> = missing
                .iter()
                .map(|(setting, to)| format!("`{setting}` (`{to}`)"))
                .collect();
            format!(
                "warning: a menu leads to something that is not there: {}; it is shown without that, and \
                 `whisper validate` tells more\n",
                missing.join(", ")
            )
        }
        StartWarning::ComponentsNotShown(uses) => {
            format!("warning: {}", component::not_shown(*uses))
        }
        StartWarning::LibraryNotUsable(one) => format!("warning: {}", library::not_usable(one)),
        StartWarning::WidgetsNotShown(unshown) => unshown_text(unshown),
        StartWarning::RoutesHidden { theme, routes } => {
            let routes: Vec<_> = routes.iter().map(|route| format!("`{route}`")).collect();
            format!(
                "warning: visitors do not get to {} of the theme {theme}, as the site has something \
                 else there; `whisper validate` tells more\n",
                routes.join(", ")
            )
        }
        StartWarning::Extension(package) => {
            let what = if package.place == EXTENSIONS_DIRECTORY {
                "something in the folder extensions".to_owned()
            } else {
                format!("the extension {}", package.place)
            };
            let more = match package.reason {
                // That command runs nothing, so it cannot tell why something does not start.
                ProblemCode::FailedStart => "; the site is served without it\n".to_owned(),
                // The lines that would grant it.
                ProblemCode::CapabilityNotGranted => {
                    let help = package.help().map(|help| detail("help", help));
                    format!("\n{}", help.unwrap_or_default())
                }
                _ => "; `whisper validate` tells more\n".to_owned(),
            };
            format!(
                "warning: {what} is not loaded: {} ({}){more}",
                package.message(),
                package.reason
            )
        }
    }
}

/// The events that `extension` of `found` was registered for, in their order.
fn registered(found: &Extensions, extension: &ExtensionId) -> Vec<&'static str> {
    let subscriptions = subscriptions(found);
    let events = EventName::ALL.iter().copied();
    events
        .filter(|event| subscriptions.handlers(*event).contains(extension))
        .map(EventName::as_str)
        .collect()
}

/// The events of other plugins that those of `found` get, each with its subscribers in the order in
/// which they are told, and whether these hear of visitors' requests.
fn plugin_events(found: &Extensions) -> Vec<(String, Vec<Subscriber>)> {
    let subscriptions = subscriptions(found);
    let emits = found.loaded.iter().flat_map(|one| {
        let manifest = one.package.manifest();
        let names = manifest.emits.keys().cloned();
        names.map(|name| PluginEventName::new(manifest.id().clone(), name))
    });
    emits
        .map(|event| {
            (
                event.to_string(),
                subscriptions.subscribers(&event).to_vec(),
            )
        })
        .filter(|(_, subscribers)| !subscribers.is_empty())
        .collect()
}

/// The theme that shows a site.
struct ShownTheme<'a> {
    version: &'a ExtensionVersion,
    /// Its parent, if it has one, whose code runs.
    parent: Option<&'a (ExtensionId, ExtensionVersion)>,
    routes: &'a Routes,
    /// What it says of its templates, among it where it can show menus and widgets, those of the parent included.
    said: &'a Said,
    /// How many assets there are, those of the parent included.
    assets: usize,
}

/// The theme `named` of `found`, if it is loaded and is one.
fn shown<'a>(named: Option<&ExtensionId>, found: &'a Extensions) -> Option<ShownTheme<'a>> {
    let named = named?;
    let code = &found.showing(named)?.package;
    let routes = code.manifest().routes.as_ref()?;
    let child = found.child.as_ref().map(|child| &child.theme);
    let child = child.filter(|child| child.child.0 == *named);
    let assets = code.files().iter();
    let assets = assets.filter(|(path, _)| path.role() == Some(FileRole::Asset));
    Some(ShownTheme {
        version: child.map_or(&code.manifest().version, |child| &child.child.1),
        parent: child.map(|child| &child.code),
        routes,
        said: child.map_or(&code.manifest().templates, |child| &child.said),
        assets: child.map_or_else(|| assets.count(), |child| child.assets.iter().count()),
    })
}

/// How the site is shown: through the theme `named`, or on the built-in pages.
fn theme_line(named: Option<&ExtensionId>, found: &Extensions) -> String {
    match (named, shown(named, found)) {
        (Some(named), Some(theme)) => {
            let parent = theme.parent.map_or_default(|(parent, version)| {
                format!(", with its parent {parent} {version}")
            });
            format!(
                "theme       {named} {}{parent}; routes {}; assets {}\n{}",
                theme.version,
                theme.routes.all().len(),
                theme.assets,
                places::lines_of(theme.said)
            )
        }
        (Some(named), None) => {
            format!("theme       {named}, not loaded; the built-in pages are shown\n")
        }
        (None, _) => "theme       none; the built-in pages are shown\n".to_owned(),
    }
}

/// The same as docs/schemas/serve.schema.json describes it.
fn theme_json(named: Option<&ExtensionId>, found: &Extensions) -> Value {
    let shown = shown(named, found);
    let shown = shown.as_ref();
    let routes = shown.map_or_default(|theme| theme.routes.all());
    let places = |of: fn(&Said) -> &Locations| {
        shown.map_or_else(|| json!([]), |theme| places::json_of(of(theme.said).all()))
    };
    let state = match (named, shown) {
        (_, Some(_)) => "active",
        (Some(_), None) => "not-loaded",
        (None, None) => "none",
    };
    json!({
        "state": state,
        "id": named.map(ToString::to_string),
        "version": shown.map(|theme| theme.version.to_string()),
        "parent": shown.and_then(|theme| theme.parent).map(|(id, version)| {
            json!({ "id": id.to_string(), "version": version.to_string() })
        }),
        "routes": routes.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "locations": places(|said| &said.locations),
        "regions": places(|said| &said.regions),
    })
}

/// The extensions of `found` that are not refused, if the site has any at all.
fn extensions_line(found: &Extensions) -> Option<String> {
    let loaded: Vec<String> = found
        .loaded
        .iter()
        .map(|extension| {
            let manifest = extension.package.manifest();
            let granted = extension.access.granted().iter();
            let granted: Vec<_> = granted.map(|one| format!(" {one}")).collect();
            let events = registered(found, extension.id());
            let events = if events.is_empty() {
                String::new()
            } else {
                format!("; events {}", events.join(" "))
            };
            format!(
                "{} {} ({}){}{events}",
                manifest.id(),
                manifest.version,
                manifest.kind,
                granted.concat()
            )
        })
        .chain(found.child.iter().map(|child| {
            let (id, version) = &child.theme.child;
            format!("{id} {version} (theme, without code)")
        }))
        .chain(found.installed.iter().map(|package| {
            let manifest = package.manifest();
            format!("{} {} (theme, not used)", manifest.id(), manifest.version)
        }))
        .collect();
    match (loaded.as_slice(), found.refused.as_slice()) {
        ([], []) => None,
        ([], _) => Some("extensions  none\n".to_owned()),
        _ => Some(format!(
            "extensions  {}\n{}{}{}{}{}",
            loaded.join(", "),
            handlers_line(found),
            plugin_events_line(found),
            places::widgets_of(found.loaded.iter().map(|one| one.package.manifest())),
            component::lines_of(found.loaded.iter().map(|one| one.package.manifest())),
            library::provided_by(found.loaded.iter().map(|one| one.package.manifest())),
        )),
    }
}

/// Who handles each event in which order, if anyone handles one.
fn handlers_line(found: &Extensions) -> String {
    let handlers: Vec<_> = handlers(found)
        .into_iter()
        .map(|(event, ids)| format!("{event} {}", ids.join(" ")))
        .collect();
    if handlers.is_empty() {
        String::new()
    } else {
        format!("handlers    {}\n", handlers.join("; "))
    }
}

/// Who is told of which event of another plugin, if anyone is.
fn plugin_events_line(found: &Extensions) -> String {
    let events: Vec<_> = plugin_events(found)
        .into_iter()
        .map(|(event, subscribers)| {
            let subscribers = subscribers.iter().map(|one| {
                let only = if one.observes {
                    ""
                } else {
                    " (not during requests)"
                };
                format!(" {}{only}", one.extension)
            });
            event + &subscribers.collect::<Vec<_>>().concat()
        })
        .collect();
    if events.is_empty() {
        String::new()
    } else {
        format!("told        {}\n", events.join("; "))
    }
}

/// The handlers of each event that has any, in the order in which they run.
fn handlers(found: &Extensions) -> Vec<(&'static str, Vec<String>)> {
    let subscriptions = subscriptions(found);
    let events = EventName::ALL.iter().map(|event| {
        let ids = subscriptions.handlers(*event).iter();
        (event.as_str(), ids.map(ToString::to_string).collect())
    });
    events
        .filter(|(_, ids): &(_, Vec<_>)| !ids.is_empty())
        .collect()
}

/// `found` as docs/schemas/serve.schema.json describes it.
fn extensions_json(
    found: &Extensions,
    endpoints: &Registered,
    origin: &str,
    keys: &ServiceKeys,
) -> Value {
    let loaded: Vec<Value> = found
        .loaded
        .iter()
        .map(|extension| {
            let manifest = extension.package.manifest();
            let names = |capabilities: &BTreeSet<Capability>| -> Vec<&str> {
                capabilities.iter().map(|one| one.as_str()).collect()
            };
            json!({
                "id": manifest.id().to_string(),
                "version": manifest.version.to_string(),
                "kind": manifest.kind.as_str(),
                "package": extension.package.fingerprint().to_string(),
                "capabilities": names(extension.access.granted()),
                "denied": names(extension.access.denied()),
                "events": registered(found, extension.id()),
                "widgets": places::json_of(manifest.widgets.all()),
                "components": component::json_of(manifest),
                "media": library::json_of(manifest),
            })
        })
        .collect();
    let refused: Vec<Value> = found
        .refused
        .iter()
        .map(|package| {
            json!({
                "path": package.place,
                "reason": package.reason.as_str(),
                "message": package.message(),
            })
        })
        .collect();
    let child = found.child.iter().map(|child| &child.package);
    let installed: Vec<Value> = child
        .chain(&found.installed)
        .map(|package| {
            json!({
                "id": package.manifest().id().to_string(),
                "version": package.manifest().version.to_string(),
                "package": package.fingerprint().to_string(),
            })
        })
        .collect();
    let handlers: Vec<Value> = handlers(found)
        .into_iter()
        .map(|(event, ids)| json!({ "event": event, "extensions": ids }))
        .collect();
    let plugin_events = plugin_events(found).into_iter();
    let plugin_events = plugin_events.map(|(event, subscribers)| {
        let subscribers = subscribers.iter().map(|one| {
            json!({
                "extension": one.extension.to_string(),
                "during_requests": one.observes,
            })
        });
        json!({ "event": event, "subscribers": subscribers.collect::<Vec<_>>() })
    });
    let plugin_events: Vec<Value> = plugin_events.collect();
    json!({
        "loaded": loaded,
        "installed": installed,
        "refused": refused,
        "handlers": handlers,
        "plugin_events": plugin_events,
        "endpoints": endpoints_json(endpoints, origin),
        "services": services_json(found, keys),
        "settings": settings_json(found),
    })
}

/// Why the branch of `update` was not moved to the remote's commit.
pub fn refusal_text(update: &BranchUpdate) -> String {
    let otherwise = match update.status {
        UpdateStatus::Missing { .. } => "the remote does not have the branch any more",
        _ => "the remote's history was rewritten, so the branch was not moved",
    };
    update.refusal.as_ref().map_or_else(
        || otherwise.to_owned(),
        |refusal| {
            format!(
                "commit {} was refused, so the last verified commit before it is used: {refusal}",
                refusal.commit.short()
            )
        },
    )
}

/// Reports why the site cannot be served, as the command that checks the same thing reports it, and
/// gives that command's status.
fn refuse_start(format: ReportFormat, error: &StartError) -> ExitStatus {
    let (status, text) = match error {
        StartError::Configuration(invalid) => {
            return refuse_invalid(format, invalid, "configuration");
        }
        StartError::Policy(invalid) => return refuse_invalid(format, invalid, "policy"),
        StartError::Index(RebuildError::Invalid(invalid)) => {
            return refuse_invalid(format, invalid, "content");
        }
        StartError::Damaged(report) => (ExitStatus::InvalidInput, damage(report)),
        StartError::EnvironmentRequired { .. } => (ExitStatus::Usage, render(error)),
        StartError::Git(error) => (git_status(error), render(error)),
        StartError::Index(error) => (rebuild_status(error), render(error)),
    };
    refuse(format, error.kind(), &text, &error.to_string());
    status
}

/// The problems of `report`, and where to find what to do.
fn damage(report: &IntegrityReport) -> String {
    format!(
        "{}error: the repository is not sound; correct this, or clone it again into an empty site \
         directory, and check it with `whisper integrity`\n",
        problem_lines(report)
    )
}

/// Reports a refusal: `text` to people, or `reason` and `message` as JSON.
fn refuse(format: ReportFormat, reason: &str, text: &str, message: &str) {
    match format {
        ReportFormat::Human => warn(text),
        ReportFormat::Json => print(&format!(
            "{}\n",
            json!({ "outcome": "refused", "reason": reason, "message": message })
        )),
    }
}

/// Writes `text` to standard output at once, ignoring write failures.
fn print(text: &str) {
    let mut output = io::stdout();
    let _ = output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush());
}

/// Writes `text` to standard error, ignoring write failures.
pub fn warn(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}
