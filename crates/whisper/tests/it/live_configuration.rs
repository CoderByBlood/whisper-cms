//! A change of the configuration is not applied to a running server, nor is anything that comes with it or after it
//! (specs/039-live-content-updates US4; FR-010, FR-011, FR-013).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::living::{Way, bring, living_as, taken_up};
use crate::serving::Serving;
use crate::settings::{SHARED, shop, site as with_plugin, write};
use crate::site_repository::{IDENTITIES, PEOPLE, Site, TWO, assert_status, identities, site_toml};

const WAITS: &str = "a commit changes the configuration, and waits for a restart";
const POST: &str = "content/posts/one.md";
const ADDRESS: &str = "/2026/01/02/one/";

fn post(title: &str) -> String {
    format!(
        "---\ntitle: {title}\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n"
    )
}

/// Which parts of the configuration `server` says that `commit` changes.
fn waits(server: &Serving, commit: &str) -> String {
    let said = format!("commit={commit}");
    let of = |line: &&str| line.contains(WAITS) && line.contains(&said);
    let log = server.log_when(|log| log.lines().any(|line| of(&line)));
    let line = log.lines().find(of).unwrap();
    let (_, changed) = line.split_once("changed=\"").unwrap();
    changed.split('"').next().unwrap().to_owned()
}

#[test]
fn each_part_waits_with_all_other_changes_until_it_is_taken_back() {
    let site = Site::new(TWO);
    let one = |title: &str| post(title).into_bytes();
    site.commit("main", &[(POST, &one("First"))]);
    assert_status(&site.pull(&["--environment", "production"]), 0);
    let server = living_as(&site, "production");
    let shown = |title: &str| {
        let page = server.get(ADDRESS).text();
        assert!(page.contains(title), "{title}: {page}");
    };
    shown("First");
    let read = |path: &str| fs::read_to_string(site.origin.join(path)).unwrap();
    let title = read("site.toml").replace("Pulled", "Renamed");
    let more: Vec<_> = PEOPLE.iter().copied().chain([("cy", "author")]).collect();
    let roles = read("policy/roles.toml") + "\n# a comment\n";
    let changes: [(&str, String, &str); 5] = [
        ("site.toml", title, "site.toml"),
        // A signer and author, a grant, and settings of an extension that is not there.
        (IDENTITIES, identities(&more), "policy"),
        ("policy/roles.toml", roles, "policy"),
        (
            "settings/acme/shop.toml",
            "schema = 1\n".to_owned(),
            "settings",
        ),
        ("extensions/acme/notes.txt", "x".to_owned(), "extensions"),
    ];
    for (path, text, part) in &changes {
        let was = fs::read(site.origin.join(path)).ok();
        // Content before it, in it, and after it.
        site.commit("main", &[(POST, &one("Before"))]);
        let with = bring(
            &site,
            Way::GitPull,
            &[(POST, &one("With")), (path, text.as_bytes())],
        );
        assert_eq!(waits(&server, &with), *part, "{path}");
        shown("First");
        let after = bring(&site, Way::GitPull, &[(POST, &one("After"))]);
        assert_eq!(waits(&server, &after), *part, "{path}");
        shown("First");
        assert!(server.get("/").text().contains("Pulled"));
        // It is taken back.
        match was {
            Some(was) => {
                site.commit("main", &[(path, &was)]);
            }
            None => {
                site.git
                    .run(&site.origin, &["rm", "--quiet", path])
                    .unwrap();
            }
        }
        let back = bring(&site, Way::GitPull, &[(POST, &one("Back"))]);
        taken_up(&server, &back);
        shown("Back");
        let first = bring(&site, Way::GitPull, &[(POST, &one("First"))]);
        taken_up(&server, &first);
    }
    // Only content needs no restart, and nobody asks for one.
    let log = server.log();
    assert_eq!(log.matches(WAITS).count(), 2 * changes.len(), "{log}");
    server.stop();
}

/// Several parts at once are all named, and a restart serves the newest commit.
#[test]
fn a_restart_applies_what_waits() {
    let site = with_plugin(
        &[("acme/shop", &shop())],
        &[(SHARED, "currency = \"EUR\"\ndays = 14\n")],
    );
    let server = Serving::start(&site, &["--log", "info", "--minute", "200"]);
    let fingerprint = server.report["fingerprint"].clone();
    write(&site, &[(SHARED, "currency = \"EUR\"\ndays = 15\n")]);
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let title = settings.replacen("title = \"", "title = \"New ", 1);
    assert_ne!(title, settings);
    let text = post("One");
    let files: [(&str, &[u8]); 2] = [("site.toml", title.as_bytes()), (POST, text.as_bytes())];
    let commit = bring(&site, Way::GitPull, &files);
    assert_eq!(waits(&server, &commit), "site.toml, settings");
    assert_eq!(server.get(ADDRESS).status, 404);
    drop(server);
    let server = Serving::start(&site, &["--log", "info", "--minute", "200"]);
    assert_eq!(server.report["commit"], commit);
    assert_eq!(server.report["index"], "built");
    assert_ne!(server.report["fingerprint"], fingerprint);
    assert_eq!(server.get(ADDRESS).status, 200);
    assert!(server.get("/").text().contains("New "));
}

/// What another environment's branch changes is its own business.
#[test]
fn the_configuration_of_another_environment_is_not_this_one_s() {
    let site = Site::new(TWO);
    let server = living_as(&site, "production");
    let title = site_toml(TWO).replace("Pulled", "Renamed");
    let staging = site.commit("staging", &[("site.toml", title.as_bytes())]);
    let origin = site.origin.display().to_string();
    let git = |arguments: &[&str]| crate::living::git(&site, arguments);
    git(&["fetch", "--quiet", &origin, "staging"]);
    git(&["update-ref", "refs/heads/staging", &staging]);
    let commit = bring(&site, Way::GitPull, &[(POST, post("One").as_bytes())]);
    taken_up(&server, &commit);
    let log = server.log();
    assert!(!log.contains(WAITS) && !log.contains(&staging), "{log}");
}
