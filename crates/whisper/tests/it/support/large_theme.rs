//! Sites with a theme of many files, and how they start.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::time::{Duration, Instant};

use testkit::packages::Package;

use crate::extensions::{acme, publishers};
use crate::measuring::usage;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};
use crate::themes::{THEME, handling, theme};

/// The text of a `site.toml` that names the theme `id`.
pub fn naming(id: &str) -> String {
    site_toml(ONE).replace("[site]\n", &format!("[site]\ntheme = \"{id}\"\n"))
}

/// The text of a `site.toml` that names [`THEME`].
pub fn named() -> String {
    naming(THEME)
}

/// Installs `package`, signed, as the theme [`THEME`] of `site`.
pub fn install(site: &Site, package: &Package) {
    install_as(site, THEME, package, "\"log\"");
}

/// Installs `package`, signed, as the theme `id` of `site`, which has the capabilities `granted`.
pub fn install_as(site: &Site, id: &str, package: &Package, granted: &str) {
    // The posts were imported past the working copy, whose files the next commit has.
    let origin = &site.origin;
    site.git
        .run(origin, &["reset", "--hard", "--quiet"])
        .unwrap();
    let trusted = publishers(&[(id.split_once('/').unwrap().0, &acme())]);
    let grants =
        format!("schema = 1\nkind = \"grants\"\n\n[grants.\"{id}\"]\ncapabilities = [{granted}]\n");
    let files = package.files().iter();
    let files: Vec<(String, &[u8])> = files
        .map(|(path, bytes)| (format!("extensions/{id}/{path}"), bytes.as_slice()))
        .collect();
    let mut files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), *bytes))
        .collect();
    files.push(("policy/publishers.toml", trusted.as_bytes()));
    files.push(("policy/grants.toml", grants.as_bytes()));
    site.commit("main", &files);
}

/// A theme with 100 templates and 100 assets of `bytes` bytes each, signed.
pub fn large(bytes: usize) -> Package {
    let mut package = theme(&["GET fallback"], &handling("unreachable"));
    for index in 0..99 {
        let text = format!("{{% extends \"page\" %}}{{# {index} #}}");
        package = package.with(&format!("templates/t{index}.html"), text.as_bytes());
    }
    for index in 0..100 {
        let text = format!("/* {index} {} */", "a".repeat(bytes));
        package = package.with(&format!("assets/a{index}.css"), text.as_bytes());
    }
    package.signed(&acme()).unwrap()
}

/// How long a server of `site` takes to start once the site is indexed, its report's state of the
/// theme, and its memory in kilobytes.
pub fn started(site: &Site) -> (Duration, String, u64) {
    Serving::start(site, &[]).kill();
    let begun = Instant::now();
    let server = Serving::start(site, &[]);
    let took = begun.elapsed();
    let state = server.report.get("theme").unwrap()["state"].as_str();
    let (memory, _) = usage(server.child.id());
    (took, state.unwrap().to_owned(), memory)
}
