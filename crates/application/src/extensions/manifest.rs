//! Reading a manifest, `extension.toml`: its schema, and every problem at its place
//! (specs/020-extension-packages/contracts/manifest.md).

use std::collections::BTreeSet;

use domain::configuration::{InvalidValue, SchemaVersion};
use domain::extension::{
    EventName, ExtensionKind, ExtensionVersion, HomePage, HostRequirement, Manifest, Requests,
    ShownText, installed_at,
};
use domain::policy::ExtensionId;
use domain::template::TemplateLanguage;

use super::accepts::accepts;
use super::components::components;
use super::crawlers::crawlers;
use super::declared_endpoints::endpoints;
use super::declared_services::services;
use super::offered::{templates, widgets};
use super::parent::{is_child, parent};
use super::plugin_events::{emits, listens};
use super::provider::media;
use super::requests::{events, requests};
use super::routes::routes;
use super::settings::settings;
use crate::configuration::walk::{Layer, Leaf, Walk, shown, suggestion, take};
use crate::configuration::{Field, FieldKind, Position, Problem, ProblemCode, SourceFile};

/// The settings of a manifest. `docs/guide/extensions.md` has the same table, which a test compares.
pub const MANIFEST_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The schema version of this file.",
    },
    Field {
        name: "id",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The publisher and the extension's name, as `publisher/name`.",
    },
    Field {
        name: "version",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The extension's version, a semantic version such as `1.2.0`.",
    },
    Field {
        name: "kind",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What the extension is: `plugin` or `theme`.",
    },
    Field {
        name: "host_interface",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The versions of the host interface it works with, such as `^0.3`.",
    },
    Field {
        name: "name",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The extension's name for people, at most 200 characters.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it does, on one line of at most 500 characters.",
    },
    Field {
        name: "license",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Its licence, such as `Apache-2.0`, at most 100 characters.",
    },
    Field {
        name: "homepage",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "Where to read more: an `https` or `http` address without credentials.",
    },
    Field {
        name: "parent.id",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The theme that this one builds on, as `publisher/name`; themes only, with `parent.version`.",
    },
    Field {
        name: "parent.version",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The versions of the parent that it works with, such as `^0.1`.",
    },
    Field {
        name: "defaults",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "Values for settings that the parent declares, where the site gives none; themes with a parent only.",
    },
    Field {
        name: "capabilities",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The capabilities it requests, each a `[capabilities.<name>]` table.",
    },
    Field {
        name: "events",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The events it subscribes to, such as `[\"request.received\"]`; of a theme, only those about the sitemap.",
    },
    Field {
        name: "emits",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The events it defines for other plugins, each an `[emits.\"<name>\"]` table; plugins only.",
    },
    Field {
        name: "listens",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The events of other plugins it subscribes to, each a `[listens.\"<publisher>/<plugin>:<name>\"]` table; plugins only.",
    },
    Field {
        name: "endpoints",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The addresses it answers itself, each an `[endpoints.<name>]` table; plugins only.",
    },
    Field {
        name: "services",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The services of others that it calls, each a `[services.\"<host>\"]` table; plugins only.",
    },
    Field {
        name: "settings",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "What a site can set for it, each a `[settings.<name>]` table.",
    },
    Field {
        name: "routes",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The routes it answers, such as `[\"GET post\", \"GET fallback\"]`; themes only, which need `GET fallback`.",
    },
    Field {
        name: "template_language",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The language of its templates, `jinja`; themes with templates only.",
    },
    Field {
        name: "templates.hierarchy",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether the theme leaves the choice of templates to WhisperCMS, by their names; themes only.",
    },
    Field {
        name: "templates.offers",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The templates that authors can choose for an item, each a `[templates.offers.<template>]` table; themes only.",
    },
    Field {
        name: "templates.locations",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The places where the theme can show a menu, each a `[templates.locations.<location>]` table; themes only.",
    },
    Field {
        name: "templates.regions",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The places where the theme can show widgets, each a `[templates.regions.<region>]` table; themes only.",
    },
    Field {
        name: "widgets",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The widgets that it offers to owners, each a `[widgets.<widget>]` table; plugins only.",
    },
    Field {
        name: "components",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The [components](components.md) that it gives authors, each a `[components.<component>]` table; plugins only.",
    },
    Field {
        name: "media",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "How it makes the addresses of [media with a service](media.md), with the settings below; plugins only.",
    },
    Field {
        name: "discovery",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "What [crawlers may not read](#tell-crawlers-what-not-to-read) because of it, with the settings below.",
    },
    Field {
        name: "accepts.status",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the statuses that plugins suggest.",
    },
    Field {
        name: "accepts.redirect",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the redirects that plugins suggest.",
    },
    Field {
        name: "accepts.headers",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the headers that plugins add, but for content policies.",
    },
    Field {
        name: "accepts.content_policy",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the content policies that plugins add.",
    },
    Field {
        name: "accepts.scripts",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the scripts that plugins add; each needs its place too.",
    },
    Field {
        name: "accepts.head_start",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert at the start of the head.",
    },
    Field {
        name: "accepts.head_end",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert at the end of the head.",
    },
    Field {
        name: "accepts.body_start",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert at the start of the body.",
    },
    Field {
        name: "accepts.body_end",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert at the end of the body.",
    },
    Field {
        name: "accepts.menus",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the entries that plugins add to its menus.",
    },
    Field {
        name: "accepts.widgets",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the widgets of plugins that the owner places.",
    },
    Field {
        name: "accepts.feeds.status",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "Whether the theme accepts the statuses that plugins suggest for feeds; if it does not say so, as for pages.",
    },
    Field {
        name: "accepts.feeds.redirect",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "Whether the theme accepts the redirects that plugins suggest for feeds; if it does not say so, as for pages.",
    },
    Field {
        name: "accepts.feeds.headers",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "Whether the theme accepts the headers that plugins add to feeds, but for content policies; if it does not say so, as for pages.",
    },
    Field {
        name: "accepts.feeds.content_policy",
        kind: FieldKind::Boolean,
        required: false,
        default: None,
        summary: "Whether the theme accepts the content policies that plugins add to feeds; if it does not say so, as for pages.",
    },
    Field {
        name: "accepts.feeds.feed",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the elements that plugins add to what a feed says about itself.",
    },
    Field {
        name: "accepts.feeds.entry",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts the elements that plugins add to the entries of feeds.",
    },
    Field {
        name: "accepts.feeds.entry_text_start",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert before the texts of entries of feeds.",
    },
    Field {
        name: "accepts.feeds.entry_text_end",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether the theme accepts what plugins insert after the texts of entries of feeds.",
    },
];

