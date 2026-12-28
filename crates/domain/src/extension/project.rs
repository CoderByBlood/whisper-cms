//! The project of a plugin or a theme: the language it is written in, its settings, and the manifest
//! that is made from them and its compiled module (specs/024-extension-sdk/data-model.md, research
//! R10; specs/025-theme-runtime research R15).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::templates::offered;
use super::{
    Capability, EventName, ExtensionKind, ExtensionVersion, HomePage, HostInterface,
    HostRequirement, Manifest, ModuleShape, Need, ShownText, Templates,
};
use serde_json::Value as Json;

use crate::component::{ComponentTag, OfferedComponents};
use crate::configuration::{CrawlerRules, InvalidValue};
use crate::endpoint::Endpoints;
use crate::media::MediaProvider;
use crate::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, PluginSubscription,
};
use crate::policy::ExtensionId;
use crate::proposal::{AcceptanceRule, AcceptanceRules, ScriptSources};
use crate::service::{Service, Services};
use crate::setting::SettingDeclarations;
use crate::theme::{PageKind, RouteTarget, Routes};
use crate::widget::OfferedWidgets;

/// The language of a plugin project, which decides how it is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    /// Rust, built with Cargo: the project has a `Cargo.toml`.
    Rust,
    /// `AssemblyScript`, built with its compiler on Node.js: the project has a `package.json`.
    AssemblyScript,
}

impl Language {
    /// Every language there is.
    pub const ALL: [Self; 2] = [Self::Rust, Self::AssemblyScript];

    /// The name, as `whisper extension new --language` takes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::AssemblyScript => "assemblyscript",
        }
    }

    /// The file of a project in the language that has its settings, in the project's folder.
    #[must_use]
    pub const fn settings_file(self) -> &'static str {
        match self {
            Self::Rust => "Cargo.toml",
            Self::AssemblyScript => "package.json",
        }
    }

    /// The language called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A setting of a project, which gives a field of the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Setting {
    /// The extension's publisher and name.
    Id,
    /// Its version.
    Version,
    /// Its name for people.
    Name,
    /// What it does.
    Description,
    /// Its licence.
    License,
    /// Where to read more.
    Homepage,
    /// The capabilities, and the events of other plugins, that it can do without.
    Optional,
    /// The addresses that its scripts come from.
    Scripts,
    /// What a theme says about its templates.
    Templates,
    /// The widgets that a plugin offers.
    Widgets,
    /// The components that a plugin gives authors.
    Components,
    /// How a plugin makes the addresses of media.
    Media,
    /// What crawlers may not read.
    Discovery,
    /// What a theme accepts of what plugins propose.
    Accepts,
}

impl Setting {
    /// Every setting, in the order of the manifest's fields.
    pub const ALL: [Self; 14] = [
        Self::Id,
        Self::Version,
        Self::Name,
        Self::Description,
        Self::License,
        Self::Homepage,
        Self::Optional,
        Self::Scripts,
        Self::Templates,
        Self::Widgets,
        Self::Components,
        Self::Media,
        Self::Discovery,
        Self::Accepts,
    ];

