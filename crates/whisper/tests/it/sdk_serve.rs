//! `whisper serve` with plugins built by `whisper extension build`, in each language
//! (specs/024-extension-sdk, US1 and FR-008).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use testkit::http::ask;
use testkit::packages::Package;

use crate::events::{CTRL_C, by_whom, serving};
use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::process::run;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// The languages, as the fixtures' folders name them.
const LANGUAGES: [&str; 2] = ["rust", "assemblyscript"];

/// The fixture `name` of `language`, built by `whisper extension build`, sealed, and signed by
/// the key that the sites below trust for the publisher `fixtures`.
pub fn built(language: &str, name: &str) -> Package {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sdk")
        .join(language)
        .join(name);
    let out = tempfile::tempdir().unwrap();
    let folder = out.path().join("package");
    let (project, folder_arg) = (project.display().to_string(), folder.display().to_string());
    let output = run(&["extension", "build", &project, "--out", &folder_arg], &[]).unwrap();
    assert_status(&output, 0);
    signed(&folder)
}

/// The package built in `folder`, sealed, and signed by the key that the sites below trust for
/// the publisher `fixtures`.
pub fn signed(folder: &Path) -> Package {
    let package = Package::plugin("fixtures/unused", "0.0.0");
    let files = files_of(folder);
    let package = files
        .iter()
        .fold(package, |package, (path, bytes)| package.with(path, bytes));
    package.signed(&acme()).unwrap()
}

/// Every file of `folder` but a list and its signature: its path from there, with `/`, and its bytes.
pub fn files_of(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            let below = files_of(&path).into_iter();
            found.extend(below.map(|(inner, bytes)| (format!("{name}/{inner}"), bytes)));
        } else if !name.starts_with("files.sha256") {
            found.push((name, fs::read(&path).unwrap()));
        }
    }
    found.sort();
    found
}

/// A site with a page, the plugins `plugins` of `language`, and `grants`, each a plugin with the
/// capabilities it is granted.
pub fn site(language: &str, plugins: &[&str], grants: &[(&str, &[&str])]) -> Site {
    let packages: Vec<(String, Package)> = plugins
        .iter()
        .map(|name| (format!("fixtures/{name}"), built(language, name)))
        .collect();
    let grants: Vec<(String, &[&str])> = grants
        .iter()
        .map(|(name, capabilities)| (format!("fixtures/{name}"), *capabilities))
        .collect();
    site_with(&packages, &grants)
}

/// A site with a page, the plugins `packages` by identity, and `grants`, each an identity with the
/// capabilities it is granted.
pub fn site_with(packages: &[(String, Package)], grants: &[(String, &[&str])]) -> Site {
    let site = Site::new(ONE);
    let trusted = publishers(&[("fixtures", &acme())]);
    let page = b"---\ntitle: About\nauthor: ana\nstatus: published\n---\nUs\n";
    site.commit(
        "main",
        &[
            ("policy/publishers.toml", trusted.as_bytes()),
            ("site.toml", site_toml(ONE).as_bytes()),
            ("content/pages/about.md", page),
        ],
    );
    for (id, package) in packages {
        commit(&site, id, package);
    }
    let grants: Vec<String> = grants
        .iter()
        .map(|(id, capabilities)| {
            let capabilities: Vec<String> = capabilities
                .iter()
                .map(|one| format!("\"{one}\""))
                .collect();
            format!(
                "\n[grants.\"{id}\"]\ncapabilities = [{}]\n",
                capabilities.join(", ")
            )
        })
        .collect();
    let grants = format!("schema = 1\nkind = \"grants\"\n{}", grants.concat());
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    site
}

/// Serves `site`, asks for each of `requests` (a path and headers) and waits until the server showed
/// `sent` once for each, then stops the server and gives what it showed.
pub fn served(site: &Site, requests: &[(&str, &[&str])], sent: &str) -> String {
    let (mut terminal, address) = serving(site);
    for (index, (path, headers)) in requests.iter().enumerate() {
        ask(address, "GET", path, headers).unwrap();
        // The handlers of `response.sent` run after the answer, which does not wait for them.
        terminal.wait_for_times(sent, index + 1);
    }
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    shown
}

