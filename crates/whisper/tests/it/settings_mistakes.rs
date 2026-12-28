//! Process tests of mistakes in the settings that a site gives its extensions
//! (specs/029-extension-configuration US2).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;

use domain::extension::{Capability, Need};
use serde_json::{Value, json};
use testkit::packages::{Package, modules};

use crate::callers::SHOP;
use crate::extensions::{Shop, acme, check_report};
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::settings::{SHARED, TABLES, at, file, plugin, shop, site};
use crate::site_repository::assert_status;
use crate::themes::{THEME, everything, shown, theme};

const DAYS: &str = "[settings.days]\ntype = \"integer\"\ndefault = 14\n";

/// Writes the settings `text` to `path` in the working copy of `shops`.
fn put(shops: &Shop, path: &str, text: &str) {
    let path = shops.site().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every problem that `whisper validate` has with the site, as `file:line:column setting code`, with its
/// help.
fn problems(shops: &Shop) -> Vec<(String, String)> {
    let output = shops.whisper(
        &["validate", "--site", "site/repository", "--format", "json"],
        &[],
    );
    assert_status(&output, 78);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let files = report["files"].as_array().unwrap().iter();
    let all = files.flat_map(|file| {
        let path = file["path"].as_str().unwrap().replace('\\', "/");
        let path = path.rsplit_once("repository/").unwrap().1.to_owned();
        let problems = file["problems"].as_array().unwrap().iter();
        problems.map(move |one| {
            let [line, column, setting, code, help] = ["line", "column", "setting", "code", "help"]
                .map(|name| match &one[name] {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                });
            (format!("{path}:{line}:{column} {setting} {code}"), help)
        })
    });
    all.collect()
}

/// Scenarios 1, 2, 3, and 5: also without any grant (research R6).
#[test]
fn every_mistake_is_told_at_its_place_in_one_run() {
    let shops = Shop::new();
    let package = shops.offer("shop", &shop());
    let _ = shops.run(&["install", &package, "--site", "site/repository"], 0);
    let text = file(
        "curency = \"EUR\"\ndays = \"fourteen\"\n\n[[settings.rates]]\ncountry = \"AT\"\n\n\
         [[settings.rates]]\ncountry = \"DEU\"\nprice = -1\n",
    );
    put(&shops, SHARED, &text);
    put(
        &shops,
        "settings/acme/shop/settings.nowhere.toml",
        &file(""),
    );
    put(&shops, "settings/readme.md", "hello");
    let found = problems(&shops);
    let places: Vec<_> = found.iter().map(|(place, _)| place.as_str()).collect();
    assert_eq!(
        places,
        [
            "extensions/acme/shop/extension.toml:null:null capabilities.read-settings \
             capability-not-granted",
            "settings/acme/shop/settings.nowhere.toml:null:null null unknown-environment",
            "settings/readme.md:null:null null unexpected-file",
            "settings/acme/shop/settings.toml:4:1 curency unknown-setting",
            "settings/acme/shop/settings.toml:5:8 days wrong-type",
            "settings/acme/shop/settings.toml:11:11 rates[2].country invalid-value",
            "settings/acme/shop/settings.toml:12:9 rates[2].price invalid-value",
            "settings/acme/shop/settings.toml:null:null currency missing-setting",
        ]
    );
    let help = |at: usize| found[at].1.as_str();
    assert_eq!(help(3), "did you mean `currency`?");
    assert_eq!(
        help(7),
        "add this to `settings/acme/shop/settings.toml` below `[settings]`, with your value:\n\
         currency = \"EUR\"\n"
    );
}

/// What keeps the files of every extension from being known.
#[test]
fn a_folder_that_cannot_be_read_is_told_once() {
    let shops = Shop::new();
    for name in ["acme/one", "acme/two"] {
        let package = plugin(name, DAYS, Need::Optional, &["days"]);
        let folder = shops.offer(name.trim_start_matches("acme/"), &package);
        let _ = shops.run(&["install", &folder, "--site", "site/repository"], 0);
    }
    // More than there may be files and folders.
    let folder = shops.site().join("settings");
    fs::create_dir_all(&folder).unwrap();
    for number in 0..=5_000 {
        fs::write(folder.join(number.to_string()), "").unwrap();
    }
    let found = problems(&shops);
    let places: Vec<_> = found.iter().map(|(place, _)| place.as_str()).collect();
    assert_eq!(places, ["settings:null:null null too-many-files"]);
}

/// Scenario 4.
#[test]
fn a_server_starts_without_the_extension_and_says_why() {
    let lines = "currency = \"SECRET\"\ndays = 91\n";
    let other = plugin("acme/other", DAYS, Need::Optional, &["days"]);
    let packages = [("acme/other", &other), ("acme/shop", &shop())];
    let site = site(&packages, &[(SHARED, lines)]);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let extensions = &server.report["extensions"];
    let loaded = extensions["loaded"].as_array().unwrap();
    assert_eq!(loaded.len(), 1, "{extensions}");
    assert_eq!(loaded[0]["id"], "acme/other");
    assert_eq!(extensions["refused"][0]["path"], "extensions/acme/shop");
    assert_eq!(extensions["refused"][0]["reason"], "invalid-value");
    assert_eq!(server.get(&format!("{SHOP}look")).status, 404);
    assert_eq!(server.get("/about/").status, 200);
    let log = server.log_with(&["acme/shop"]);
    assert!(
        log.contains("is not loaded") && !log.contains("SECRET"),
        "{log}"
    );
}

/// Scenario 4, for the theme that shows the site: the built-in pages take its place.
#[test]
fn the_default_theme_shows_a_site_whose_theme_has_wrong_settings() {
    let module = modules::answering(&[], &[&everything("fallback")]);
    let own = theme(&["GET fallback"], &module)
        .requesting(Capability::ReadSettings, Need::Optional)
        .stating("[settings.columns]\ntype = \"integer\"\ndefault = 2\nmax = 4\n");
    let own = own.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &own)]);
    let path = "settings/acme/plain/settings.toml";
    let mark = "<p>fallback, page</p>";
    for (columns, by_theme) in [(3, true), (5, false)] {
        crate::settings::write(&site, &[(path, &format!("columns = {columns}\n"))]);
        let server = Serving::pulled(&site, &[]);
        let page = server.get_in_time("/about/", |page| page.text().contains(mark) == by_theme);
        assert_eq!(page.status, 200);
        assert!(page.text().contains("Who we are"));
        assert_eq!(page.text().contains(mark), by_theme, "{}", page.text());
        let warning = "the site is shown on the built-in pages";
        if by_theme {
            assert!(!server.log().contains(warning), "{}", server.log());
        } else {
            server.log_with(&[warning]);
        }
        drop(server);
        site.forget_served();
    }
}