    /// The field of the manifest that it gives.
    #[must_use]
    pub const fn manifest_field(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Version => "version",
            Self::Name => "name",
            Self::Description => "description",
            Self::License => "license",
            Self::Homepage => "homepage",
            Self::Optional | Self::Scripts => "capabilities",
            Self::Templates => "templates",
            Self::Widgets => "widgets",
            Self::Components => "components",
            Self::Media => "media",
            Self::Discovery => "discovery",
            Self::Accepts => "accepts",
        }
    }

    /// Where a project in `language` has it: a key of `Cargo.toml` or of `package.json`.
    #[must_use]
    pub const fn source(self, language: Language) -> &'static str {
        match (language, self) {
            (Language::Rust, Self::Id) => "package.metadata.whispercms.id",
            (Language::Rust, Self::Version) => "package.version",
            (Language::Rust, Self::Name) => "package.metadata.whispercms.name",
            (Language::Rust, Self::Description) => "package.description",
            (Language::Rust, Self::License) => "package.license",
            (Language::Rust, Self::Homepage) => "package.homepage",
            (Language::Rust, Self::Optional) => "package.metadata.whispercms.optional",
            (Language::Rust, Self::Scripts) => "package.metadata.whispercms.scripts",
            (Language::Rust, Self::Templates) => "package.metadata.whispercms.templates",
            (Language::Rust, Self::Widgets) => "package.metadata.whispercms.widgets",
            (Language::Rust, Self::Components) => "package.metadata.whispercms.components",
            (Language::Rust, Self::Media) => "package.metadata.whispercms.media",
            (Language::Rust, Self::Discovery) => "package.metadata.whispercms.discovery",
            (Language::Rust, Self::Accepts) => "package.metadata.whispercms.accepts",
            (Language::AssemblyScript, Self::Id) => "whispercms.id",
            (Language::AssemblyScript, Self::Version) => "version",
            (Language::AssemblyScript, Self::Name) => "whispercms.name",
            (Language::AssemblyScript, Self::Description) => "description",
            (Language::AssemblyScript, Self::License) => "license",
            (Language::AssemblyScript, Self::Homepage) => "homepage",
            (Language::AssemblyScript, Self::Optional) => "whispercms.optional",
            (Language::AssemblyScript, Self::Scripts) => "whispercms.scripts",
            (Language::AssemblyScript, Self::Templates) => "whispercms.templates",
            (Language::AssemblyScript, Self::Widgets) => "whispercms.widgets",
            (Language::AssemblyScript, Self::Components) => "whispercms.components",
            (Language::AssemblyScript, Self::Media) => "whispercms.media",
            (Language::AssemblyScript, Self::Discovery) => "whispercms.discovery",
            (Language::AssemblyScript, Self::Accepts) => "whispercms.accepts",
        }
    }
}

/// What comes before the key of a rule for feeds, as `accepts` has them in a table of their own.
const FEEDS: &str = "feeds.";

/// The settings of a project as its files have them, before they are checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawSettings {
    /// The extension's publisher and name, `publisher/name`.
    pub id: Option<String>,
    /// Its version.
    pub version: Option<String>,
    /// Its name for people.
    pub name: Option<String>,
    /// What it does.
    pub description: Option<String>,
    /// Its licence.
    pub license: Option<String>,
    /// Where to read more.
    pub homepage: Option<String>,
    /// The names of the capabilities, and of the events of other plugins, that it can do without.
    pub optional: Vec<String>,
    /// The addresses that its scripts come from.
    pub scripts: Vec<String>,
    /// What a theme says about its templates: `hierarchy`, `offers` with a table for each template,
    /// `locations` with one for each place of a menu, and `regions` with one for each place of widgets.
    pub templates: Option<Json>,
    /// The widgets that a plugin offers, with a table for each.
    pub widgets: Option<Json>,
    /// The components that a plugin gives authors, which were read as those of a manifest are.
    pub components: OfferedComponents,
    /// How a plugin makes the addresses of media, which was read as that of a manifest is.
    pub media: Option<MediaProvider>,
    /// What crawlers may not read, which was read as that of a manifest is.
    pub crawlers: CrawlerRules,
    /// What a theme says that it accepts of what plugins propose, each by its key, such as `status` or
    /// `feeds.status`, with `None` for a value that is neither `true` nor `false`.
    pub accepts: Vec<(String, Option<bool>)>,
}

