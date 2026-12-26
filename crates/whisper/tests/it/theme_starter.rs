//! `whisper extension new --kind theme`, in each language (specs/025-theme-runtime US5, FR-027, and
//! SC-007): the project it writes builds, passes its tests, and shows every kind of page unchanged.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use crate::default_theme::{packaged, shown_by_default, test_site};
use crate::extensions::{Shop, acme, publishers};
use crate::sdk::authors_cargo;
use crate::sdk_serve::signed;
use crate::serving::Serving;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_parity::site_of;

/// An address of each kind of page of the starter's site, its status, and what its page has.
const PAGES: [(&str, u16, &str); 15] = [
    ("/", 200, "<h1>Sea &amp; Salt</h1>"),
    ("/page/2/", 200, "Page 2 of 4"),
    ("/2026/12/17/first/", 200, "<h1>First</h1>"),
    ("/about/team/", 200, "<h1>Team</h1>"),
    ("/category/boats/", 200, "<p>What floats</p>"),
    ("/tag/wood/", 200, "<h1>wood</h1>"),
    ("/author/ana/", 200, "<h1>By ana</h1>"),
    ("/2026/", 200, "<h1>2026</h1>"),
    ("/2026/12/", 200, "<h1>2026-12</h1>"),
    ("/recipes/", 200, "<h1>Recipes</h1>"),
    ("/recipes/soup/", 200, "<h1>Soup</h1>"),
    (
        "/search/",
        200,
        "<form role=\"search\" action=\"/search/\">",
    ),
    ("/search/?q=one", 200, "3 results for “one”"),
    ("/search/page/2/?q=one", 200, "Page 2 of 2"),
    ("/nothing/", 404, "<h1>Not found</h1>"),
];

/// What the theme in `project`, which `server` shows, has and says is what the default theme does, but for
/// its name and version (specs/032-default-theme FR-029, FR-030, and SC-009).
fn is_the_default_theme(project: &Path, server: &Serving) {
    let named = |text: String| -> Vec<String> {
        let lines = text.lines().map(str::to_owned);
        let own = |line: &String| {
            let mut own = ["id = ", "name = ", "version = "].into_iter();
            own.any(|start| line.starts_with(start))
        };
        lines.filter(|line| !own(line)).collect()
    };
    let manifest = fs::read_to_string(project.join("package/extension.toml")).unwrap();
    assert_eq!(named(manifest), named(packaged().text("extension.toml")));
    let default = Serving::start(&shown_by_default(&test_site()), &[]);
    for (address, ..) in PAGES {
        let (ours, defaults) = (server.get(address), default.get(address));
        assert_eq!(ours.status, defaults.status, "{address}");
        assert_eq!(ours.text(), defaults.text(), "{address}");
    }
}

/// A new theme in `language`, unchanged: it builds twice with the same bytes, its tests pass, and
/// signed, it shows every kind of page in a server.
fn starts_and_shows_every_page(language: &str) {
    let shop = Shop::new();
    shop.trust(&publishers(&[("fixtures", &acme())]));
    let folder = project(&shop, "theme", language);
    let module = build(&shop, &folder);
    assert_eq!(build(&shop, &folder), module, "{language}");
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("5 tests, 0 failed\n"), "{tested}");
    if language == "rust" {
        let output = authors_cargo(&folder)
            .args(["test", "--offline"])
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
    }
    let id = format!("fixtures/starter-{language}");
    let package = signed(&folder.join("package"));
    let site = site_of(
        &folder.join("tests/site"),
        &id,
        &package,
        "\"log\", \"read-content\"",
    );
    let server = Serving::start(&site, &[]);
    for (address, status, part) in PAGES {
        let reply = server.get(address);
        assert_eq!(reply.status, status, "{language} {address}");
        // A built-in page would have the title, but not the switch of the modes.
        let page = reply.text();
        assert!(page.contains(part), "{language} {address}: {page}");
        assert!(page.contains("id=\"mode\""), "{language} {address}: {page}");
        assert!(page.contains("name=\"q\""), "{language} {address}: {page}");
        assert_eq!(reply.header("set-cookie"), None, "{language} {address}");
    }
    is_the_default_theme(&folder, &server);
    // The script of the modes is before the body, and is not put off.
    let home = server.get("/").text();
    let (head, _) = home.split_once("<body>").unwrap();
    let (_, script) = head.split_once("<script src=\"").unwrap();
    let (script, rest) = script.split_once('"').unwrap();
    assert!(rest.starts_with("></script>"), "{rest}");
    let kept = server.get(script);
    assert_eq!(kept.status, 200);
    let written = fs::read_to_string(folder.join("assets/mode.js")).unwrap();
    assert_eq!(kept.text(), written);
}

#[test]
fn a_new_rust_theme_builds_tests_and_shows_every_page_unchanged() {
    starts_and_shows_every_page("rust");
}

#[test]
fn a_new_assemblyscript_theme_builds_tests_and_shows_every_page_unchanged() {
    starts_and_shows_every_page("assemblyscript");
}
