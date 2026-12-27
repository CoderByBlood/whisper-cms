//! Process tests of `whisper extension validate`
//! (specs/020-extension-packages/contracts/whisper-cli.md, US3).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use domain::extension::{Capability, FileList, Need};
use serde_json::{Value, json};
use testkit::git::Signer;
use testkit::packages::{Package, modules};

use crate::extensions::{Shop, acme, contents, gallery, publishers};
use crate::process::text;

/// The fingerprint that a package's list gives.
fn fingerprint(package: &Package) -> String {
    let list = FileList::parse(package.text("files.sha256").as_bytes()).unwrap();
    list.fingerprint().to_string()
}

/// The codes of every problem in `report`.
fn codes(report: &Value) -> Vec<&str> {
    let files = report["files"].as_array().unwrap();
    let mut codes: Vec<&str> = files
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| problem["code"].as_str().unwrap())
        .collect();
    codes.sort_unstable();
    codes
}

#[test]
fn a_good_package_is_described_with_and_without_a_site() {
    let shop = Shop::new();
    let package = gallery("1.2.0");
    let folder = shop.offer("gallery", &package);
    let before = contents(&shop.work());
    let files = package.files().iter();
    let size: usize = files
        .filter(|(path, _)| !path.starts_with("files.sha256"))
        .map(|(_, bytes)| bytes.len())
        .sum();
    let tenths = (size * 10).div_ceil(1000);
    let described = format!(
        "acme/gallery 1.2.0, a theme by acme\n\
         requires   host interface ^0.3; this version of WhisperCMS has 0.3.15\n\
         files      4, {}.{} KB\n\
         templates  jinja, 1 template\n\
         signed by  {}\n\
         package    {}\n",
        tenths / 10,
        tenths % 10,
        acme().key().fingerprint(),
        fingerprint(&package)
    );
    let (report, errors) = shop.run(&["validate", &folder], 0);
    let unchecked = "trust      not checked, like grants; name a site with --site\ncapabilities\n  none\n\
         routes\n  GET fallback\n";
    assert_eq!(
        (report, errors.as_str()),
        (format!("{described}{unchecked}"), "")
    );
    let (report, _) = shop.run(
        &["validate", "../work/gallery", "--site", "site/repository"],
        0,
    );
    let trusted = "trust      acme is a trusted publisher of this site\ncapabilities\n  none\n\
                   routes\n  GET fallback\n";
    assert_eq!(report, format!("{described}{trusted}"));
    assert_eq!(contents(&shop.work()), before, "nothing is written");

    let report = shop.report(&["validate", &folder, "--site", "site/repository"], 0);
    let mut expected = json!({
        "format": 1, "outcome": "valid", "extension": {
            "id": "acme/gallery", "version": "1.2.0", "kind": "theme", "publisher": "acme",
            "name": null, "description": null, "license": null, "homepage": null,
            "requires_host_interface": "^0.3", "host_interface": "0.3.15", "files": 4,
            "size": size, "signer": acme().key().fingerprint().to_string(),
            "package": fingerprint(&package), "trusted": true, "capabilities": [], "grant": null,
            "templates": { "language": "jinja", "names": ["post"] }, "events": [],
            "routes": ["GET fallback"],
            "locations": [],
            "regions": [],
            "widgets": [],
            "components": [],
            "media": null,
            "discovery": null,
            "not_accepted": [],
            "not_accepted_in_feeds": [],
            "emits": [],
            "listens": [],
            "endpoints": [],
            "services": [],
            "tells_of_visitors": false,
            "settings": [],
        },
        "notices": [],
        "settings_problems": [],
        "parent": null, "overrides": [], "adds": [],
    });
    assert_eq!(report, expected);
    expected["extension"]["trusted"] = Value::Null;
    assert_eq!(shop.report(&["validate", &folder], 0), expected);
}