/// What is wrong with a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsError {
    /// A setting that every project needs is not there.
    Missing,
    /// The value is not one that the manifest accepts.
    Invalid(InvalidValue),
    /// A name that is no capability of this version.
    UnknownCapability {
        /// The name.
        name: String,
    },
    /// A capability is called optional, and the module does not use it.
    NotUsed {
        /// The capability.
        capability: Capability,
    },
    /// An event of another plugin is called optional, and the plugin does not listen to it.
    NotListened {
        /// The event.
        event: PluginEventName,
    },
    /// There are addresses of scripts, and the module adds none.
    NoScripts,
    /// A key that says nothing about what a theme accepts.
    UnknownRule {
        /// The key.
        key: String,
    },
    /// Whether a theme accepts something is neither `true` nor `false`.
    NotBoolean {
        /// The key.
        key: String,
    },
    /// Something in a table of a theme's templates, or of a plugin's widgets, is wrong.
    Table {
        /// The key, such as `offers.wide.name`; empty for all of it.
        key: String,
        /// What is wrong.
        error: InvalidValue,
    },
    /// A plugin says something about templates.
    PluginTemplates,
    /// A plugin says what it accepts.
    PluginAccepts,
    /// A theme offers widgets.
    ThemeWidgets,
    /// There are widgets, and the module proposes nothing.
    NoWidgets,
    /// A theme has components.
    ThemeComponents,
    /// A theme provides media.
    ThemeMedia,
}

/// A setting of a project that cannot be in the manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsProblem {
    /// The setting.
    pub setting: Setting,
    /// The language of the project, which says where the setting is.
    pub language: Language,
    /// What is wrong.
    pub error: SettingsError,
}

impl SettingsProblem {
    /// The field of the manifest that the setting gives.
    #[must_use]
    pub const fn field(&self) -> &'static str {
        self.setting.manifest_field()
    }

    /// Where the project has the setting.
    #[must_use]
    pub const fn source(&self) -> &'static str {
        self.setting.source(self.language)
    }

    /// The code of the problem, as the check of manifests gives it.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match &self.error {
            SettingsError::Missing => "missing-setting",
            SettingsError::Invalid(InvalidValue::Credentials) => "credential-in-address",
            SettingsError::UnknownCapability { .. } => "unknown-capability",
            SettingsError::UnknownRule { .. } => "unknown-setting",
            SettingsError::PluginAccepts => "plugin-accepts",
            SettingsError::PluginTemplates => "plugin-templates",
            SettingsError::Invalid(_)
            | SettingsError::NotUsed { .. }
            | SettingsError::NotListened { .. }
            | SettingsError::NoScripts
            | SettingsError::Table { .. }
            | SettingsError::ThemeWidgets
            | SettingsError::NoWidgets
            | SettingsError::ThemeComponents
            | SettingsError::ThemeMedia
            | SettingsError::NotBoolean { .. } => "invalid-value",
        }
    }
}

impl fmt::Display for SettingsProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let source = self.source();
        match &self.error {
            SettingsError::Missing => write!(
                f,
                "`{source}` is required: it gives the manifest's `{}`",
                self.field()
            ),
            SettingsError::Invalid(error) => write!(f, "`{source}` {error}"),
            SettingsError::UnknownCapability { name } => {
                let all: Vec<String> = Capability::ALL
                    .iter()
                    .map(|one| format!("`{one}`"))
                    .collect();
                write!(
                    f,
                    "`{source}` names `{name}`, which is not a capability of this version of \
                     WhisperCMS; it has {}",
                    all.join(", ")
                )
            }
            SettingsError::NotUsed { capability } => write!(
                f,
                "`{source}` names `{capability}`, which the module does not use; delete it"
            ),
            SettingsError::NotListened { event } => write!(
                f,
                "`{source}` names `{event}`, which the plugin does not listen to; delete it"
            ),
            SettingsError::NoScripts => write!(
                f,
                "`{source}` names addresses of scripts, and the module adds no script; delete it"
            ),
            SettingsError::UnknownRule { key } => {
                let all = AcceptanceRule::ALL.iter();
                let all = all.map(|one| format!("`{}`", one.key()));
                let feeds = AcceptanceRule::FEEDS.iter();
                let feeds = feeds.map(|one| format!("`{FEEDS}{}`", one.key()));
                let all: Vec<String> = all.chain(feeds).collect();
                write!(
                    f,
                    "`{source}` has `{key}`, which is nothing that a theme accepts; it can have {}",
                    all.join(", ")
                )
            }
            SettingsError::NotBoolean { key } => {
                write!(f, "`{key}` of `{source}` must be `true` or `false`")
            }
            SettingsError::Table { key, error } if key.is_empty() => {
                write!(f, "`{source}` {error}")
            }
            SettingsError::Table { key, error } => {
                write!(f, "`{key}` of `{source}` {error}")
            }
            SettingsError::PluginTemplates => write!(
                f,
                "`{source}` is about templates, which only themes have; delete it"
            ),
            SettingsError::PluginAccepts => write!(
                f,
                "`{source}` says what is accepted, which only themes do; delete it"
            ),
            SettingsError::ThemeWidgets => write!(
                f,
                "`{source}` offers widgets, which only plugins do; delete it"
            ),
            SettingsError::NoWidgets => write!(
                f,
                "`{source}` offers widgets, and the module proposes nothing; delete it"
            ),
            SettingsError::ThemeComponents => write!(
                f,
                "`{source}` has components, which only plugins have; delete it"
            ),
            SettingsError::ThemeMedia => write!(
                f,
                "`{source}` provides media, which only plugins do; delete it"
            ),
        }
    }
}

