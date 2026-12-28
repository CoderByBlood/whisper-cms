//! Process tests of installed extensions in `whisper serve` and `whisper validate`
//! (specs/020-extension-packages/contracts/whisper-cli.md, US2, US4).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;
use std::net::TcpListener;

use adapter_git::GixRepositories;
use application::extensions::PackagePlace;
use application::repository::SiteRepositories;
use domain::extension::{Capability, Need};
use domain::repository::RepositoryPath;
use serde_json::{Value, json};
use testkit::git::Signer;
use testkit::packages::Package;

use crate::extensions::{Shop, acme, gallery, publishers};
use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serving::{Serving, whisper};
use crate::site_repository::{ONE, Site, assert_status, short};

/// A site that trusts `acme`, with `packages` committed, each at the place of an extension's name.
pub fn site(packages: &[(&str, &Package)]) -> Site {
    let site = Site::new(ONE);
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/publishers.toml", trusted.as_bytes())]);
    for (id, package) in packages {
        commit(&site, id, package);
    }
    site
}

/// Commits `package` as the extension `id`.
pub fn commit(site: &Site, id: &str, package: &Package) {
    let files: Vec<(String, &[u8])> = package
        .files()
        .iter()
        .map(|(path, bytes)| (format!("extensions/{id}/{path}"), bytes.as_slice()))
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), *bytes))
        .collect();
    site.commit("main", &files);
}

/// The plugin `acme/plain`, signed.
fn plain() -> Package {
    Package::plugin("acme/plain", "2.0.1")
        .signed(&acme())
        .unwrap()
}

/// What `whisper serve` reports of the extensions, and its fingerprint.
pub fn served(site: &Site) -> (Value, Value) {
    let serving = Serving::pulled(site, &[]);
    follows_the_schema(&serving.report);
    let report = serving.report.clone();
    serving.kill();
    (report["extensions"].clone(), report["fingerprint"].clone())
}

/// The output for people of a `whisper serve` that ends as its address is taken, and its warnings.
pub fn told(site: &Site) -> (String, String) {
    told_with(site, &[])
}

/// The same, with the variables `env`.
pub fn told_with(site: &Site, env: &[(&str, &str)]) -> (String, String) {
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let output = whisper(site, &["serve", "--listen", &address], env)
        .output()
        .unwrap();
    assert_status(&output, 69);
    (text(&output.stdout), text(&output.stderr))
}

/// The codes of every problem that `whisper validate` reports for the site of `shop`.
pub fn codes(shop: &Shop) -> Vec<String> {
    let args = ["validate", "--site", "site/repository", "--format", "json"];
    let output = shop.whisper(&args, &[]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let files = report["files"].as_array().unwrap();
    let mut codes: Vec<String> = files
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| problem["code"].as_str().unwrap().to_owned())
        .collect();
    codes.sort_unstable();
    assert_status(&output, if codes.is_empty() { 0 } else { 78 });
    assert_eq!(report["extensions"].is_null(), !codes.is_empty());
    codes
}

#[test]
fn good_extensions_are_loaded_and_a_changed_one_is_reported() {
    let changed = Package::plugin("acme/old", "1.0.0")
        .signed(&acme())
        .unwrap()
        .with("module.wasm", b"\0asm\x01\0\0\0\0");
    let packages = [
        ("acme/gallery", &gallery("1.2.0")),
        ("acme/plain", &plain()),
        ("acme/old", &changed),
    ];
    let site = site(&packages);
    let (output, errors) = told(&site);
    assert_eq!(
        output,
        format!(
            "repository  production  main  {}\nintegrity   no problems\n\
             extensions  acme/plain 2.0.1 (plugin), acme/gallery 1.2.0 (theme, not used)\n\
             theme       none; the built-in pages are shown\n\
             index       built, 0 posts, 0 pages\n",
            short(&site.head("main"))
        )
    );
    let warning = "warning: the extension extensions/acme/old is not loaded: ";
    assert!(errors.starts_with(warning), "{errors}");
    let more = " (changed-file); `whisper validate` tells more\n";
    assert!(errors.contains(more), "{errors}");

    let (extensions, fingerprint) = served(&site);
    let loaded = extensions["loaded"].as_array().unwrap();
    let names: Vec<_> = loaded
        .iter()
        .map(|extension| (&extension["id"], &extension["version"], &extension["kind"]))
        .collect();
    assert_eq!(
        names,
        [(&json!("acme/plain"), &json!("2.0.1"), &json!("plugin"))]
    );
    let installed = extensions["installed"].as_array().unwrap();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0]["id"], "acme/gallery");
    assert_eq!(installed[0]["version"], "1.2.0");
    let refused = &extensions["refused"];
    assert_eq!(refused.as_array().unwrap().len(), 1);
    assert_eq!(refused[0]["path"], "extensions/acme/old");
    assert_eq!(refused[0]["reason"], "changed-file");
    // The same state again is the same fingerprint.
    assert_eq!(served(&site), (extensions, fingerprint));
    // A working copy that differs from the commit is refused as it is for every other file.
    let module = site.repository().join("extensions/acme/plain/module.wasm");
    fs::write(module, "").unwrap();
    assert_status(&site.whisper(&["serve"], &[], None), 65);
}