/// specs/021-extension-sandbox-host FR-024, SC-008: what is requested, and the lines that grant it.
#[test]
fn what_a_package_requests_is_listed_with_the_lines_that_grant_it() {
    let shop = Shop::new();
    let requesting = |need| {
        let package = Package::plugin("acme/gallery", "1.0.0").requesting(Capability::Log, need);
        shop.offer("gallery", &package.signed(&acme()).unwrap())
    };
    let folder = requesting(Need::Required);
    let (report, _) = shop.run(&["validate", &folder], 0);
    let request = "capabilities\n  log  required  write lines to the site's log";
    assert!(report.ends_with(&format!("{request}\n")), "{report}");
    let extension = shop.report(&["validate", &folder], 0)["extension"].clone();
    let capability = |need: &str, granted: Value| {
        let allows = "write lines to the site's log";
        json!([{ "name": "log", "need": need, "allows": allows, "granted": granted }])
    };
    assert_eq!(
        extension["capabilities"],
        capability("required", Value::Null)
    );
    assert_eq!(extension["grant"], Value::Null);

    let site = ["validate", &folder, "--site", "site/repository"];
    let (report, _) = shop.run(&site, 0);
    let lines = "To grant them, add this to policy/grants.toml and commit it:\n\
                 \x20 schema = 1\n  kind = \"grants\"\n\n\
                 \x20 [grants.\"acme/gallery\"]\n  capabilities = [\"log\"]\n";
    assert!(
        report.ends_with(&format!("{request}  not granted\n{lines}")),
        "{report}"
    );
    let extension = shop.report(&site, 0)["extension"].clone();
    assert_eq!(
        extension["capabilities"],
        capability("required", json!(false))
    );

    // The lines work as they are shown.
    let grants = shop.site().join("policy/grants.toml");
    fs::write(&grants, extension["grant"].as_str().unwrap()).unwrap();
    let (report, _) = shop.run(&site, 0);
    assert!(
        report.ends_with(&format!("{request}  granted\n")),
        "{report}"
    );
    let extension = shop.report(&site, 0)["extension"].clone();
    assert_eq!(
        extension["capabilities"],
        capability("required", json!(true))
    );
    assert_eq!(extension["grant"], Value::Null);

    // Beside grants for another, only the entry is shown.
    let other =
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/other\"]\ncapabilities = [\"log\"]\n";
    fs::write(&grants, other).unwrap();
    requesting(Need::Optional);
    let extension = shop.report(&site, 0)["extension"].clone();
    assert_eq!(
        extension["capabilities"],
        capability("optional", json!(false))
    );
    let grant = extension["grant"].as_str().unwrap();
    assert!(grant.starts_with("# `log` is optional"), "{grant}");
    fs::write(&grants, format!("{other}\n{grant}\n")).unwrap();
    assert_eq!(shop.report(&site, 0)["extension"]["grant"], Value::Null);
}

/// specs/021-extension-sandbox-host FR-009, FR-012, FR-020.
#[test]
fn a_module_that_takes_more_than_it_requests_is_refused_and_nothing_is_run() {
    let shop = Shop::new();
    let offer = |package: Package| shop.offer("gallery", &package.signed(&acme()).unwrap());
    let plugin = || Package::plugin("acme/gallery", "1.0.0");
    let writing = modules::writing(1, "hello");
    let folder = offer(plugin().with("module.wasm", &writing));
    let report = shop.report(&["validate", &folder], 65);
    assert_eq!(codes(&report), ["capability-not-requested"]);
    let folder =
        offer(plugin().manifest_with("kind", "[capabilities.lgo]\nneed = \"required\"\nkind"));
    assert!(codes(&shop.report(&["validate", &folder], 65)).contains(&"unknown-capability"));
    // Running this would never end.
    let endless = modules::text("(module (func (export \"whispercms_start\") (loop br 0)))");
    let folder = offer(plugin().with("module.wasm", &endless));
    shop.run(&["validate", &folder], 0);
    shop.run(&["install", &folder, "--site", "site/repository"], 0);
    let output = shop.whisper(&["validate", "--site", "site/repository"], &[]);
    assert!(output.status.success());
}

#[test]
fn what_a_manifest_says_for_people_is_in_the_json_report() {
    let shop = Shop::new();
    let more = "kind = \"theme\"\nname = \"The Gallery\"\ndescription = \"Pictures\"\n\
                license = \"MIT\"\nhomepage = \"https://example.com/gallery\"";
    let package = Package::theme("acme/gallery", "1.0.0")
        .manifest_with("kind = \"theme\"", more)
        .with("assets/large.zip", &vec![7; 1_500_000])
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("gallery", &package);
    let extension = &shop.report(&["validate", &folder], 0)["extension"];
    assert_eq!(extension["name"], "The Gallery");
    assert_eq!(extension["description"], "Pictures");
    assert_eq!(extension["license"], "MIT");
    assert_eq!(extension["homepage"], "https://example.com/gallery");
    let (report, _) = shop.run(&["validate", &folder], 0);
    assert!(report.contains("files      5, 1.6 MB\n"), "{report}");
}

