//! Process tests of `whisper extension validate`
//! (specs/020-extension-packages/contracts/whisper-cli.md, US3).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use domain::extension::FileList;
use serde_json::{Value, json};
use testkit::git::Signer;
use testkit::packages::Package;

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
         requires   host interface ^0.1; this version of WhisperCMS has 0.1.0\n\
         files      4, {}.{} KB\n\
         signed by  {}\n\
         package    {}\n",
        tenths / 10,
        tenths % 10,
        acme().key().fingerprint(),
        fingerprint(&package)
    );
    let (report, errors) = shop.run(&["validate", &folder], 0);
    let unchecked = "trust      not checked; name a site with --site\n";
    assert_eq!(
        (report, errors.as_str()),
        (format!("{described}{unchecked}"), "")
    );
    let (report, _) = shop.run(
        &["validate", "../work/gallery", "--site", "site/repository"],
        0,
    );
    let trusted = "trust      acme is a trusted publisher of this site\n";
    assert_eq!(report, format!("{described}{trusted}"));
    assert_eq!(contents(&shop.work()), before, "nothing is written");

    let report = shop.report(&["validate", &folder, "--site", "site/repository"], 0);
    let mut expected = json!({
        "format": 1, "outcome": "valid", "extension": {
            "id": "acme/gallery", "version": "1.2.0", "kind": "theme", "publisher": "acme",
            "name": null, "description": null, "license": null, "homepage": null,
            "requires_host_interface": "^0.1", "host_interface": "0.1.0", "files": 4,
            "size": size, "signer": acme().key().fingerprint().to_string(),
            "package": fingerprint(&package), "trusted": true,
        }
    });
    assert_eq!(report, expected);
    expected["extension"]["trusted"] = Value::Null;
    assert_eq!(shop.report(&["validate", &folder], 0), expected);
}

#[test]
fn what_a_manifest_says_for_people_is_in_the_json_report() {
    let shop = Shop::new();
    let more = "kind = \"theme\"\nname = \"The Gallery\"\ndescription = \"Pictures\"\n\
                license = \"MIT\"\nhomepage = \"https://example.com/gallery\"";
    let package = Package::theme("acme/gallery", "1.0.0")
        .manifest_with("kind = \"theme\"", more)
        .with("assets/large.bin", &vec![7; 1_500_000])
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
    for (range, who) in [("^0.2", "update WhisperCMS"), ("^0.0.9", "newer version")] {
        let package = Package::plugin("acme/gallery", "1.0.0")
            .manifest_with("^0.1", range)
            .signed(&acme())
            .unwrap();
        let folder = shop.offer("gallery", &package);
        let (_, errors) = shop.run(&["validate", &folder], 65);
        for part in ["error[incompatible-host]", range, "0.1.0", who] {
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
            Some("sha256:0decf5d62e8cfa2e68761f828581a7b2e10daed6d59af2b8b56a1d2037d1998b"),
            Some("SHA256:z/fSv0Z0RZS+Lccbc6ZoOWwt/fbj1VFJGSBKQbo4icE")
        )
    );
}
