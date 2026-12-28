//! Process tests of settings that differ between the environments of a site, with real branches and a merge
//! (specs/029-extension-configuration US6). Who may change which file is tested in `pull_signers.rs`.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;

use domain::extension::Need;
use serde_json::Value;

use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::settings::{SHARED, TABLES, file, plugin, site as one};
use crate::site_repository::{ONE, Site, TWO, assert_status, signer};

const STAGING: &str = "settings/acme/shop/settings.staging.toml";
const PRODUCTION: &str = "settings/acme/shop/settings.production.toml";

/// Commits the settings `files`, by path and lines, to `branch` of the origin of `site`.
fn write(site: &Site, branch: &str, files: &[(&str, &str)]) {
    for (path, lines) in files {
        site.commit(branch, &[(path, file(lines).as_bytes())]);
    }
}

/// A site with `production` on `main` and `staging` on a branch of its own, both with `acme/shop`, which logs
/// `currency` and `days`, and with the settings `files`.
fn site(files: &[(&str, &str)]) -> Site {
    let names = ["currency", "days"];
    let mut site = one(
        &[(
            "acme/shop",
            &plugin("acme/shop", TABLES, Need::Required, &names),
        )],
        &[],
    );
    let toml = site
        .git
        .run(&site.origin, &["show", "main:site.toml"])
        .unwrap();
    let toml = toml.replace(ONE, TWO) + "\n";
    // A server starts from the commit that is trusted, which has to know both.
    site.trusted = site.commit("main", &[("site.toml", toml.as_bytes())]);
    write(&site, "main", files);
    let same = ["update-ref", "refs/heads/staging", "refs/heads/main"];
    let _ = site.git.run(&site.origin, &same).unwrap();
    site
}

/// The report of a server for `environment`, and its log once it has `wanted`.
fn served(site: &Site, environment: &str, wanted: &str) -> (Value, String) {
    site.server_settings(&format!("environment = \"{environment}\"\n"));
    let server = Serving::pulled(site, &[]);
    follows_the_schema(&server.report);
    let log = server.log_with(&[wanted]);
    (server.report.clone(), log)
}

/// Asserts that a server for `environment` loads the extension with `currency` and `days`, which are from the
/// files `sources`.
fn has(site: &Site, environment: &str, [currency, days]: [&str; 2], sources: [&str; 2]) {
    let days = format!("days={days}");
    let (report, log) = served(site, environment, &days);
    let currency = format!(r#"currency=\"{currency}\""#);
    assert!(log.contains(&currency) && log.contains(&days), "{log}");
    let settings = report["extensions"]["settings"].as_array().unwrap();
    for (setting, source) in settings.iter().zip(sources) {
        let mut all = setting["sources"].as_array().unwrap().iter();
        let from = all.find(|one| one["environment"] == environment).unwrap();
        assert_eq!(from["source"], source, "{setting}");
    }
}

/// Scenarios 1 and 2.
#[test]
fn a_file_for_an_environment_has_an_effect_only_there() {
    let shared = "currency = \"EUR\"\ndays = 30\n";
    let site = site(&[(SHARED, shared), (STAGING, "days = 1\n")]);
    has(&site, "staging", ["EUR", "1"], ["shared", "own"]);
    has(&site, "production", ["EUR", "30"], ["shared", "shared"]);
}

/// Scenario 3: what is merged takes along the files of both environments, and each reads its own.
#[test]
fn a_merge_leaves_each_environment_its_values() {
    let site = site(&[
        (SHARED, "currency = \"EUR\"\n"),
        (PRODUCTION, "days = 30\n"),
    ]);
    write(
        &site,
        "staging",
        &[(SHARED, "currency = \"USD\"\n"), (STAGING, "days = 1\n")],
    );
    has(&site, "production", ["EUR", "30"], ["shared", "own"]);
    has(&site, "staging", ["USD", "1"], ["shared", "own"]);
    let _ = site.git.merge(&site.origin, "main", "staging").unwrap();
    let _ = site.git.sign(&site.origin, "main", &signer("ana")).unwrap();
    has(&site, "production", ["USD", "30"], ["shared", "own"]);
    has(&site, "staging", ["USD", "1"], ["shared", "own"]);
    let tree = ["ls-tree", "-r", "--name-only", "main", "settings"];
    let files = site.git.run(&site.origin, &tree).unwrap();
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [PRODUCTION, STAGING, SHARED]
    );
}

/// Scenario 4.
#[test]
fn a_mistake_for_staging_is_told_everywhere_and_stops_nothing_in_production() {
    let site = site(&[
        (SHARED, "currency = \"EUR\"\n"),
        (STAGING, "days = \"SECRET\"\n"),
    ]);
    has(&site, "production", ["EUR", "14"], ["shared", "default"]);
    let (_, log) = served(&site, "production", "settings.staging.toml");
    assert!(
        log.contains("settings.staging.toml") && !log.contains("SECRET"),
        "{log}"
    );
    let (report, _) = served(&site, "staging", "is not loaded");
    let extensions = &report["extensions"];
    assert_eq!(extensions["loaded"], serde_json::json!([]));
    assert_eq!(extensions["refused"][0]["reason"], "wrong-type");
    // Whichever branch is looked at.
    let checked = fs::read(site.repository().join(STAGING)).unwrap();
    assert_eq!(checked, file("days = \"SECRET\"\n").into_bytes());
    let args = ["validate", "--site", "site/repository", "--format", "json"];
    let command = crate::process::command(&args, &[])
        .current_dir(&site.work)
        .output();
    let output = command.unwrap();
    assert_status(&output, 78);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let file = &report["files"][0];
    assert!(
        file["path"]
            .as_str()
            .unwrap()
            .ends_with("settings.staging.toml"),
        "{report}"
    );
    assert_eq!(file["problems"][0]["code"], "wrong-type");
}