/// Settings that later versions of WhisperCMS will support. A manifest that has one is refused, as
/// the extension would not work as its author meant.
pub const RESERVED_MANIFEST_SETTINGS: &[&str] = &["agents"];

/// What could be read of a manifest.
#[derive(Debug, Default)]
pub(super) struct ManifestRead {
    /// The whole manifest, if it has no problem.
    pub(super) manifest: Option<Manifest>,
    /// Who the extension is, and where that stands.
    pub(super) id: Option<(ExtensionId, Position)>,
    /// What it is.
    pub(super) kind: Option<ExtensionKind>,
    /// What it requires, and where that stands.
    pub(super) host: Option<(HostRequirement, Position)>,
    /// The capabilities it requests, unless a problem hides some.
    pub(super) requests: Option<Requests>,
    /// Whether it subscribes to any event, unless a problem hides that.
    pub(super) handles: Option<bool>,
    /// Whether it has endpoints, unless a problem hides that.
    pub(super) answers: Option<bool>,
    /// Whether it calls services, unless a problem hides that.
    pub(super) calls: Option<bool>,
    /// Whether it names a parent, so that it is a theme without code.
    pub(super) child: bool,
    /// Every problem.
    pub(super) problems: Vec<Problem>,
}

/// The kind that is written as `text`.
fn kind_named(text: &str) -> Result<ExtensionKind, InvalidValue> {
    ExtensionKind::named(text).ok_or(InvalidValue::Malformed {
        reason: "must be `plugin` or `theme`",
    })
}

