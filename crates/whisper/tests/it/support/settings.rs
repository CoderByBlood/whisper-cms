//! Extensions with settings, and sites that give them values, for the process tests of
//! specs/029-extension-configuration.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::extension::{Capability, EntryPoint, Need};
use testkit::packages::Package;
use testkit::packages::settings::reading;

use crate::callers::endpoint;
use crate::extensions::acme;
use crate::site_repository::Site;
use crate::themes::shown;

/// The shared file of `acme/shop`.
pub const SHARED: &str = "settings/acme/shop/settings.toml";

/// What `acme/shop` declares.
pub const TABLES: &str = "
[settings.currency]
type = \"choice\"
values = [\"EUR\", \"USD\"]
label = \"Currency\"
description = \"The currency of all prices.\"
required = true

[settings.days]
type = \"integer\"
min = 1
max = 90
default = 14

[settings.note]
type = \"text\"

[settings.rates]
type = \"group\"
max_count = 3

[settings.rates.fields.country]
type = \"text\"
max_length = 2
required = true

[settings.rates.fields.price]
type = \"decimal\"
min = 0
default = 4.5
";

/// The phases in which [`plugin`] reads.
pub const PHASES: [EntryPoint; 3] = [EntryPoint::Start, EntryPoint::Event, EntryPoint::Endpoint];

/// The plugin `id` that declares `tables`, needs them as `need` says, and in each of [`PHASES`] writes the
/// settings `names` to the log. Signed.
pub fn plugin(id: &str, tables: &str, need: Need, names: &[&str]) -> Package {
    at(id, "1.0.0", tables, need, names)
}

/// The same in `version`.
pub fn at(id: &str, version: &str, tables: &str, need: Need, names: &[&str]) -> Package {
    let plugin = Package::plugin(id, version)
        .subscribing(&["response.sent"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::ServeEndpoints, Need::Optional)
        .requesting(Capability::ReadSettings, need)
        .with("module.wasm", &reading(names, &PHASES))
        .stating(&format!("{}{tables}", endpoint("look", "GET", "look", "")));
    plugin.signed(&acme()).unwrap()
}

/// The shop that reads all of its settings, and a name that it does not declare.
pub fn shop() -> Package {
    let names = ["currency", "days", "note", "rates", "other"];
    plugin("acme/shop", TABLES, Need::Required, &names)
}

/// A settings file with these `lines`.
pub fn file(lines: &str) -> String {
    format!("schema = 1\n\n[settings]\n{lines}")
}

/// A site with `packages`, each granted everything, and the settings `files`, by path and lines.
pub fn site(packages: &[(&str, &Package)], files: &[(&str, &str)]) -> Site {
    let site = shown(None, packages);
    write(&site, files);
    site
}

/// Commits the settings `files`, by path and lines, to the origin of `site`.
pub fn write(site: &Site, files: &[(&str, &str)]) {
    let files: Vec<_> = files
        .iter()
        .map(|(path, lines)| (path, file(lines)))
        .collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (**path, text.as_bytes()))
        .collect();
    if !files.is_empty() {
        site.commit("main", &files);
    }
}