#[test]
fn without_the_publishers_key_none_is_loaded() {
    let site = site(&[
        ("acme/gallery", &gallery("1.2.0")),
        ("acme/plain", &plain()),
    ]);
    assert_eq!(served(&site).0["refused"], json!([]));
    let other = publishers(&[("acme", &Signer::new(9).unwrap())]);
    site.commit("main", &[("policy/publishers.toml", other.as_bytes())]);
    let extensions = served(&site).0;
    assert_eq!(extensions["loaded"], json!([]));
    for refused in extensions["refused"].as_array().unwrap() {
        assert_eq!(refused["reason"], "untrusted-key");
    }
    let (output, errors) = told(&site);
    assert!(output.contains("\nextensions  none\n"), "{output}");
    assert_eq!(errors.matches("(untrusted-key)").count(), 2);
}

#[test]
fn what_git_left_out_what_is_for_another_version_and_strangers_are_refused() {
    let left_out = gallery("1.2.0").without("assets/css/site.css");
    let later = Package::plugin("acme/later", "1.0.0")
        .manifest_with("^0.3", "^0.4")
        .signed(&acme())
        .unwrap();
    let earlier = Package::plugin("acme/earlier", "1.0.0")
        .manifest_with("^0.3", "^0.0.9")
        .signed(&acme())
        .unwrap();
    let site = site(&[
        ("acme/gallery", &left_out),
        ("acme/later", &later),
        ("acme/earlier", &earlier),
        ("acme/moved", &plain()),
        ("acme/plain", &plain()),
    ]);
    site.commit("main", &[("extensions/readme.txt", b"")]);
    let extensions = served(&site).0;
    assert_eq!(extensions["loaded"][0]["id"], "acme/plain");
    let refused: Vec<_> = extensions["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|refused| (&refused["path"], &refused["reason"]))
        .collect();
    assert_eq!(
        refused,
        [
            (&json!("extensions"), &json!("unexpected-file")),
            (
                &json!("extensions/acme/earlier"),
                &json!("incompatible-host")
            ),
            (&json!("extensions/acme/gallery"), &json!("missing-file")),
            (&json!("extensions/acme/later"), &json!("incompatible-host")),
            (&json!("extensions/acme/moved"), &json!("wrong-place")),
        ]
    );
    let (_, errors) = told(&site);
    let strangers = "warning: something in the folder extensions is not loaded: ";
    assert!(errors.starts_with(strangers), "{errors}");
    assert!(errors.contains("host interface ^0.4"), "{errors}");
    assert!(errors.contains("has 0.3.16"), "{errors}");
}

#[test]
fn validate_reports_every_problem_of_every_installed_extension() {
    let shop = Shop::new();
    assert_eq!(codes(&shop), [] as [&str; 0]);
    let extensions = shop.site().join("extensions");
    let install = |id: &str, package: &Package| package.write(&extensions.join(id)).unwrap();
    install("acme/gallery", &gallery("1.0.0"));
    let validate = || {
        let output = shop.whisper(&["validate", "--site", "site/repository"], &[]);
        (text(&output.stdout), text(&output.stderr))
    };
    assert!(validate().0.contains("\nchecked 1 extension\n"));
    install("acme/plain", &plain());
    assert!(validate().0.contains("\nchecked 2 extensions\n"));

    let wrong = plain()
        .with("module.wasm", b"")
        .manifest_with("version", "versoin");
    install("acme/wrong", &wrong);
    assert_eq!(
        codes(&shop),
        [
            "bad-module",
            "changed-file",
            "changed-file",
            "missing-setting",
            "unknown-setting",
            "wrong-place"
        ]
    );
    let (_, errors) = validate();
    assert!(
        errors.contains("error: extensions are invalid (6 problems in 2 files)\n"),
        "{errors}"
    );

    // With a policy that is not valid, its problems come first, and nobody's key is judged.
    shop.trust("schema = 1\nkind = \"publishers\"\n");
    let (_, errors) = validate();
    assert!(errors.starts_with("error[missing-setting]"), "{errors}");
    assert!(!errors.contains("unknown-publisher"), "{errors}");
    let last = "error: policy and extensions are invalid (7 problems in 3 files)\n";
    assert!(errors.contains(last), "{errors}");
    let post = shop.site().join("content/posts");
    fs::create_dir_all(&post).unwrap();
    fs::write(post.join("a.md"), "nothing").unwrap();
    let (_, errors) = validate();
    let last = "error: policy, content, and extensions are invalid (8 problems in 4 files)\n";
    assert!(errors.contains(last), "{errors}");
}

/// specs/021-extension-sandbox-host FR-025.
#[test]
fn validate_compares_the_grants_with_what_is_installed() {
    let shop = Shop::new();
    let install = |need| {
        let package = Package::plugin("acme/plain", "1.0.0").requesting(Capability::Log, need);
        let folder = shop.site().join("extensions/acme/plain");
        package.signed(&acme()).unwrap().write(&folder).unwrap();
    };
    let grant = |id: &str| {
        let text = format!(
            "schema = 1\nkind = \"grants\"\n\n[grants.\"{id}\"]\ncapabilities = [\"log\"]\n"
        );
        fs::write(shop.site().join("policy/grants.toml"), text).unwrap();
    };
    let args = ["validate", "--site", "site/repository"];
    let notices = || {
        let output = shop.whisper(&[&args[..], &["--format", "json"]].concat(), &[]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let notices = report["notices"].as_array().unwrap().iter();
        let notices: Vec<_> = notices
            .map(|notice| notice["code"].as_str().unwrap().to_owned())
            .collect();
        notices
    };
    install(Need::Required);
    assert_eq!(codes(&shop), ["capability-not-granted"]);
    assert_eq!(notices(), [] as [&str; 0]);
    grant("acme/plain");
    assert_eq!(codes(&shop), [] as [&str; 0]);
    let output = shop.whisper(&args, &[]);
    assert_eq!(text(&output.stderr), "");

    install(Need::Optional);
    grant("acme/gone");
    assert_eq!(codes(&shop), [] as [&str; 0]);
    assert_eq!(
        notices(),
        ["optional-not-granted", "grant-without-extension"]
    );
    let output = shop.whisper(&args, &[]);
    assert_status(&output, 0);
    let errors = text(&output.stderr);
    assert!(
        errors.starts_with("notice[optional-not-granted]: "),
        "{errors}"
    );
    assert!(
        errors.contains("\nnotice[grant-without-extension]: "),
        "{errors}"
    );
    assert!(
        errors.contains("\n    [grants.\"acme/plain\"]\n"),
        "{errors}"
    );
}

#[test]
fn validate_tells_of_an_interrupted_install_where_there_is_a_repository() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    shop.run(&["install", &folder], 0);
    let interrupted = GixRepositories::default().interrupted(4);
    let repository = interrupted.open(&shop.site()).unwrap().unwrap();
    let place = RepositoryPath::new("extensions/acme/gallery").unwrap();
    assert!(repository.place(&place, std::iter::empty(), true).is_err());
    assert_eq!(codes(&shop), ["unfinished-install"]);

    let record = shop.site().join(".git/whisper/install/record");
    let written = fs::read(&record).unwrap();
    fs::write(&record, "").unwrap();
    assert_eq!(codes(&shop), ["unfinished-install"]);
    fs::write(&record, written).unwrap();

    shop.run(&["install", &folder], 0);
    assert_eq!(codes(&shop), [] as [&str; 0]);
    // A copy of the files alone, such as an archive of a commit.
    fs::remove_dir_all(shop.site().join(".git")).unwrap();
    assert_eq!(codes(&shop), [] as [&str; 0]);
}
