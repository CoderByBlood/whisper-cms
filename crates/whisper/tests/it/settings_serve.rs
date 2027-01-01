//! Process tests of sites that set up their extensions (specs/029-extension-configuration US1).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;

use domain::extension::Need;
use serde_json::{Value, json};
use testkit::packages::Package;

use crate::callers::SHOP;
use crate::extension_load;
use crate::extensions::{Shop, acme, contents};
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::settings::{SHARED, TABLES, at, file, plugin, shop, site, write};

/// The lines of the log of `server` with something that a plugin wrote, once `wanted` is written `times`
/// times.
fn told(server: &Serving, wanted: &str, times: usize) -> String {
    for _ in 0..100 {
        if server.log().matches(wanted).count() >= times {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    server.log()
}

/// Where each setting of the first loaded extension has its value from, by name, in `production`.
fn sources(server: &Serving) -> Vec<(&str, &str)> {
    let all = server.report["extensions"]["settings"].as_array().unwrap();
    let all = all.iter().map(|one| {
        let source = &one["sources"][0];
        assert_eq!(source["environment"], "production");
        (
            one["name"].as_str().unwrap(),
            source["source"].as_str().unwrap(),
        )
    });
    all.collect()
}

/// Scenarios 2 and 3.
#[test]
fn a_plugin_reads_its_settings_in_every_phase() {
    let lines = "currency = \"EUR\"\n\n[[settings.rates]]\ncountry = \"AT\"\n\n\
                 [[settings.rates]]\ncountry = \"DE\"\nprice = 6.9\n";
    let site = site(&[("acme/shop", &shop())], &[(SHARED, lines)]);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    assert_eq!(
        sources(&server),
        [
            ("currency", "shared"),
            ("days", "default"),
            ("note", "none"),
            ("rates", "shared")
        ]
    );
    // At the start, and then when an endpoint is asked and after its answer. This is the last that it writes each time.
    let _ = server.get(&format!("{SHOP}look"));
    let log = told(&server, "other=-4", 3);
    let rates = r#"rates=[{\"country\":\"AT\",\"price\":4.5},{\"country\":\"DE\",\"price\":6.9}]"#;
    // A name that it does not declare is no setting, and one without a value says so.
    for wanted in [
        r#"currency=\"EUR\""#,
        "days=14",
        "note=-3",
        rates,
        "other=-4",
    ] {
        assert_eq!(log.matches(wanted).count(), 3, "{wanted}: {log}");
    }
}

/// Scenario 4.
#[test]
fn changed_settings_have_an_effect_at_the_next_start() {
    let shop = plugin("acme/shop", TABLES, Need::Required, &["days"]);
    let lines = "currency = \"EUR\"\ndays = 30\n";
    let site = site(&[("acme/shop", &shop)], &[(SHARED, lines)]);
    let server = Serving::start(&site, &[]);
    write(&site, &[(SHARED, "currency = \"EUR\"\ndays = 31\n")]);
    assert_eq!(site.pull(&[]).status.code(), Some(0));
    let _ = server.get(&format!("{SHOP}look"));
    let log = told(&server, "days=30", 3);
    assert_eq!(log.matches("days=30").count(), 3, "{log}");
    assert!(!log.contains("days=31"), "{log}");
    drop(server);
    let server = Serving::start(&site, &[]);
    let log = server.log_with(&["days=31"]);
    assert!(log.contains("days=31") && !log.contains("days=30"), "{log}");
}

/// Edge case: every setting has a default, and there is no file.
#[test]
fn a_plugin_needs_no_file_when_everything_has_a_default() {
    let tables = "[settings.days]\ntype = \"integer\"\ndefault = 14\n";
    let shop = plugin("acme/shop", tables, Need::Required, &["days"]);
    let site = site(&[("acme/shop", &shop)], &[]);
    let server = Serving::start(&site, &[]);
    assert_eq!(sources(&server), [("days", "default")]);
    let log = server.log_with(&["days=14"]);
    assert!(log.contains("days=14"), "{log}");
}

/// FR-025: what was made before there were settings.
#[test]
fn an_extension_without_settings_is_as_before() {
    let other = Package::plugin("acme/other", "1.0.0");
    let other = other.signed(&acme()).unwrap();
    let site = extension_load::site(&[("acme/other", &other)]);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let extensions = &server.report["extensions"];
    assert_eq!(extensions["loaded"][0]["id"], "acme/other");
    assert_eq!(extensions["settings"], json!([]));
    let log = server.log();
    assert!(!log.contains("settings"), "{log}");
}

/// FR-009.
#[test]
fn packages_come_and_go_and_leave_the_files_as_they_are() {
    let shops = Shop::new();
    let settings = shops.site().join("settings");
    let folder = settings.join("acme/shop");
    fs::create_dir_all(&folder).unwrap();
    // Not as a tool would write it.
    let text = file("currency   =   \"EUR\" # Euro\r\n");
    fs::write(folder.join("settings.toml"), &text).unwrap();
    let before = contents(&settings);
    let packages = ["1.0.0", "2.0.0"];
    for version in packages {
        let package = at("acme/shop", version, TABLES, Need::Required, &["days"]);
        let package = shops.offer("shop", &package);
        let args = [
            "install",
            &package,
            "--site",
            "site/repository",
            "--replace",
        ];
        let _ = shops.run(&args, 0);
        assert_eq!(contents(&settings), before);
    }
    fs::remove_dir_all(shops.site().join("extensions/acme/shop")).unwrap();
    let output = shops.whisper(
        &["validate", "--site", "site/repository", "--format", "json"],
        &[],
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let notices = report["notices"].as_array().unwrap();
    let codes: Vec<_> = notices.iter().map(|one| &one["code"]).collect();
    assert_eq!(codes, ["settings-not-installed"], "{report}");
    assert_eq!(contents(&settings), before);
}