#[test]
fn every_mistake_is_reported_at_once_and_corrected_it_is_good() {
    let shop = Shop::new();
    let wrong = gallery("1.2.0")
        .manifest_with(
            "version = \"1.2.0\"",
            "version = \"1.2\"\nlicence = \"MIT\"",
        )
        .with("module.wasm", b"not a module")
        .with("notes.txt", b"");
    let folder = shop.offer("gallery", &wrong);
    let report = shop.report(&["validate", &folder], 65);
    assert_eq!(report["reason"], "unexpected-file");
    assert_eq!(
        codes(&report),
        [
            "bad-module",
            "changed-file",
            "changed-file",
            "invalid-value",
            "unexpected-file",
            "unknown-setting"
        ]
    );
    let (output, errors) = shop.run(&["validate", &folder], 65);
    assert_eq!(output, "");
    let manifest = format!("  --> {}", Shop::shown(Path::new(&folder)));
    assert!(errors.contains(&manifest), "{errors}");
    assert!(errors.contains("extension.toml:3:"), "{errors}");
    // Without the line breaks of the library's message.
    assert!(errors.contains("expected=[ 0x0, 0x61"), "{errors}");
    assert!(
        errors.ends_with("error: the package is invalid (6 problems in 3 files)\n"),
        "{errors}"
    );
    let folder = shop.offer("gallery", &gallery("1.2.0"));
    shop.run(&["validate", &folder], 0);
}

#[test]
fn a_package_for_another_host_interface_says_who_has_to_be_updated() {
    let shop = Shop::new();
    for (range, who) in [("^0.4", "update WhisperCMS"), ("^0.0.9", "newer version")] {
        let package = Package::plugin("acme/gallery", "1.0.0")
            .manifest_with("^0.3", range)
            .signed(&acme())
            .unwrap();
        let folder = shop.offer("gallery", &package);
        let (_, errors) = shop.run(&["validate", &folder], 65);
        for part in ["error[incompatible-host]", range, "0.3.15", who] {
            assert!(errors.contains(part), "{part} in {errors}");
        }
    }
}

#[test]
fn a_key_the_site_does_not_trust_is_refused_only_with_the_site() {
    let shop = Shop::new();
    let other = Signer::new(8).unwrap();
    let package = Package::plugin("acme/gallery", "1.0.0")
        .signed(&other)
        .unwrap();
    let folder = shop.offer("gallery", &package);
    shop.run(&["validate", &folder], 0);
    let report = shop.report(&["validate", &folder, "--site", "site/repository"], 65);
    assert_eq!(report["reason"], "untrusted-key");
    shop.trust(&publishers(&[("acme", &other)]));
    shop.run(&["validate", &folder, "--site", "site/repository"], 0);
    shop.trust("schema = 1\nkind = \"publishers\"\n[publishers.acme]\n");
    let report = shop.report(&["validate", &folder, "--site", "site/repository"], 78);
    assert_eq!(report["reason"], "invalid-policy");
    assert_eq!(codes(&report).len(), 1);
}

#[test]
fn what_is_no_folder_is_named() {
    let shop = Shop::new();
    fs::write(shop.work().join("file"), "").unwrap();
    let impossible = "<".repeat(300);
    for (args, reason, path) in [
        (vec!["validate", "nothing"], "not-found", "nothing"),
        (vec!["validate", "file"], "unreadable", "file"),
        // Neither kind of system can have this name.
        (vec!["validate", &impossible], "unreadable", &impossible),
        (
            vec!["validate", "site", "--site", "none"],
            "not-found",
            "none",
        ),
    ] {
        let report = shop.report(&args, 66);
        assert_eq!(
            (&report["reason"], &report["files"]),
            (&json!(reason), &json!([]))
        );
        let (output, errors) = shop.run(&args, 66);
        assert_eq!(output, "");
        let start = errors.split(": the folder ").next().unwrap();
        assert!(
            start.starts_with("error: ") && start.ends_with(path),
            "{errors}"
        );
    }
}

