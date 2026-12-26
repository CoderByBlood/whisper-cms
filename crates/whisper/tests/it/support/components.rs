//! Sites with components of a plugin, for the process tests of specs/036-content-components.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use testkit::components::declared;
use testkit::packages::Package;

use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::searching::{post, settings};
use crate::site_repository::{ONE, Site};

/// The plugin `id` with the components of `testkit::components::shop` and nothing else, not signed.
pub fn offering(id: &str) -> Package {
    let plugin = Package::plugin(id, "1.0.0");
    let newer = plugin.manifest_with("\"^0.3\"", "\"^0.3.13\"");
    newer.stating(&declared())
}

/// Commits the plugin `acme/shop` to `site`, which trusts `acme`. It gets no grant.
pub fn add_shop(site: &Site) {
    add(site, "acme/shop", offering("acme/shop"));
}

/// Commits `package` as `id` to `site`, signed by `acme`, which the site trusts from now on.
pub fn add(site: &Site, id: &str, package: Package) {
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/acme.toml", trusted.as_bytes())]);
    commit(site, id, &package.signed(&acme()).unwrap());
}

/// A site without a theme, whose posts are `bodies`, each titled as its name, the newest first, and which has
/// `files` too.
pub fn plain(bodies: &[(&str, &str)], files: &[(&str, &str)]) -> Site {
    let site = Site::new(ONE);
    let mut all = vec![("site.toml".to_owned(), settings("en", ""))];
    all.extend((0_u8..).zip(bodies).map(|(at, (name, body))| {
        (
            format!("content/posts/{name}.md"),
            post(28 - at, name, "", body),
        )
    }));
    all.extend(
        files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned())),
    );
    commit_texts(&site, &all);
    site
}

/// Commits `files` to `site`.
pub fn commit_texts(site: &Site, files: &[(String, String)]) {
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    site.commit("main", &files);
}