/// The checked settings of a plugin project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSettings {
    language: Language,
    /// The manifest without what the module decides: its kind, host interface, events, routes, and
    /// requests.
    manifest: Manifest,
    optional: BTreeSet<Capability>,
    /// The events of other plugins that it can do without.
    unheard: BTreeSet<PluginEventName>,
    scripts: ScriptSources,
    /// What a theme says about its templates, if the project says anything about them.
    templates: Option<Templates>,
    /// The widgets that a plugin offers.
    widgets: OfferedWidgets,
    components: OfferedComponents,
    media: Option<MediaProvider>,
    crawlers: CrawlerRules,
    /// What a theme accepts, if the project says anything about it.
    accepts: Option<AcceptanceRules>,
}

impl ProjectSettings {
    /// Checks the settings `raw` of a project in `language` as the check of manifests checks them.
    ///
    /// # Errors
    ///
    /// Every [`SettingsProblem`], in the order of [`Setting::ALL`].
    pub fn new(language: Language, raw: &RawSettings) -> Result<Self, Vec<SettingsProblem>> {
        let mut problems = Vec::new();
        let mut report = |setting, error| {
            problems.push(SettingsProblem {
                setting,
                language,
                error,
            });
        };
        let mut required = |setting, text: &Option<String>| {
            if text.is_none() {
                report(setting, SettingsError::Missing);
            }
            text.clone()
        };
        let (id, version) = (
            required(Setting::Id, &raw.id),
            required(Setting::Version, &raw.version),
        );
        let id = id.map(|text| ExtensionId::parse(&text));
        let version = version.map(|text| ExtensionVersion::parse(&text));
        let shown =
            |text: &Option<String>, max| text.as_deref().map(|text| ShownText::new(text, max));
        let name = shown(&raw.name, ShownText::NAME);
        let description = shown(&raw.description, ShownText::DESCRIPTION);
        let license = shown(&raw.license, ShownText::LICENSE);
        let homepage = raw.homepage.as_deref().map(HomePage::parse);
        // The manifest also checks that the identity can name a folder.
        let placed = id.map(|id| {
            id.and_then(|id| {
                Manifest::new(
                    id,
                    ExtensionVersion::UNSET,
                    ExtensionKind::Plugin,
                    HostRequirement::ANY,
                )
            })
        });
        let mut checked = Checked::default();
        let manifest = checked.take(Setting::Id, placed);
        let version = checked.take(Setting::Version, version);
        let name = checked.take(Setting::Name, name);
        let description = checked.take(Setting::Description, description);
        let license = checked.take(Setting::License, license);
        let homepage = checked.take(Setting::Homepage, homepage);
        let (events, capabilities): (Vec<_>, Vec<_>) =
            raw.optional.iter().partition(|name| name.contains(':'));
        let events = events.into_iter().map(|name| PluginEventName::parse(name));
        let events = events.map(|event| checked.take(Setting::Optional, Some(event)));
        let unheard = events.collect::<Vec<_>>().into_iter().flatten().collect();
        let mut optional = BTreeSet::new();
        for name in capabilities {
            match Capability::named(name) {
                Some(capability) => {
                    optional.insert(capability);
                }
                None => checked.errors.push((
                    Setting::Optional,
                    SettingsError::UnknownCapability { name: name.clone() },
                )),
            }
        }
        let scripts = ScriptSources::new(&raw.scripts).map_err(|(_, error)| error);
        let scripts = checked.take(Setting::Scripts, Some(scripts));
        let templates = raw.templates.as_ref();
        let templates =
            templates.and_then(|json| checked.table(Setting::Templates, Templates::read(json)));
        let widgets = raw.widgets.as_ref();
        let widgets = widgets.and_then(|json| checked.table(Setting::Widgets, offered(json)));
        if let Some(manifest) = &manifest {
            checked.components(manifest.id(), &raw.components);
        }
        let accepts = checked.accepts(&raw.accepts);
        for (setting, error) in checked.errors {
            report(setting, error);
        }
        problems.sort_by_key(|problem| problem.setting);
        match (manifest, version) {
            (Some(mut manifest), Some(version)) if problems.is_empty() => {
                manifest.version = version;
                manifest.name = name;
                manifest.description = description;
                manifest.license = license;
                manifest.homepage = homepage;
                Ok(Self {
                    language,
                    manifest,
                    optional,
                    unheard,
                    scripts: scripts.unwrap_or_default(),
                    templates,
                    widgets: widgets.unwrap_or_default(),
                    components: raw.components.clone(),
                    media: raw.media.clone(),
                    crawlers: raw.crawlers.clone(),
                    accepts,
                })
            }
            _ => Err(problems),
        }
    }

