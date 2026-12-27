//! The manifest: who and what an extension is, and what it requires.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use url::Url;

use super::{
    Capability, EXTENSIONS_DIRECTORY, EventName, ExtensionVersion, HostRequirement,
    MANIFEST_SCHEMA, Requests, Templates, VersionRange, path,
};
use crate::component::{Component, OfferedComponents};
use crate::configuration::{CrawlerRules, InvalidValue, text};
use crate::endpoint::{Endpoint, EndpointMethod, EndpointName, Endpoints, MessageLimit};
use crate::media::MediaProvider;
use crate::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, PluginSubscription,
};
use crate::policy::ExtensionId;
use crate::proposal::{AcceptanceRules, ScriptSources};
use crate::repository::RepositoryPath;
use crate::service::{Service, ServiceHost, Services};
use crate::setting::{SettingDeclaration, SettingDeclarations};
use crate::template::TemplateLanguage;
use crate::theme::Routes;
use crate::widget::OfferedWidgets;

/// What an extension is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtensionKind {
    /// Changes how the site behaves, and has no presentation.
    Plugin,
    /// Presents the site.
    Theme,
}

impl ExtensionKind {
    /// Both kinds.
    pub const ALL: [Self; 2] = [Self::Plugin, Self::Theme];

    /// The kind as a manifest writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plugin => "plugin",
            Self::Theme => "theme",
        }
    }

    /// The kind that a manifest names `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

impl fmt::Display for ExtensionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A line of text from a package that is shown to people. It holds nothing that could control a
/// terminal or change the direction in which a line is written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShownText(String);

impl ShownText {
    /// The most characters of an extension's name for people.
    pub const NAME: usize = 200;
    /// The most characters of a description.
    pub const DESCRIPTION: usize = 500;
    /// The most characters of a licence.
    pub const LICENSE: usize = 100;

    /// Checks a text of at most `max` characters.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], [`InvalidValue::ControlCharacter`],
    /// [`InvalidValue::SurroundingWhitespace`], and [`InvalidValue::DirectionCharacter`].
    pub fn new(value: &str, max: usize) -> Result<Self, InvalidValue> {
        text(value.to_owned(), max, false).and_then(|value| {
            if value.chars().any(direction) {
                Err(InvalidValue::DirectionCharacter)
            } else {
                Ok(Self(value))
            }
        })
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `c` changes the direction of writing or ends a line without being a control character.
const fn direction(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// The address of an extension's home page: `https` or `http`, without credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomePage(Url);

impl HomePage {
    /// The most bytes of an address.
    pub const MAX: usize = 2_000;

    /// Reads an address.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`], [`InvalidValue::Malformed`], [`InvalidValue::Scheme`], and
    /// [`InvalidValue::Credentials`].
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        if value.len() > Self::MAX {
            return Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: value.len(),
            });
        }
        let url = Url::parse(value).or(Err(InvalidValue::Malformed {
            reason: "must be a full address, such as `https://example.com/gallery`",
        }))?;
        if !matches!(url.scheme(), "https" | "http") {
            Err(InvalidValue::Scheme {
                allowed: &["http", "https"],
            })
        } else if !url.username().is_empty() || url.password().is_some() {
            Err(InvalidValue::Credentials)
        } else {
            Ok(Self(url))
        }
    }

    /// The address, which is ASCII.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// The folder of the site repository where the extension `id` belongs:
/// `extensions/<publisher>/<name>`.
///
/// # Errors
///
/// [`InvalidValue::PackagePath`] when a part of `id` cannot be a folder on every platform, such as
/// `acme.` or `con`.
pub fn installed_at(id: &ExtensionId) -> Result<RepositoryPath, InvalidValue> {
    let (publisher, name) = (id.publisher().as_str(), id.name().as_str());
    path::part(publisher)
        .and_then(|()| path::part(name))
        .and_then(|()| RepositoryPath::new(format!("{EXTENSIONS_DIRECTORY}/{publisher}/{name}")))
}

/// The theme that another builds on, as `[parent]` of its manifest names it (specs/033-child-themes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parent {
    /// The parent's name.
    pub id: ExtensionId,
    /// The versions of it that the child works with.
    pub versions: VersionRange,
}

