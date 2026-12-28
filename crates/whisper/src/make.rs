//! Making an instance of the site: what visitors are answered from (specs/040-blue-green-swaps research R1, R12).

use std::num::NonZero;
use std::sync::Arc;
use std::thread::available_parallelism;
use std::time::Instant;

use adapter_cache::{MemoryItems, MemorySnippets};
use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::{CommitFiles, GixRepositories, GixRepository};
use adapter_index::{SiteIndex, SiteIndexes, SiteSitemap};
use adapter_markup::{Insertions, Markdown};
use adapter_outbound::OutboundServices;
use adapter_policy::CedarEngine;
use adapter_sandbox::{FairPlaces, MemoryStates, PreparedModule, WasmSandbox};
use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_signing::SshSignatures;
use adapter_telemetry::OtelMetrics;
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::configuration::OutboundProxy;
use application::content::Formats;
use application::discovery::{ServedDiscovery, Sources};
use application::extensions::outbound::service_table;
use application::extensions::{
    EventBus, LoadedExtensions, Registered, endpoint_table, take_secrets,
};
use application::index::{ContentIndex as _, IndexStore};
use application::places::CostlyPlaces;
use application::policy::PolicyEngine;
use application::proposals::{Mode, Proposing};
use application::repository::{GitError, SiteRepositories as _};
use application::secrets::{TrustedReader, read_secret};
use application::serving::{AboutSite, MediaError, ServedSite, ServedState, StartPorts, Started};
use application::themes::{ActiveTheme, BuiltInPages, Themes};
use domain::configuration::{EnvironmentName, InstanceSettings, SiteConfiguration, SiteDirectory};
use domain::discovery::SiteIcon;
use domain::policy::{ExtensionId, PolicySet};
use jiff::Timestamp;
use serde_json::Value;

use crate::announce::{
    Voice, endpoints_lines, extensions_json, secret_text, services_lines, settings_lines,
    theme_json,
};
use crate::outbound;
use crate::proxy;
use crate::secret::key_source;

/// The most memory that rendered content is kept in, in bytes. More would take an idle server over its
/// 50 MB (specs/025-theme-runtime research R20).
pub const RENDERED_BYTES: usize = 4 * 1024 * 1024;

/// The most memory that cleaned snippets of plugins are kept in, in bytes
/// (specs/026-plugin-response-proposals research R6).
pub const SNIPPET_BYTES: usize = 1024 * 1024;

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
pub type Extensions = LoadedExtensions<PreparedModule, Compiled>;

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

/// What the steps of a start give.
pub type Begun = Started<Index, <CedarEngine as PolicyEngine>::Compiled, PreparedModule, Compiled>;

/// What those steps need.
pub type Ports<'a> = StartPorts<
    'a,
    GixRepositories,
    SshSignatures,
    TomlFiles,
    CedarEngine,
    DocumentFrontMatter,
    Markdown,
    WasmModules,
    WasmSandbox,
    SiteIndex,
    OtelMetrics,
    Templates,
>;

/// What each instance of a server is made with: the server's own settings, as they were at its start, and what all of its
/// instances share.
pub struct Workshop {
    /// The settings.
    pub settings: InstanceSettings,
    /// How the server shows what plugins do.
    pub mode: Mode,
    /// Opens the site's repository.
    pub repositories: GixRepositories,
    /// Counts and times.
    pub metrics: OtelMetrics,
    modules: WasmModules,
    sandbox: WasmSandbox,
    /// The places for searches and feeds on this machine.
    places: Arc<FairPlaces>,
}

/// An instance that nobody has told its plugins of yet.
pub struct Made {
    /// The site.
    pub site: Site,
    /// The loaded extensions, which stay loaded for as long as it exists.
    pub events: Bus,
    /// Decides about the commits that come next.
    pub policy: PolicySet,
    /// What its calls to services go through.
    pub proxy: Option<OutboundProxy>,
    /// Its theme and its extensions, for the report of a start.
    pub told: (Value, Value),
}

impl Workshop {
    /// One with these `settings`.
    pub fn new(
        settings: InstanceSettings,
        mode: Mode,
        repositories: GixRepositories,
        metrics: OtelMetrics,
    ) -> Self {
        let processors = available_parallelism().unwrap_or(NonZero::<usize>::MIN);
        Self {
            settings,
            mode,
            repositories,
            metrics,
            modules: WasmModules::default(),
            sandbox: WasmSandbox::default(),
            places: Arc::new(FairPlaces::new(CostlyPlaces::new(processors))),
        }
    }

    /// Where the site is.
    pub const fn directory(&self) -> &SiteDirectory {
        self.settings.site_directory()
    }

    /// Its indexes.
    pub fn indexes(&self) -> SiteIndexes {
        SiteIndexes::new(self.directory().index())
    }