/// Scenario 6.
#[test]
fn a_new_version_says_what_no_longer_fits_and_is_installed() {
    let shops = Shop::new();
    let install = |package: &Package| {
        let folder = shops.offer("shop", package);
        let args = ["install", &folder, "--site", "site/repository", "--replace"];
        let (text, _) = shops.run(&args, 0);
        text
    };
    let lines = "currency = \"USD\"\ndays = 30\nnote = \"hi\"\n";
    put(&shops, SHARED, &file(lines));
    let text = install(&shop());
    assert!(!text.contains("changed settings"), "{text}");
    assert!(!text.contains("do not fit"), "{text}");
    // `days` has another rule, `note` is gone, and `shop` is new and needed.
    let tables = TABLES
        .replace("max = 90", "max = 20")
        .replace("[settings.note]\ntype = \"text\"\n", "")
        + "[settings.shop]\ntype = \"text\"\nrequired = true\n";
    let new = at("acme/shop", "2.0.0", &tables, Need::Required, &["days"]);
    let folder = shops.offer("shop", &new);
    let args = ["validate", &folder, "--site", "site/repository"];
    let (text, _) = shops.run(&args, 0);
    let wrong = "The site's settings do not fit, so a server would not load the extension:\n";
    assert!(text.contains(wrong), "{text}");
    let args = ["install", &folder, "--site", "site/repository", "--replace"];
    let report = shops.report(&args, 0);
    check_report(&report);
    let changes = json!([
        { "name": "days", "change": "changed" },
        { "name": "note", "change": "removed" },
        { "name": "shop", "change": "added" },
    ]);
    assert_eq!(report["setting_changes"], changes);
    let problems = report["settings_problems"][0]["problems"]
        .as_array()
        .unwrap();
    let codes: Vec<_> = problems.iter().map(|one| &one["code"]).collect();
    assert_eq!(
        codes,
        ["invalid-value", "unknown-setting", "missing-setting"]
    );
    // Again with the old one, for people.
    let text = install(&shop());
    let changes = "changed settings\n  days  changed\n  note  added\n  shop  removed\n";
    assert!(text.contains(changes), "{text}");
    let text = install(&new);
    assert!(text.contains(wrong) && text.contains("shop = "), "{text}");
}