    /// The language of the project.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    /// The extension's publisher and name.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        self.manifest.id()
    }

    /// Its version.
    #[must_use]
    pub const fn version(&self) -> &ExtensionVersion {
        &self.manifest.version
    }

    /// Its name for people.
    #[must_use]
    pub const fn name(&self) -> Option<&ShownText> {
        self.manifest.name.as_ref()
    }

    /// What it does.
    #[must_use]
    pub const fn description(&self) -> Option<&ShownText> {
        self.manifest.description.as_ref()
    }

    /// Its licence.
    #[must_use]
    pub const fn license(&self) -> Option<&ShownText> {
        self.manifest.license.as_ref()
    }

    /// Where to read more.
    #[must_use]
    pub const fn homepage(&self) -> Option<&HomePage> {
        self.manifest.homepage.as_ref()
    }

    /// The capabilities that it can do without.
    #[must_use]
    pub const fn optional(&self) -> &BTreeSet<Capability> {
        &self.optional
    }

    /// The events of other plugins that it can do without.
    #[must_use]
    pub const fn optional_events(&self) -> &BTreeSet<PluginEventName> {
        &self.unheard
    }

    /// The addresses that its scripts come from.
    #[must_use]
    pub const fn scripts(&self) -> &ScriptSources {
        &self.scripts
    }
}

/// The values that were checked, and the errors of those that were not valid.
#[derive(Default)]
struct Checked {
    errors: Vec<(Setting, SettingsError)>,
}

impl Checked {
    /// What was `read` of the table that is `setting`, if all of it could be.
    fn table<T>(
        &mut self,
        setting: Setting,
        read: Result<T, Vec<(String, InvalidValue)>>,
    ) -> Option<T> {
        read.map_err(|wrong| {
            let wrong = wrong.into_iter();
            let wrong = wrong.map(|(key, error)| SettingsError::Table { key, error });
            self.errors.extend(wrong.map(|error| (setting, error)));
        })
        .ok()
    }

    /// Checks that each of `components` can have a tag in the plugin `id`.
    fn components(&mut self, id: &ExtensionId, components: &OfferedComponents) {
        let wrong = components.all().iter().filter_map(|component| {
            let error = ComponentTag::of(id, component.name()).err()?;
            let key = component.name().to_string();
            Some((Setting::Components, SettingsError::Table { key, error }))
        });
        self.errors.extend(wrong);
    }

