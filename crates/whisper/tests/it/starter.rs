//! `whisper extension new`, in each language (specs/024-extension-sdk US4, FR-011, FR-019,
//! FR-020, SC-002, and SC-007): the project it writes builds, tests, and runs unchanged.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::extensions::{Shop, acme, publishers};
use crate::sdk::authors_cargo;
use crate::sdk_serve::{BOTH, said_by, served, signed, site_with};
use crate::serving::Serving;
use crate::site::arg;

/// The checkout of WhisperCMS that the new projects get the SDK from.
pub fn repository() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Shop::shown(&root)
}

/// The names of what is in `folder`, in order.
fn listing(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn what_is_refused_writes_nothing() {
    let shop = Shop::new();
    let work = shop.work();
    fs::create_dir(work.join("full")).unwrap();
    fs::write(work.join("full/notes.txt"), "mine").unwrap();
    fs::write(work.join("file"), "").unwrap();
    let before = listing(&work);
    let rust = ["--language", "rust"];
    let new = |folder: &str, id: &str, more: &[&str]| -> Vec<String> {
        ["new", folder, "--id", id]
            .iter()
            .chain(more)
            .map(|one| (*one).to_owned())
            .collect()
    };
    let report = |args: &[String], status: i32| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        shop.report(&args, status)
    };
    let invalid = report(&new("p", "Acme", &rust), 2);
    assert_eq!(invalid["reason"], "invalid-value");
    assert!(
        invalid["message"]
            .as_str()
            .unwrap()
            .starts_with("--id Acme: ")
    );
    let empty_tag = report(
        &new("p", "acme/p", &["--language", "rust", "--sdk", "git:"]),
        2,
    );
    assert_eq!(empty_tag["reason"], "invalid-value");
    let unknown = shop.output(&["new", "p", "--id", "acme/p", "--language", "cobol"]);
    assert_eq!(unknown.status.code(), Some(2));
    let full = report(&new("full", "acme/p", &rust), 73);
    assert_eq!(full["reason"], "not-empty");
    assert_eq!(listing(&work.join("full")), ["notes.txt"]);
    for folder in ["file", "file/p"] {
        let refused = report(&new(folder, "acme/p", &rust), 73);
        assert_eq!(refused["reason"], "cannot-write", "{folder}");
        let message = refused["message"].as_str().unwrap();
        assert!(message.contains("nothing of it is left"), "{message}");
    }
    assert_eq!(listing(&work), before);
}

#[test]
fn only_the_folder_is_written_and_the_sdk_is_this_version_by_default() {
    let shop = Shop::new();
    let work = shop.work();
    fs::create_dir(work.join("empty")).unwrap();
    let before = listing(&work);
    let written = shop.report(
        &["new", "made", "--id", "acme/seo", "--language", "rust"],
        0,
    );
    assert_eq!(written["outcome"], "written");
    assert_eq!(written["id"], "acme/seo");
    assert_eq!(written["kind"], "plugin");
    assert_eq!(written["language"], "rust");
    assert_eq!(
        written["files"],
        serde_json::json!([
            "Cargo.toml",
            "src/lib.rs",
            "tests/hello.toml",
            "tests/notice.toml",
            "tests/hello.rs",
            "README.md",
            ".gitignore"
        ])
    );
    let mut after = before.clone();
    after.push("made".to_owned());
    after.sort();
    assert_eq!(listing(&work), after);
    let cargo = fs::read_to_string(work.join("made/Cargo.toml")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert!(cargo.contains(&format!("tag = \"v{version}\"")), "{cargo}");
    assert!(cargo.contains("name = \"acme-seo\""), "{cargo}");
    assert!(
        cargo.contains("id = \"acme/seo\"\nname = \"Seo\""),
        "{cargo}"
    );
    // An empty folder is taken as it is, and a commit is a `rev`.
    let (shown, _) = shop.run(
        &[
            "new",
            "empty",
            "--id",
            "acme/seo",
            "--language",
            "assemblyscript",
            "--sdk",
            "git:91201c8",
        ],
        0,
    );
    assert!(shown.starts_with("wrote the plugin acme/seo, in AssemblyScript, in "));
    assert!(shown.contains("\n  package.json\n"), "{shown}");
    assert!(
        shown.contains("\n  npm install\n  whisper extension build\n"),
        "{shown}"
    );
    let package = fs::read_to_string(work.join("empty/package.json")).unwrap();
    assert!(
        package.contains("\"git+https://github.com/CoderByBlood/whisper-cms.git#91201c8\""),
        "{package}"
    );
    assert_eq!(listing(&work), after);
}

/// `npm` as each platform names it.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

/// Gives the project at `folder` a lock file with the registry's packages of the fixture plugins.
/// `npm ci` of the `tests` guardrail keeps their archives, but not the registry's lists of versions,
/// which npm asks for where there is no lock file. npm adds the SDK to it by itself.
fn lock(folder: &Path) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/assemblyscript");
    let text = fs::read_to_string(fixtures.join("package-lock.json")).unwrap();
    let mut lock: serde_json::Value = serde_json::from_str(&text).unwrap();
    lock["packages"]
        .as_object_mut()
        .unwrap()
        .retain(|name, package| name.starts_with("node_modules/") && package["link"] != true);
    fs::write(folder.join("package-lock.json"), lock.to_string()).unwrap();
}