/// Reads the manifest in `file`. When its schema version is not supported, that is the only problem,
/// because the rest follows another schema.
pub(super) fn read_manifest(file: &SourceFile) -> ManifestRead {
    let walk = Walk::new(file, MANIFEST_SCHEMA, Layer::Manifest, &[]);
    if let Some(problem) = walk.unsupported_schema(SchemaVersion::manifest) {
        return ManifestRead {
            problems: vec![problem],
            ..ManifestRead::default()
        };
    }
    let mut problems = walk.problems.clone();
    take(
        walk.leaf("schema").map(|leaf| leaf.integer().map(drop)),
        &mut problems,
    );
    let id = value(&walk, "id", &mut problems, |text| {
        ExtensionId::parse(text).and_then(|id| installed_at(&id).map(|_| id))
    });
    let version = value(&walk, "version", &mut problems, ExtensionVersion::parse);
    let kind = value(&walk, "kind", &mut problems, kind_named);
    let host = value(
        &walk,
        "host_interface",
        &mut problems,
        HostRequirement::parse,
    );
    let [name, description, license] = texts(&walk, &mut problems);
    let homepage = value(&walk, "homepage", &mut problems, HomePage::parse);
    let capabilities = take(
        Some(
            walk.leaf("capabilities")
                .map_or(Ok(<_>::default()), requests),
        ),
        &mut problems,
    );
    let (capabilities, scripts) = capabilities.unzip();
    let (own, asked) = (id.as_ref(), capabilities.as_ref());
    let events = take(Some(handled(&walk, kind, asked)), &mut problems);
    let emits = emits(&walk, kind, asked, &mut problems);
    let listens = listens(&walk, kind, own, &mut problems);
    let endpoints = endpoints(&walk, kind, own, asked, &mut problems);
    let services = services(&walk, kind, own, asked, &mut problems);
    let settings = settings(&walk, asked, &mut problems);
    let parent = parent(&walk, kind, own, &mut problems);
    let routes = take(Some(routes(&walk, kind)), &mut problems);
    let template_language = take(
        walk.leaf("template_language")
            .map(|leaf| template_language(leaf, kind)),
        &mut problems,
    );
    let templates = take(Some(templates(&walk, kind)), &mut problems);
    let widgets = widgets(&walk, kind, asked, &mut problems);
    let components = components(&walk, kind, own, &mut problems);
    let media = media(&walk, kind, asked, &mut problems);
    let crawlers = crawlers(&walk, kind, asked, &mut problems);
    let accepts = take(Some(accepts(&walk, kind)), &mut problems);
    let place = |setting| walk.leaf(setting).map(|leaf| leaf.node.position);
    let required = id
        .clone()
        .zip(version)
        .zip(kind.zip(host.clone()))
        .filter(|_| problems.is_empty());
    let manifest = required
        .and_then(|((id, version), (kind, host))| Manifest::new(id, version, kind, host).ok())
        .map(|mut manifest| {
            manifest.parent = parent;
            manifest.name = name;
            manifest.description = description;
            manifest.license = license;
            manifest.homepage = homepage;
            manifest.capabilities = capabilities.clone().unwrap_or_default();
            manifest.events = events.clone().unwrap_or_default();
            manifest.emits = emits.unwrap_or_default();
            manifest.listens = listens.clone().unwrap_or_default();
            manifest.endpoints = endpoints.clone().unwrap_or_default();
            manifest.services = services.clone().unwrap_or_default();
            manifest.settings = settings.unwrap_or_default();
            manifest.routes = routes.flatten();
            manifest.template_language = template_language;
            manifest.scripts = scripts.unwrap_or_default();
            manifest.templates = templates.unwrap_or_default();
            manifest.widgets = widgets.unwrap_or_default();
            manifest.components = components.unwrap_or_default();
            manifest.media = media;
            manifest.crawlers = crawlers.unwrap_or_default();
            manifest.accepts = accepts.unwrap_or_default();
            manifest
        });
    ManifestRead {
        manifest,
        id: id.zip(place("id")),
        kind,
        host: host.zip(place("host_interface")),
        requests: capabilities,
        handles: events
            .zip(listens)
            .map(|(events, listens)| !events.is_empty() || !listens.is_empty()),
        answers: endpoints.map(|endpoints| !endpoints.is_empty()),
        calls: services.map(|services| !services.is_empty()),
        child: is_child(&walk, kind),
        problems,
    }
}

/// The events that `walk` names, of an extension of `kind` with `capabilities`.
fn handled(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    capabilities: Option<&Requests>,
) -> Result<BTreeSet<EventName>, Vec<Problem>> {
    { walk.leaf("events") }.map_or(Ok(BTreeSet::new()), |leaf| events(leaf, kind, capabilities))
}

/// The name, description, and license.
fn texts(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> [Option<ShownText>; 3] {
    [
        ("name", ShownText::NAME),
        ("description", ShownText::DESCRIPTION),
        ("license", ShownText::LICENSE),
    ]
    .map(|(setting, most)| value(walk, setting, problems, |text| ShownText::new(text, most)))
}

/// The language of a theme's templates: one this version offers, and never in a plugin
/// (research R16 of specs/023-template-engine).
fn template_language(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
) -> Result<TemplateLanguage, Vec<Problem>> {
    let name = leaf.string()?;
    let names = || TemplateLanguage::ALL.iter().map(|one| one.as_str());
    let all: Vec<String> = names().map(|name| format!("`{name}`")).collect();
    let problem = |message: String, help: String| {
        vec![
            Problem::new(ProblemCode::TemplateLanguage, leaf.file, message)
                .at(leaf.node.position)
                .setting("template_language")
                .expected(format!("one of {}", all.join(", ")))
                .help(Some(help)),
        ]
    };
    match (TemplateLanguage::named(name), kind) {
        (_, Some(ExtensionKind::Plugin)) => Err(problem(
            "a plugin names a template language, which only themes have".to_owned(),
            "delete `template_language`, or make it a theme".to_owned(),
        )),
        (Some(language), _) => Ok(language),
        (None, _) => Err(problem(
            format!(
                "this version of WhisperCMS has no template language `{}`",
                shown(name)
            ),
            suggestion(name, names()).map_or_else(
                || "update WhisperCMS if a later version has it, or write the templates in one this version has".to_owned(),
                |name| format!("did you mean `{name}`?"),
            ),
        )),
    }
}

/// The value of the text `setting`, read by `parse`, if the manifest has it and it is valid.
fn value<T>(
    walk: &Walk<'_>,
    setting: &str,
    problems: &mut Vec<Problem>,
    parse: impl FnOnce(&str) -> Result<T, InvalidValue>,
) -> Option<T> {
    let read = |leaf: &Leaf<'_>| leaf.string().and_then(|text| leaf.check(parse(text)));
    take(walk.leaf(setting).map(read), problems)
}