#[test]
fn a_folder_with_very_many_files_is_refused_soon() {
    let shop = Shop::new();
    let folder = shop.work().join("many");
    fs::create_dir(&folder).unwrap();
    for number in 0..2_100 {
        fs::write(folder.join(number.to_string()), "").unwrap();
    }
    let report = shop.report(&["validate", "many"], 65);
    assert_eq!(report["reason"], "too-many-files");
}

#[test]
fn nothing_of_a_package_controls_the_terminal() {
    let shop = Shop::new();
    let package = Package::plugin("acme/gallery", "1.0.0")
        .manifest_with(
            "kind = \"plugin\"",
            "kind = \"\\u001b[2J\\u202e\"\n\"\\u001b]0;x\\u0007\" = 1",
        )
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("gallery", &package);
    // Windows has no such names.
    let _ = fs::write(
        shop.work().join("gallery").join("\u{1b}[31mred\u{202e}"),
        "",
    );
    for format in ["human", "json"] {
        let output = shop.output(&["validate", &folder, "--format", format]);
        let all = text(&[output.stdout, output.stderr].concat());
        assert!(
            all.chars()
                .all(|c| c == '\n' || !c.is_control() && c != '\u{202e}'),
            "{all:?}"
        );
    }
}

#[test]
fn one_package_is_the_same_on_every_platform() {
    let package = Package::plugin("acme/gallery", "1.2.0")
        .with("module.wasm", b"\0asm\x01\0\0\0")
        .signed(&acme())
        .unwrap();
    let shop = Shop::new();
    let folder = shop.offer("gallery", &package);
    let extension = &shop.report(&["validate", &folder], 0)["extension"];
    assert_eq!(
        (extension["package"].as_str(), extension["signer"].as_str()),
        (
            Some("sha256:7066f6d1094802c44620e26f2881c5ed81d154e1794e6aa3348bafea20a67b71"),
            Some("SHA256:z/fSv0Z0RZS+Lccbc6ZoOWwt/fbj1VFJGSBKQbo4icE")
        )
    );
}

/// specs/022-event-bus-phases contracts/whisper-cli.md: the events a plugin subscribes to, what each
/// shows it, and what each needs.
#[test]
fn the_events_of_a_plugin_are_listed_with_what_they_show_and_need() {
    let shop = Shop::new();
    let package = Package::plugin("acme/stats", "1.0.0")
        .subscribing(&["request.received", "system.started"])
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Optional);
    let folder = shop.offer("stats", &package.signed(&acme()).unwrap());
    let (report, _) = shop.run(&["validate", &folder], 0);
    let events = "events\n  \
                  request.received  each visitor request: its method, path, query, and some of its \
                  headers  needs observe-requests\n  \
                  system.started    that the server is ready, and the commit it serves\n";
    assert!(report.ends_with(events), "{report}");
    assert!(
        report.contains("\n  observe-requests  optional  receive the method"),
        "{report}"
    );
    let extension = shop.report(&["validate", &folder], 0)["extension"].clone();
    assert_eq!(
        extension["events"],
        json!([
            {
                "name": "request.received",
                "shows": "each visitor request: its method, path, query, and some of its headers",
                "needs": "observe-requests"
            },
            {
                "name": "system.started",
                "shows": "that the server is ready, and the commit it serves",
                "needs": null
            }
        ])
    );
    // specs/038-sitemaps-discovery contracts/whisper-cli.md: so one that filters the sitemap is seen.
    let package = Package::plugin("acme/seo", "1.0.0")
        .subscribing(&["sitemap.entries"])
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::GuideCrawlers, Need::Required);
    let folder = shop.offer("seo", &package.signed(&acme()).unwrap());
    let (report, _) = shop.run(&["validate", &folder], 0);
    let filters = "sitemap.entries  the kind, address, and date of each entry of the sitemap, before \
                   it is written  needs guide-crawlers";
    assert!(report.contains(filters), "{report}");
    let allows =
        "guide-crawlers  required  add addresses to the sitemap, leave addresses out of it";
    assert!(report.contains(allows), "{report}");
    let plain = Package::plugin("acme/plain", "1.0.0")
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("plain", &plain);
    let (report, _) = shop.run(&["validate", &folder], 0);
    assert!(!report.contains("events"), "{report}");
    assert_eq!(
        shop.report(&["validate", &folder], 0)["extension"]["events"],
        json!([])
    );
}