/// What `id` said, in order.
pub fn said_by(shown: &str, id: &str) -> Vec<String> {
    by_whom(shown)
        .into_iter()
        .filter(|(who, _)| who == id)
        .map(|(_, text)| text)
        .collect()
}

pub const BOTH: &[&str] = &["log", "observe-requests"];

/// Two plugins of `language` each hear only what they subscribe to.
/// Each language has a test of its own, as the builds take a while.
fn hears_what_it_subscribes_to(language: &str) {
    let site = site(
        language,
        &["hello", "two"],
        &[("hello", BOTH), ("two", BOTH)],
    );
    // `two` logs each path too, so the last thing said for a request is its path.
    let shown = served(&site, &[("/hello", &[])], "text=\"/hello\"");
    let commit = site.head("main");
    assert_eq!(said_by(&shown, "fixtures/hello"), ["/hello"], "{language}");
    assert_eq!(
        said_by(&shown, "fixtures/two"),
        [commit.as_str(), "/hello"],
        "{language}"
    );
}

#[test]
fn each_plugin_hears_only_what_it_subscribes_to_in_rust() {
    hears_what_it_subscribes_to("rust");
}

#[test]
fn each_plugin_hears_only_what_it_subscribes_to_in_assemblyscript() {
    hears_what_it_subscribes_to("assemblyscript");
}

#[test]
fn a_handler_per_event_hears_each_in_its_phase_and_what_was_cut() {
    let long = format!("User-Agent: {}", "a".repeat(5 << 10));
    for language in LANGUAGES {
        let site = site(language, &["each"], &[("each", BOTH)]);
        let shown = served(
            &site,
            &[("/about/", &[]), ("/about/", &[long.as_str()])],
            "text=\"response.sent ",
        );
        let said = said_by(&shown, "fixtures/each");
        let status = said
            .iter()
            .find_map(|text| text.strip_prefix("response.sent "))
            .and_then(|rest| rest.split(' ').next())
            .unwrap()
            .to_owned();
        let commit = site.head("main");
        let request = |cut: &str| {
            [
                format!("request.received /about/ cut=[{cut}]"),
                "content.resolved /about/ cut=[]".to_owned(),
                format!("response.answering {status} cut=[]"),
                format!("response.sent {status} cut=[]"),
            ]
        };
        let expected: Vec<String> = std::iter::once(format!("system.started {commit} cut=[]"))
            .chain(request(""))
            .chain(request("headers.user-agent"))
            .chain([format!("system.stopping {commit} cut=[]")])
            .collect();
        assert_eq!(said, expected, "{language}");
    }
}

/// A plugin of `language` goes on without its optional log.
/// Each language has a test of its own, as the builds take a while.
fn optional_log_is_denied(language: &str) {
    let granted = site(language, &["optional"], &[("optional", BOTH)]);
    let shown = served(&granted, &[("/a", &[])], "text=\"/a\"");
    assert_eq!(said_by(&shown, "fixtures/optional"), ["/a"], "{language}");

    let denied = site(
        language,
        &["optional"],
        &[("optional", &["observe-requests"])],
    );
    let shown = served(
        &denied,
        &[("/a", &[]), ("/b", &[])],
        "was denied a capability",
    );
    assert_eq!(said_by(&shown, "fixtures/optional"), Vec::<String>::new());
    let denials = shown.matches("was denied a capability").count();
    assert_eq!(denials, 2, "{language}: {shown}");
    assert!(
        !shown.contains("an invocation of an extension failed"),
        "{language}: {shown}"
    );
}

#[test]
fn an_optional_log_that_is_not_granted_is_denied_to_the_handler_and_logged_in_rust() {
    optional_log_is_denied("rust");
}

#[test]
fn an_optional_log_that_is_not_granted_is_denied_to_the_handler_and_logged_in_assemblyscript() {
    optional_log_is_denied("assemblyscript");
}