/// Who and what an extension is, and which host interface it works with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    id: ExtensionId,
    place: RepositoryPath,
    /// Its version.
    pub version: ExtensionVersion,
    /// What it is.
    pub kind: ExtensionKind,
    /// The versions of the host interface it works with.
    pub host: HostRequirement,
    /// The theme that it is a child of; themes only. A child has no code and no routes.
    pub parent: Option<Parent>,
    /// Its name for people.
    pub name: Option<ShownText>,
    /// What it does.
    pub description: Option<ShownText>,
    /// Its licence.
    pub license: Option<ShownText>,
    /// Where to read more.
    pub homepage: Option<HomePage>,
    /// The capabilities it requests.
    pub capabilities: Requests,
    /// The addresses that it would like to add scripts from. Only the site's grant counts.
    pub scripts: ScriptSources,
    /// The events it subscribes to.
    pub events: BTreeSet<EventName>,
    /// The events that it defines for other plugins, and may emit (specs/081-plugin-events).
    pub emits: BTreeMap<LocalEventName, Declaration>,
    /// The events of other plugins that it subscribes to.
    pub listens: BTreeMap<PluginEventName, PluginSubscription>,
    /// Its endpoints, which only a plugin has (specs/027-plugin-endpoints).
    pub endpoints: Endpoints,
    /// The services it calls, which only a plugin does (specs/028-outbound-network).
    pub services: Services,
    /// What a site can set for it (specs/029-extension-configuration).
    pub settings: SettingDeclarations,
    /// The routes it answers: every theme without a parent has some, and no plugin (feature 25).
    pub routes: Option<Routes>,
    /// The language its templates are written in; themes only (feature 23).
    pub template_language: Option<TemplateLanguage>,
    /// What it says about its templates; themes only (specs/032-default-theme).
    pub templates: Templates,
    /// The widgets that it offers; plugins only (specs/035-theme-regions-widgets).
    pub widgets: OfferedWidgets,
    /// The components that it gives authors; plugins only (specs/036-content-components).
    pub components: OfferedComponents,
    /// How it makes the addresses of media with a service; plugins only (specs/037-media-references).
    pub media: Option<MediaProvider>,
    /// What crawlers may not read because of it (specs/038-sitemaps-discovery FR-036). It allows them nothing.
    pub crawlers: CrawlerRules,
    /// What it accepts of what plugins propose; only that of a theme matters.
    pub accepts: AcceptanceRules,
}

impl Manifest {
    /// A manifest with the settings every one has, and none of the others.
    ///
    /// # Errors
    ///
    /// As [`installed_at`] for an `id` that no folder can be named after.
    pub fn new(
        id: ExtensionId,
        version: ExtensionVersion,
        kind: ExtensionKind,
        host: HostRequirement,
    ) -> Result<Self, InvalidValue> {
        installed_at(&id).map(|place| Self {
            id,
            place,
            version,
            kind,
            host,
            parent: None,
            name: None,
            description: None,
            license: None,
            homepage: None,
            capabilities: Requests::new(),
            scripts: ScriptSources::default(),
            events: BTreeSet::new(),
            emits: BTreeMap::new(),
            listens: BTreeMap::new(),
            endpoints: Endpoints::default(),
            services: Services::default(),
            settings: SettingDeclarations::default(),
            routes: None,
            template_language: None,
            templates: Templates::default(),
            widgets: OfferedWidgets::default(),
            components: OfferedComponents::default(),
            media: None,
            crawlers: CrawlerRules::default(),
            accepts: AcceptanceRules::default(),
        })
    }

    /// Whether it calls services and may learn of visitors: through what they ask for, through messages to
    /// its endpoints, or from another plugin (specs/028-outbound-network FR-005).
    #[must_use]
    pub fn tells_of_visitors(&self) -> bool {
        let learns = [Capability::ObserveRequests, Capability::ServeEndpoints];
        let learns = learns.iter().any(|one| self.capabilities.contains_key(one));
        !self.services.is_empty() && (learns || !self.listens.is_empty())
    }

