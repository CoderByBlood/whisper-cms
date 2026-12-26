//! What the reports say of the places in a theme where menus and widgets can be shown, and of the widgets
//! that plugins offer (specs/034-navigation-menus and specs/035-theme-regions-widgets,
//! contracts/whisper-cli.md and contracts/configuration.md).

use std::collections::BTreeMap;
use std::fmt::Display;

use domain::extension::{Manifest, ShownText, Templates};
use serde_json::{Value, json};

/// Each place in a theme that `said` where they are, with what it is for; nothing for a theme that declares none,
/// and for a plugin.
pub fn lines_of(said: &Templates) -> String {
    section("menu locations", said.locations.all())
        + &section("regions for widgets", said.regions.all())
}

/// Each widget that the plugins with `manifests` offer, as `site.toml` names it; nothing if there is none.
pub fn widgets_of<'a>(manifests: impl IntoIterator<Item = &'a Manifest>) -> String {
    let all = manifests.into_iter().flat_map(|manifest| {
        let widgets = manifest.widgets.all().iter();
        widgets.map(|(name, text)| (format!("{}:{name}", manifest.id()), text.clone()))
    });
    section("widgets of plugins", &all.collect())
}

/// What `all` are for, below their `heading`.
fn section(heading: &str, all: &BTreeMap<impl Display, ShownText>) -> String {
    let all = all
        .iter()
        .map(|(name, text)| (name.to_string(), text.as_str()));
    let all: Vec<_> = all.collect();
    let width = all.iter().map(|(name, _)| name.len()).max();
    width.map_or_default(|width| {
        let lines = all.iter();
        let lines = lines.map(|(name, text)| format!("  {name:<width$}  {text}\n"));
        format!("{heading}\n{}", lines.collect::<String>())
    })
}

/// What `all` are for, for programs.
pub fn json_of(all: &BTreeMap<impl Display, ShownText>) -> Value {
    let all = all.iter();
    all.map(|(name, text)| json!({ "name": name.to_string(), "description": text.as_str() }))
        .collect()
}
