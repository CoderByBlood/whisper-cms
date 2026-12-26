//! What the reports say of the places in a theme where menus can be shown (specs/034-navigation-menus
//! contracts/whisper-cli.md).

use domain::theme::Locations;
use serde_json::{Value, json};

/// Each of `locations` with what it is for; nothing for a theme that declares none, and for a plugin.
pub fn lines_of(locations: &Locations) -> String {
    let all = locations.all();
    let width = all.keys().map(|name| name.as_str().len()).max();
    width.map_or_default(|width| {
        let lines = all.iter().map(|(name, text)| {
            let (name, text) = (name.as_str(), text.as_str());
            format!("  {name:<width$}  {text}\n")
        });
        format!("menu locations\n{}", lines.collect::<String>())
    })
}

/// The same for programs.
pub fn json_of(locations: &Locations) -> Value {
    let all = locations.all().iter();
    all.map(|(name, text)| json!({ "name": name.as_str(), "description": text.as_str() }))
        .collect()
}