    /// The rules that `raw` gives, if there are any.
    fn accepts(&mut self, raw: &[(String, Option<bool>)]) -> Option<AcceptanceRules> {
        let mut refused = Vec::new();
        let mut feeds = Vec::new();
        for (key, accepted) in raw {
            let key = key.clone();
            let of_feeds = key.strip_prefix(FEEDS);
            let rule =
                of_feeds.map_or_else(|| AcceptanceRule::of_key(&key), AcceptanceRule::of_feed_key);
            match (rule, accepted) {
                (Some(rule), Some(accepted)) if of_feeds.is_some() => {
                    feeds.push((rule, *accepted));
                }
                (Some(_), Some(true)) => {}
                (Some(rule), Some(false)) => refused.push(rule),
                (Some(_), None) => self
                    .errors
                    .push((Setting::Accepts, SettingsError::NotBoolean { key })),
                (None, _) => self
                    .errors
                    .push((Setting::Accepts, SettingsError::UnknownRule { key })),
            }
        }
        (!raw.is_empty()).then(|| AcceptanceRules::refusing(refused).with_feeds(feeds))
    }

    /// The value of `setting`, if it is there and valid.
    fn take<T>(&mut self, setting: Setting, value: Option<Result<T, InvalidValue>>) -> Option<T> {
        match value? {
            Ok(value) => Some(value),
            Err(error) => {
                self.errors.push((setting, SettingsError::Invalid(error)));
                None
            }
        }
    }
}

/// What compiling a project gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// The module.
    pub module: Vec<u8>,
    /// The events that it has a handler for: those of a plugin.
    pub handled: BTreeSet<EventName>,
    /// The events that a plugin declares for others.
    pub emits: BTreeMap<LocalEventName, Declaration>,
    /// The events of other plugins that it listens to, each with the values that it uses.
    pub listens: BTreeMap<PluginEventName, EventShape>,
    /// The addresses at which a plugin answers.
    pub endpoints: Endpoints,
    /// The services of others that a plugin calls.
    pub services: Services,
    /// What a site can set for it.
    pub settings: SettingDeclarations,
    /// The routes that it answers, each by its position; only a theme has them.
    pub routes: Option<Routes>,
    /// The versions of the host interface that its SDK works with.
    pub host_interface: HostRequirement,
}

impl Built {
    /// What was built: a theme if it has routes, and otherwise a plugin.
    #[must_use]
    pub const fn kind(&self) -> ExtensionKind {
        if self.routes.is_some() {
            ExtensionKind::Theme
        } else {
            ExtensionKind::Plugin
        }
    }
}

/// The versions of the host interface that an extension needs which was built as `built`, uses the
/// capabilities `used`, says `templates` and `accepts`, and offers `widgets` and `components`: those of its SDK that have
/// all of it. One that provides media uses the capability for that.
fn host_interface(
    built: &Built,
    used: &BTreeSet<Capability>,
    (templates, accepts): (&Templates, &AcceptanceRules),
    (widgets, components): (&OfferedWidgets, &OfferedComponents),
) -> HostRequirement {
    let proposals =
        used.contains(&Capability::ProposeResponses) || *accepts != AcceptanceRules::default();
    let says = accepts.of_feeds().next().is_some();
    let events = !built.emits.is_empty() || !built.listens.is_empty();
    let routes = || built.routes.iter().flat_map(Routes::all);
    let host = &built.host_interface;
    let says_of = |one| accepts.of_pages().any(|(rule, _)| rule == one);
    let entries = says_of(AcceptanceRule::Menus);
    let regions = !templates.regions.all().is_empty() || says_of(AcceptanceRule::Widgets);
    let reads = built.routes.is_none() && used.contains(&Capability::ReadContent);
    if used.contains(&Capability::FollowContent) {
        host.with_changes()
    } else if reads || used.contains(&Capability::GuideCrawlers) {
        host.with_discovery()
    } else if used.contains(&Capability::ServeMedia) {
        host.with_media()
    } else if !components.is_empty() {
        host.with_components()
    } else if regions || !widgets.all().is_empty() {
        host.with_widgets()
    } else if entries || !templates.locations.all().is_empty() {
        host.with_menus()
    } else if templates.is_used() {
        host.with_templates()
    } else if says || routes().any(|route| route.target.is_feed()) {
        host.with_feeds()
    } else if routes().any(|route| route.target == RouteTarget::Kind(PageKind::Search)) {
        host.with_searches()
    } else if used.contains(&Capability::ReadSettings) {
        host.with_settings()
    } else if used.contains(&Capability::CallServices) {
        host.with_services()
    } else if used.contains(&Capability::ServeEndpoints) {
        host.with_endpoints()
    } else if events {
        host.with_plugin_events()
    } else if proposals {
        host.with_proposals()
    } else {
        host.clone()
    }
}

