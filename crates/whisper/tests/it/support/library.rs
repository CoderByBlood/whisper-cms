//! Sites that keep media with services, for the process tests of specs/037-media-references.

use std::fmt::Write as _;

use domain::extension::{Capability, Need};
use testkit::packages::Package;

use crate::components::{add, commit_texts};
use crate::searching::settings;
use crate::site_repository::Site;

/// A plugin `id` whose media are at `<account>.<host>`, pictures also in the widths 320 and 640. Not signed. It
/// loads without its grant if that is an optional `need`.
pub fn provider(id: &str, version: &str, host: &str, need: Need) -> Package {
    let media = format!(
        "[media]\ndescription = \"Media at {host}\"\naddress = \"https://{{account}}.{host}/{{name}}\"\n\n\
         [media.variants]\nwidths = [320, 640]\naddress = \"https://{{account}}.{host}/w{{width}}/{{name}}\"\n\n\
         [media.local]\naddress = \"https://{{account}}.{host}/of/w{{width}}/{{address}}\"\n\n\
         [media.values.account]\ndescription = \"The name of your account\"\n"
    );
    Package::plugin(id, version)
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .requesting(Capability::ServeMedia, need)
        .stating(&media)
}

/// Commits the plugin `id`, a [`provider`] at `host`, to `site`, which trusts its publisher.
pub fn install(site: &Site, id: &str, host: &str) {
    add(site, id, provider(id, "1.0.0", host, Need::Required));
}

/// Grants each of `all`, a plugin and hosts of media, that its media come from these, and nothing to any other.
pub fn grant(site: &Site, all: &[(&str, &[&str])]) {
    let mut text = "schema = 1\nkind = \"grants\"\n".to_owned();
    for (id, hosts) in all {
        let _ = write!(
            text,
            "\n[grants.\"{id}\"]\ncapabilities = [\"serve-media\"]\nmedia = {hosts:?}\n"
        );
    }
    commit_texts(site, &[("policy/grants.toml".to_owned(), text)]);
}

/// The text of `site.toml` with `sources`, each a name, its plugin, and its account, and with `more` settings.
pub fn naming(sources: &[(&str, &str, &str)], more: &str) -> String {
    let sources = sources.iter().map(|(name, plugin, account)| {
        format!(
            "\n[library.{name}]\nplugin = \"{plugin}\"\nvalues = {{ account = \"{account}\" }}\n"
        )
    });
    settings("en", &(sources.collect::<String>() + more))
}

/// Commits [`naming`] to `site`.
pub fn name(site: &Site, sources: &[(&str, &str, &str)], more: &str) {
    commit_texts(site, &[("site.toml".to_owned(), naming(sources, more))]);
}