    /// The extension's publisher and name.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        &self.id
    }

    /// Where the package belongs in the site repository.
    #[must_use]
    pub const fn place(&self) -> &RepositoryPath {
        &self.place
    }

    /// The manifest as `extension.toml` has it, in a fixed order: the settings of
    /// [`MANIFEST_SCHEMA`] in the order of the schema, those that are not set left out, and then
    /// each capability's table in the order of the names (specs/024-extension-sdk/data-model.md), and
    /// what a theme says about its templates and about what it accepts. The parent of a child theme comes before
    /// the capabilities.
    ///
    /// ```
    /// use domain::extension::{ExtensionKind, ExtensionVersion, HostRequirement, Manifest};
    /// use domain::policy::ExtensionId;
    ///
    /// let manifest = Manifest::new(
    ///     ExtensionId::parse("acme/hello")?,
    ///     ExtensionVersion::parse("0.1.0")?,
    ///     ExtensionKind::Plugin,
    ///     HostRequirement::parse("^0.3")?,
    /// )?;
    /// assert_eq!(
    ///     manifest.to_toml(),
    ///     "schema = 1\nid = \"acme/hello\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\
    ///      host_interface = \"^0.3\"\n"
    /// );
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn to_toml(&self) -> String {
        let settings = self.at_the_top();
        let tables = self.capabilities.iter().map(|(capability, need)| {
            let from: Vec<_> = self.scripts.iter().map(quoted).collect();
            let from = (*capability == Capability::AddScripts && !from.is_empty())
                .then(|| format!("from = [{}]\n", from.join(", ")));
            format!(
                "\n[capabilities.{capability}]\nneed = {}\n{}",
                quoted(need.as_str()),
                from.unwrap_or_default()
            )
        });
        let emits = self.emits.iter().map(|(name, event)| {
            let description = event.description.as_ref();
            let description = description.map_or_else(String::new, |text| {
                format!("description = {}\n", quoted(text.as_str()))
            });
            let values = values(&event.shape);
            format!("\n[emits.\"{name}\"]\n{description}{values}")
        });
        let listens = self.listens.iter().map(|(name, subscription)| {
            let need = quoted(subscription.need.as_str());
            let values = values(&subscription.shape);
            format!("\n[listens.\"{name}\"]\nneed = {need}\n{values}")
        });
        let endpoints = self.endpoints.all().iter().map(endpoint_table);
        let services = self.services.all().iter().map(service_table);
        let declared = self.settings.all().iter().map(SettingDeclaration::to_toml);
        let parent = self.parent.as_ref().map(|parent| {
            let (id, versions) = (parent.id.to_string(), parent.versions.to_string());
            format!(
                "\n[parent]\nid = {}\nversion = {}\n",
                quoted(&id),
                quoted(&versions)
            )
        });
        let widgets = self.widgets.all().iter().map(|(name, text)| {
            let text = quoted(text.as_str());
            format!("\n[widgets.{name}]\ndescription = {text}\n")
        });
        let components = self.components.all().iter().map(Component::to_toml);
        let media = self.media.as_ref().map(MediaProvider::to_toml);
        let mut pages = self.accepts.of_pages().peekable();
        let accepts = pages.peek().map(|_| "\n[accepts]\n".to_owned());
        let pages = pages.map(|(rule, accepts)| format!("{} = {accepts}\n", rule.key()));
        let mut said = self.accepts.of_feeds().peekable();
        let feeds = said.peek().map(|_| "\n[accepts.feeds]\n".to_owned());
        let said = said.map(|(rule, accepts)| format!("{} = {accepts}\n", rule.key()));
        std::iter::once(format!("schema = {MANIFEST_SCHEMA}\n"))
            .chain([settings])
            .chain(parent)
            .chain(tables)
            .chain(emits)
            .chain(listens)
            .chain(endpoints)
            .chain(services)
            .chain(declared)
            .chain(std::iter::once(self.templates.to_toml()))
            .chain(widgets)
            .chain(components)
            .chain(media)
            .chain([self.crawlers.to_toml()])
            .chain(accepts.into_iter().chain(pages))
            .chain(feeds.into_iter().chain(said))
            .collect()
    }

    /// The settings that stand above every table, but for the schema version.
    fn at_the_top(&self) -> String {
        let texts = [
            ("name", &self.name),
            ("description", &self.description),
            ("license", &self.license),
        ];
        let events: Vec<String> = self
            .events
            .iter()
            .map(|event| quoted(event.as_str()))
            .collect();
        let routes = self.routes.as_ref().map(|routes| {
            let routes = routes.all().iter().map(|route| quoted(&route.to_string()));
            format!("[{}]", routes.collect::<Vec<_>>().join(", "))
        });
        let lines = [
            ("id", Some(quoted(&self.id.to_string()))),
            ("version", Some(quoted(&self.version.to_string()))),
            ("kind", Some(quoted(self.kind.as_str()))),
            ("host_interface", Some(quoted(&self.host.to_string()))),
        ]
        .into_iter()
        .chain(texts.map(|(key, text)| (key, text.as_ref().map(|text| quoted(text.as_str())))))
        .chain([
            (
                "homepage",
                self.homepage.as_ref().map(|page| quoted(page.as_str())),
            ),
            (
                "events",
                (!events.is_empty()).then(|| format!("[{}]", events.join(", "))),
            ),
            ("routes", routes),
            (
                "template_language",
                self.template_language
                    .map(|language| quoted(language.as_str())),
            ),
        ]);
        lines
            .filter_map(|(key, value)| value.map(|value| format!("{key} = {value}\n")))
            .collect()
    }
}

