//! What a commit takes away is gone, whatever then no longer works (specs/040-blue-green-swaps FR-028).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use domain::extension::{Capability, Need};
use testkit::git::Signer;
use testkit::packages::Package;

use crate::broken::{Files, brought, installed, installed_as};
use crate::extensions::{acme, publishers};
use crate::living::{failed, living, swapped};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::{THEME, answering, shown};

const PLUGIN: &str = "acme/ears";
const GRANTS: &str = "policy/grants.toml";
const PUBLISHERS: &str = "policy/publishers.toml";
const GONE: &str = "is no longer in force, as the policy of the site does not allow it any more";

/// A plugin that needs `rights`.
fn plugin(version: &str, rights: &[Capability]) -> Package {
    let plugin = Package::plugin(PLUGIN, version);
    let plugin = rights.iter().fold(plugin, |plugin, right| {
        plugin.requesting(*right, Need::Required)
    });
    plugin.signed(&acme()).unwrap()
}

/// Grants `rights` to the plugin.
fn granting(rights: &str) -> Files {
    let text = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"{PLUGIN}\"]\ncapabilities = [{rights}]\n"
    );
    Files::from([(GRANTS.to_owned(), text.into_bytes())])
}

/// A site that shows its theme, and has the plugin with its one right.
fn site() -> Site {
    let ears = plugin("1.0.0", &[Capability::Log]);
    let site = shown(Some(THEME), &[(THEME, &answering()), (PLUGIN, &ears)]);
    let grants = granting("\"log\"");
    site.commit("main", &[(GRANTS, grants.get(GRANTS).unwrap())]);
    site
}

/// The ids of the extensions that `server` began with.
fn loaded(server: &Serving) -> Vec<String> {
    let loaded = server.report.pointer("/extensions/loaded").unwrap();
    let loaded = loaded.as_array().unwrap();
    let ids = loaded
        .iter()
        .map(|one| one.get("id").unwrap().as_str().unwrap());
    ids.map(str::to_owned).collect()
}

/// That a server that serves `site` goes over to `files`, without the extension `gone`, and that the next one starts on them.
fn goes(site: &Site, files: &Files, gone: &str) -> Serving {
    let server = living(site);
    assert!(
        loaded(&server).contains(&gone.to_owned()),
        "{}",
        server.report
    );
    let commit = brought(site, files);
    swapped(&server, &commit);
    let log = server.log();
    let mut warned = log
        .lines()
        .filter(|line| line.contains(GONE) && line.contains(" WARN "));
    assert!(warned.any(|line| line.contains(gone)), "{log}");
    server.stop();
    let server = living(site);
    let report = &server.report;
    assert!(report.get("held_back").unwrap().is_null(), "{report}");
    assert_eq!(report.get("commit").unwrap(), commit.as_str());
    assert!(
        !loaded(&server).contains(&gone.to_owned()),
        "{}",
        server.report
    );
    server
}

/// Also if the package is damaged by the same commit: the one that was in force may not go on either.
#[test]
fn a_right_that_is_taken_away_stops_the_plugin() {
    let mut damaged = granting("\"observe-requests\"");
    let path = format!("extensions/{PLUGIN}/module.wasm");
    damaged.insert(path, b"forged".to_vec());
    for files in [granting("\"observe-requests\""), damaged] {
        let server = goes(&site(), &files, PLUGIN);
        assert!(server.get("/about/").text().contains(", page</p>"));
        server.stop();
    }
}

/// The theme goes too, and visitors get the built-in pages.
#[test]
fn a_publisher_that_is_no_longer_trusted_takes_the_theme_along() {
    let trusted = publishers(&[("acme", &Signer::new(9).unwrap())]);
    let files = Files::from([(PUBLISHERS.to_owned(), trusted.into_bytes())]);
    let server = goes(&site(), &files, THEME);
    let page = server.get("/about/");
    assert_eq!(page.status, 200);
    assert!(page.text().contains("About") && !page.text().contains(", page</p>"));
    server.stop();
}

/// A start judges as a swap does when nobody was there to see the commit come.
#[test]
fn a_start_takes_the_right_away_too() {
    let site = site();
    living(&site).stop();
    let commit = brought(&site, &granting("\"observe-requests\""));
    let server = living(&site);
    assert_eq!(server.report["commit"], commit.as_str());
    assert!(server.report["held_back"].is_null(), "{}", server.report);
    server.log_with(&[GONE]);
    server.stop();
}

/// So does one that finds the theme without a trusted publisher: the site has the built-in pages from then on.
#[test]
fn a_start_goes_on_without_the_theme_too() {
    let site = site();
    living(&site).stop();
    let trusted = publishers(&[("acme", &Signer::new(9).unwrap())]);
    let files = Files::from([(PUBLISHERS.to_owned(), trusted.into_bytes())]);
    let commit = brought(&site, &files);
    let server = living(&site);
    assert_eq!(server.report["commit"], commit.as_str());
    assert!(server.report["held_back"].is_null(), "{}", server.report);
    server.log_with(&[GONE]);
    let page = server.get("/about/").text();
    assert!(page.contains("About") && !page.contains(", page</p>"));
    server.stop();
}

/// Everything else that keeps an extension out is a fault, also a right that nobody took away.
#[test]
fn a_fault_is_none_of_that() {
    let more = plugin("1.0.1", &[Capability::Log, Capability::ObserveRequests]);
    let mut forged = installed(&answering());
    let template = format!("extensions/{THEME}/templates/page.html");
    forged.insert(template, b"forged".to_vec());
    let theirs = plugin("1.0.1", &[Capability::Log]);
    let theirs = theirs.signed(&Signer::new(9).unwrap()).unwrap();
    for files in [
        installed_as(PLUGIN, &more),
        installed_as(PLUGIN, &theirs),
        forged,
    ] {
        let site = site();
        let server = living(&site);
        let commit = brought(&site, &files);
        let said = failed(&server, &commit);
        assert!(said.contains("is refused, and was not before"), "{said}");
        assert!(!server.log().contains(GONE), "{}", server.log());
        server.stop();
    }
}