/// Writes a project of `kind` in `language` named `fixtures/starter-<language>` beside the site, and
/// installs what it needs, without the network.
pub fn project(shop: &Shop, kind: &str, language: &str) -> PathBuf {
    made(shop, "starter", &["--kind", kind], language)
}

/// The same for a plugin that provides media, named `fixtures/cloud-<language>`.
pub fn provider_project(shop: &Shop, language: &str) -> PathBuf {
    made(shop, "cloud", &["--media"], language)
}

/// Writes the project `fixtures/<name>-<language>`, of what `kind` says.
fn made(shop: &Shop, name: &str, kind: &[&str], language: &str) -> PathBuf {
    let folder = shop.work().join(format!("{name}-{language}"));
    let id = format!("fixtures/{name}-{language}");
    let sdk = repository();
    let folder_arg = arg(&folder);
    let new = [
        "new",
        &folder_arg,
        "--id",
        &id,
        "--language",
        language,
        "--sdk",
        &sdk,
    ];
    shop.run(&[&new, kind].concat(), 0);
    if language == "assemblyscript" {
        lock(&folder);
        let installed = Command::new(NPM)
            .args(["install", "--offline", "--no-audit", "--no-fund"])
            .current_dir(&folder)
            .output()
            .unwrap();
        assert!(
            installed.status.success(),
            "{}",
            String::from_utf8_lossy(&installed.stderr)
        );
    }
    folder
}

/// Builds the project at `folder` without the network, and gives its module.
pub fn build(shop: &Shop, folder: &Path) -> Vec<u8> {
    let output = shop.whisper(
        &["extension", "build", &arg(folder)],
        &[("CARGO_NET_OFFLINE", "true")],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::read(folder.join("package/module.wasm")).unwrap()
}

/// A new project of `language`, unchanged: it builds twice with the same bytes, its tests pass,
/// and sealed, signed, validated, and installed, it logs its line in a server.
fn starts_and_runs(language: &str) {
    let shop = Shop::new();
    shop.trust(&publishers(&[("fixtures", &acme())]));
    let folder = project(&shop, "plugin", language);
    let module = build(&shop, &folder);
    assert_eq!(build(&shop, &folder), module, "{language}");
    assert!(
        module.len() <= 256 << 10,
        "{language}: {} bytes",
        module.len()
    );
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("3 tests, 0 failed\n"), "{tested}");
    if language == "rust" {
        let output = authors_cargo(&folder)
            .args(["test", "--offline"])
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
    }
    let package = folder.join("package");
    shop.run(&["seal", &arg(&package)], 0);
    let list = fs::read(package.join("files.sha256")).unwrap();
    let signature = acme().sign("whispercms-extension", &list).unwrap();
    fs::write(package.join("files.sha256.sig"), signature).unwrap();
    let valid = shop.report(&["validate", &arg(&package)], 0);
    assert_eq!(valid["outcome"], "valid", "{language}");
    let installed = shop.report(&["install", &arg(&package), "--site", "site/repository"], 0);
    assert_eq!(installed["outcome"], "installed", "{language}");
    let id = format!("fixtures/starter-{language}");
    let site = site_with(&[(id.clone(), signed(&package))], &[(id.clone(), BOTH)]);
    let shown = served(&site, &[("/hello", &[])], "text=\"/hello\"");
    assert_eq!(said_by(&shown, &id), ["/hello"], "{language}");
    // Its component is for every author of the site.
    let tag = format!("fixtures-starter-{language}-notice");
    let page = "---\ntitle: Tin\nauthor: ana\nstatus: published\n---\n";
    let page = format!("{page}<{tag} kind=\"warning\">\n\nDo not shake.\n\n</{tag}>\n");
    site.commit("main", &[("content/pages/tin.md", page.as_bytes())]);
    let page = Serving::pulled(&site, &[]).get("/tin/").text();
    let shown = "<div>\n<p><strong>Warning</strong></p>\n\n<p>Do not shake.</p>\n\n</div>";
    assert!(page.contains(shown), "{language}: {page}");
}

#[test]
fn a_new_rust_project_builds_tests_and_runs_unchanged() {
    starts_and_runs("rust");
}

#[test]
fn a_new_assemblyscript_project_builds_tests_and_runs_unchanged() {
    starts_and_runs("assemblyscript");
}