    /// The repository as it is now: one that is open does not find all of what comes later.
    pub fn repository(&self) -> Result<GixRepository, GitError> {
        let path = self.directory().repository();
        let opened = self.repositories.open(&path);
        opened.and_then(|repository| repository.ok_or(GitError::NoRepository { path }))
    }

    /// The secrets of the site, and what opens them.
    pub fn secrets(&self) -> (FileSecretsStore, AnyKeySource) {
        let store = FileSecretsStore::new(self.directory().path());
        (store, key_source(&self.settings))
    }

    /// What the steps of a start need, whose index is to be in `store`.
    pub const fn ports<'a>(&'a self, store: &'a SiteIndex) -> Ports<'a> {
        StartPorts {
            repositories: &self.repositories,
            verifier: &SshSignatures,
            files: &TomlFiles,
            engine: &CedarEngine,
            formats: FORMATS,
            modules: &self.modules,
            sandbox: &self.sandbox,
            store,
            metrics: &self.metrics,
            templates: &Templates,
        }
    }

    /// The instance of what was `begun`, whose index is in `store`. What cannot be used in it is said with `voice`. If one
    /// is `present`, the new one delivers its files from the same folder, in which that one goes on to write and to read.
    ///
    /// # Errors
    ///
    /// When its files cannot be delivered.
    pub fn finish(
        &self,
        begun: Begun,
        (store, present): (&SiteIndex, Option<&Site>),
        voice: &Voice,
    ) -> Result<Made, MediaError> {
        let Started {
            index,
            site,
            state,
            mut extensions,
            library,
            icon,
            policy,
        } = begun;
        let directory = self.directory();
        let folders = (&directory.repository(), &directory.media_cache());
        let files = present.map_or_else(
            || CommitFiles::open(folders.0, &state.commit, folders.1),
            |present| present.files.at(&state.commit),
        )?;
        let named = site.theme().cloned();
        let (kept, keys) = self.secrets();
        let secrets = (&state.environment, &kept, &keys);
        let registered = endpoints(&extensions, secrets, &self.metrics, voice);
        let origin = site.base_address().origin();
        let table = service_table(&extensions);
        let calls = !table.is_empty();
        let proxy = proxy::proxy(&self.settings, calls, secrets, &self.metrics, voice);
        let counted = (&self.metrics, voice);
        let (service_keys, services) = outbound::services(&table, secrets, proxy.as_ref(), counted);
        voice.show(|| {
            let services = services_lines(&extensions, &service_keys);
            proxy::line(proxy.as_ref())
                + &endpoints_lines(&registered, &origin)
                + &services
                + &settings_lines(&extensions)
        });
        let told = extensions_json(&extensions, &registered, &origin, &service_keys);
        let told = (theme_json(named.as_ref(), &extensions), told);
        let discovery = discovery(store, (&site, icon), &state, (&index, &extensions));
        let themes = themes(named.as_ref(), &mut extensions, site.base_address());
        let proposing = proposing(self.mode, &site, themes.active.as_ref());
        let site = ServedSite {
            index,
            site,
            components: std::mem::take(&mut extensions.components),
            library,
            about: AboutSite::default(),
            files,
            rendered: MemoryItems::new(RENDERED_BYTES),
            markup: Markdown,
            metrics: self.metrics.clone(),
            places: Arc::clone(&self.places),
            themes: Arc::new(themes),
            discovery,
            state,
            since: Timestamp::now(),
        };
        let events = EventBus::new(
            WasmSandbox::default(),
            MemoryStates::default(),
            self.metrics.clone(),
            extensions,
            proposing,
        )
        .with_endpoints(WasmSandbox::default(), registered)
        .with_sitemap(WasmSandbox::default())
        .with_services(services);
        Ok(Made {
            site,
            events,
            policy: policy.set,
            proxy,
            told,
        })
    }
}

/// What reads the content.
pub const FORMATS: Formats<'static, DocumentFrontMatter, Markdown> = Formats {
    front_matter: &DocumentFrontMatter,
    markup: &Markdown,
};

/// What crawlers and browsers get of `site` with its `icon` in its environment, whose sitemap is beside the index in
/// `store`. The site has the content of this `index` and these `extensions`.
fn discovery(
    store: &SiteIndex,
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
        SiteSitemap::new(store),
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
/// Warns with `voice` of those that are not there: such an endpoint is not available.
fn endpoints(
    extensions: &Extensions,
    (environment, store, keys): (&EnvironmentName, &FileSecretsStore, &AnyKeySource),
    metrics: &OtelMetrics,
    voice: &Voice,
) -> Registered {
    let table = endpoint_table(extensions);
    let reader = TrustedReader::EndpointProofs;
    let (proofs, warnings) = take_secrets(&table, |name| {
        read_secret(store, keys, metrics, reader, environment, name)
    });
    for warning in &warnings {
        voice.warn(&secret_text(warning, environment));
    }
    Registered::new(table, proofs)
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