/// The manifest with all that `settings` alone say.
fn declared(settings: &ProjectSettings) -> Manifest {
    let mut manifest = settings.manifest.clone();
    manifest.accepts = settings.accepts.clone().unwrap_or_default();
    manifest.templates = settings.templates.clone().unwrap_or_default();
    manifest.widgets.clone_from(&settings.widgets);
    manifest.components.clone_from(&settings.components);
    manifest.media.clone_from(&settings.media);
    manifest.crawlers.clone_from(&settings.crawlers);
    manifest
}

/// The need for something that is `optional` or not.
const fn needed_unless(optional: bool) -> Need {
    if optional {
        Need::Optional
    } else {
        Need::Required
    }
}

/// The manifest of the extension with `settings`, which was `built` into a module of `shape`
/// (research R10): it requests the capability of each function that the module imports, and
/// `observe-requests` when a handled event needs it; those of [`ProjectSettings::optional`] as
/// optional, the others as required. A module that adds scripts also requests `propose-responses`,
/// without which it cannot. One that proposes anything, and a theme that does not accept everything,
/// need the host interface that has proposals.
///
/// One that declares events requests `emit-events`. One that listens to other plugins requests
/// `observe-requests`, without which it hears nothing during a request: as optional, unless it handles
/// an event of a request itself. Both need the host interface that has events of plugins. One that answers
/// at endpoints requests `serve-endpoints`, and needs the host interface that has them. One that calls
/// services requests `call-services`, and `wait-for-services` if it waits for one, and needs the host
/// interface that has these. One that declares settings requests `read-settings`, and needs the host interface
/// that has them. One that offers widgets needs the host interface that has regions, and must propose. One
/// with components needs the host interface that has these. One that provides media requests `serve-media`, and needs
/// the host interface that has it. A plugin that reads published content requests `read-content` as a theme does, and
/// needs the host interface that lets it. One that filters the sitemap or says what crawlers may not read requests `guide-crawlers`, and needs the
/// host interface that has it.
///
/// # Errors
///
/// A [`SettingsError::NotUsed`] for each optional capability that the module does not use, a
/// [`SettingsError::NotListened`] for each optional event that it does not listen to,
/// [`SettingsError::NoScripts`], [`SettingsError::PluginTemplates`], [`SettingsError::ThemeWidgets`],
/// [`SettingsError::NoWidgets`], [`SettingsError::ThemeComponents`], [`SettingsError::ThemeMedia`], and
/// [`SettingsError::PluginAccepts`].
pub fn compose(
    settings: &ProjectSettings,
    built: &Built,
    shape: &ModuleShape,
) -> Result<Manifest, Vec<SettingsProblem>> {
    let imported = shape.imports.iter().filter_map(|import| {
        HostInterface::FUNCTIONS
            .iter()
            .find(|function| {
                (function.module, function.name) == (import.module.as_str(), import.name.as_str())
            })
            .and_then(|function| function.capability)
    });
    let needed = built.handled.iter().filter_map(|event| event.needs());
    let mut used: BTreeSet<Capability> = imported.chain(needed).collect();
    let mut optional = settings.optional.clone();
    if !built.listens.is_empty() && used.insert(Capability::ObserveRequests) {
        optional.insert(Capability::ObserveRequests);
    }
    used.extend((!built.emits.is_empty()).then_some(Capability::EmitEvents));
    used.extend((!built.endpoints.is_empty()).then_some(Capability::ServeEndpoints));
    used.extend((!built.services.is_empty()).then_some(Capability::CallServices));
    used.extend((!built.settings.is_empty()).then_some(Capability::ReadSettings));
    used.extend(settings.media.is_some().then_some(Capability::ServeMedia));
    used.extend((!settings.crawlers.is_empty()).then_some(Capability::GuideCrawlers));
    let mut services = built.services.all().values();
    let waits = services.any(Service::waits);
    used.extend(waits.then_some(Capability::WaitForServices));
    let adds = used.contains(&Capability::AddScripts);
    used.extend(adds.then_some(Capability::ProposeResponses));
    let kind = built.kind();
    let unused = settings.optional.difference(&used).map(|capability| {
        let error = SettingsError::NotUsed {
            capability: *capability,
        };
        (Setting::Optional, error)
    });
    let unheard = settings.unheard.iter();
    let unheard = unheard.filter(|event| !built.listens.contains_key(event));
    let unheard = unheard.map(|event| {
        let event = event.clone();
        (Setting::Optional, SettingsError::NotListened { event })
    });
    let no_scripts = (!adds && !settings.scripts.is_empty())
        .then_some((Setting::Scripts, SettingsError::NoScripts));
    let accepting = settings.accepts.is_some() && kind == ExtensionKind::Plugin;
    let accepting = accepting.then_some((Setting::Accepts, SettingsError::PluginAccepts));
    let templating = settings.templates.is_some() && kind == ExtensionKind::Plugin;
    let templating = templating.then_some((Setting::Templates, SettingsError::PluginTemplates));
    let offering = (!settings.widgets.all().is_empty()).then_some(match kind {
        ExtensionKind::Theme => Some(SettingsError::ThemeWidgets),
        ExtensionKind::Plugin => {
            let proposes = used.contains(&Capability::ProposeResponses);
            (!proposes).then_some(SettingsError::NoWidgets)
        }
    });
    let offering = offering.flatten().map(|error| (Setting::Widgets, error));
    let having = kind == ExtensionKind::Theme && !settings.components.is_empty();
    let having = having.then_some((Setting::Components, SettingsError::ThemeComponents));
    let providing = kind == ExtensionKind::Theme && settings.media.is_some();
    let providing = providing.then_some((Setting::Media, SettingsError::ThemeMedia));
    let problems: Vec<_> = unused
        .chain(unheard)
        .chain(no_scripts)
        .chain(templating)
        .chain(offering)
        .chain(having)
        .chain(providing)
        .chain(accepting)
        .map(|(setting, error)| SettingsProblem {
            setting,
            language: settings.language,
            error,
        })
        .collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut manifest = declared(settings);
    let says = (&manifest.templates, &manifest.accepts);
    let offers = (&manifest.widgets, &manifest.components);
    manifest.host = host_interface(built, &used, says, offers);
    manifest.kind = kind;
    manifest.scripts.clone_from(&settings.scripts);
    manifest.events.clone_from(&built.handled);
    manifest.routes.clone_from(&built.routes);
    manifest.emits.clone_from(&built.emits);
    manifest.endpoints.clone_from(&built.endpoints);
    manifest.services.clone_from(&built.services);
    manifest.settings.clone_from(&built.settings);
    let listens = built.listens.iter().map(|(event, shape)| {
        let need = needed_unless(settings.unheard.contains(event));
        let shape = shape.clone();
        (event.clone(), PluginSubscription { shape, need })
    });
    manifest.listens = listens.collect();
    manifest.capabilities = used
        .into_iter()
        .map(|capability| {
            let need = needed_unless(optional.contains(&capability));
            (capability, need)
        })
        .collect();
    Ok(manifest)
}