/// The table of an endpoint: what differs from what one has that says nothing about it.
fn endpoint_table((name, endpoint): (&EndpointName, &Endpoint)) -> String {
    let headers: Vec<_> = endpoint
        .headers()
        .iter()
        .map(|header| quoted(header.as_str()))
        .collect();
    let limit = Some(endpoint.limit()).filter(|limit| {
        endpoint.method() == EndpointMethod::Post && *limit != MessageLimit::STANDARD
    });
    let lines = [
        ("method", Some(quoted(endpoint.method().as_str()))),
        ("path", Some(quoted(&endpoint.path().to_string()))),
        (
            "description",
            endpoint.description().map(|text| quoted(text.as_str())),
        ),
        (
            "headers",
            (!headers.is_empty()).then(|| format!("[{}]", headers.join(", "))),
        ),
        (
            "largest_message",
            limit.map(|limit| limit.bytes().to_string()),
        ),
        ("proof", endpoint.proof().map(ToString::to_string)),
    ];
    let settings = lines
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| format!("{key} = {value}\n")));
    std::iter::once(format!("\n[endpoints.{name}]\n"))
        .chain(settings)
        .collect()
}

/// The table of a service: what it says of it.
fn service_table((host, service): (&ServiceHost, &Service)) -> String {
    let lines = [
        (
            "description",
            service.description().map(|text| quoted(text.as_str())),
        ),
        ("key", service.key().map(ToString::to_string)),
        ("wait", service.waits().then(|| "true".to_owned())),
    ];
    let settings = lines
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| format!("{key} = {value}\n")));
    std::iter::once(format!("\n[services.\"{host}\"]\n"))
        .chain(settings)
        .collect()
}

/// The setting `values` of an event with `shape`, or nothing if it has none.
fn values(shape: &EventShape) -> String {
    let values = shape.values().iter();
    let values: Vec<_> = values
        .map(|(name, of)| format!("{name} = {}", quoted(&of.to_string())))
        .collect();
    if values.is_empty() {
        String::new()
    } else {
        format!("values = {{ {} }}\n", values.join(", "))
    }
}

/// `text` as a basic string of TOML. No value of a manifest has a control character, which is all
/// that a basic string cannot hold but for these two.
pub(super) fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}
