//! The content components of a site (specs/036-content-components/contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::path::Path;

use adapter_config::TomlFiles;
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::components::{allowed, site_components};
use application::content::SiteRules;
use application::index::UsesNotShown;
use application::media::site_library;
use application::policy::load_policy;
use application::telemetry::Metrics;
use domain::component::{Component, ComponentTag, ComponentValue, Components};
use domain::configuration::SiteConfiguration;
use domain::extension::{EXTENSIONS_DIRECTORY, Manifest, ShownText};
use domain::media::Library;
use domain::policy::PolicySet;
use domain::setting::SettingValue;
use serde_json::{Value, json};

use crate::extension::{ports, settings};

/// What the plugins of a site offer to its content.
#[derive(Debug)]
pub struct Offered {
    /// The components.
    pub components: Components,
    /// The sources of media that the site names.
    pub library: Library,
}

impl Offered {
    /// The rules for the content of `site`, whose plugins offer this.
    pub const fn rules<'a>(&'a self, site: &'a SiteConfiguration) -> SiteRules<'a> {
        SiteRules::of(site)
            .with_components(&self.components)
            .with_library(&self.library)
    }
}

/// What the plugins of `site` in the folder `repository` offer, by its `policy`.
pub fn of_site(
    (repository, site): (&Path, &SiteConfiguration),
    policy: Option<&PolicySet>,
    metrics: &impl Metrics,
) -> Offered {
    let modules = WasmModules::default();
    let top = repository.join(EXTENSIONS_DIRECTORY);
    let ports = ports(&modules, metrics);
    Offered {
        components: site_components(&ports, &top, policy),
        library: site_library(&ports, &top, policy, site),
    }
}

/// The same by the policy that is there, if it is valid.
pub fn of_folder(
    (repository, site): (&Path, &SiteConfiguration),
    metrics: &impl Metrics,
) -> Offered {
    let policy = load_policy(&TomlFiles, &CedarEngine, metrics, repository).ok();
    of_site(
        (repository, site),
        policy.map(|policy| policy.set).as_ref(),
        metrics,
    )
}

/// The components that the plugins with `manifests` offer, as authors write them; nothing if there is none.
pub fn lines_of<'a>(manifests: impl IntoIterator<Item = &'a Manifest>) -> String {
    let all = manifests.into_iter().flat_map(tagged);
    let lines: Vec<_> = all
        .flat_map(|(tag, component)| {
            let lines = described(&tag, component, "");
            let lines = lines.lines().map(|line| format!("  {line}\n"));
            lines.collect::<Vec<_>>()
        })
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("components for content\n{}", lines.concat())
    }
}

/// The components of `manifest`, each with its tag.
fn tagged(manifest: &Manifest) -> impl Iterator<Item = (ComponentTag, &Component)> {
    let all = manifest.components.all().iter();
    // One without a tag was refused with its manifest.
    all.filter_map(|one| {
        let tag = ComponentTag::of(manifest.id(), one.name());
        tag.ok().map(|tag| (tag, one))
    })
}

/// What `component` is for, with `more` said of it, and a line for each of its values.
pub fn described(tag: &ComponentTag, component: &Component, more: &str) -> String {
    let values = component.values();
    let names = values.iter().map(|value| value.name().as_str().len() + 2);
    let width = names.chain([tag.as_str().len()]).max().unwrap_or_default();
    let mut text = format!(
        "{:<width$}  {}{more}\n",
        tag.as_str(),
        component.description().as_str()
    );
    for value in values {
        let name = format!("  {}", value.name().as_str());
        let _ = writeln!(text, "{name:<width$}  {}", said_of(value));
    }
    text
}

/// What `value` can be, whether it is needed, and what it is for.
fn said_of(value: &ComponentValue) -> String {
    let about = value.about();
    let default = { value.field().single().default() }.map(SettingValue::to_json);
    let left_out = match (about.required, default) {
        (true, _) => ", required".to_owned(),
        (false, Some(default)) => format!("; {default} if left out"),
        (false, None) => String::new(),
    };
    let meaning = about.description.as_ref().map(ShownText::as_str);
    let meaning = meaning.map_or_default(|text| format!(": {text}"));
    allowed(value) + &left_out + &meaning
}

/// The components of `manifest`, for programs.
pub fn json_of(manifest: &Manifest) -> Value {
    { tagged(manifest) }
        .map(|(tag, component)| json(&tag, component))
        .collect()
}

/// `component`, for programs.
pub fn json(tag: &ComponentTag, component: &Component) -> Value {
    let values = component.values().iter().map(ComponentValue::field);
    json!({
        "tag": tag.as_str(),
        "description": component.description().as_str(),
        "inside": component.has_inside(),
        "inline": component.is_inline(),
        "values": values.map(settings::field).collect::<Vec<_>>(),
        "example": component.example(tag),
    })
}

/// What is told of components that visitors do not get; nothing if they get all.
pub fn not_shown(uses: UsesNotShown) -> String {
    let UsesNotShown { mistakes, missing } = uses;
    let mistakes = match mistakes {
        0 => None,
        1 => Some("1 has a mistake".to_owned()),
        count => Some(format!("{count} have a mistake")),
    };
    let missing = match missing {
        0 => None,
        1 => Some("1 is of a plugin that the site does not have".to_owned()),
        count => Some(format!(
            "{count} are of plugins that the site does not have"
        )),
    };
    let told: Vec<_> = mistakes.into_iter().chain(missing).collect();
    if told.is_empty() {
        return String::new();
    }
    let told = told.join(", and ");
    format!("components cannot be shown: {told}; `whisper validate` finds them\n")
}
