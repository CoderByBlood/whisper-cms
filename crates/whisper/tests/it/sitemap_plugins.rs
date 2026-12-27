//! Process tests of themes and plugins that decide about the sitemap (specs/038-sitemaps-discovery US8).

use std::fs;
use std::path::PathBuf;

use domain::extension::{Capability, Need};
use testkit::packages::{Package, modules};

use crate::crawling::{addresses, crawled, start, writings};
use crate::extensions::Shop;
use crate::plugin_content::{LANGUAGES, theme};
use crate::sdk::{fixture, test_report, tests_project};
use crate::sdk_serve::{built, files_of};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site};
use crate::theme_parity::{extend, site_with};
use crate::themes::THEME;

const MAP: &str = "/sitemap.xml";
const SEO: &str = "fixtures/seo";
const THEME_SEO: &str = "fixtures/theme-seo";
const NEEDS: &str =
    "\"log\", \"observe-requests\", \"propose-responses\", \"read-content\", \"read-settings\"";
const GUIDES: &str = "\"log\", \"guide-crawlers\"";

/// What the example site has when nobody decides about its sitemap.
const ALL: [&str; 10] = [
    "/",
    "/2026/12/01/boats/",
    "/2026/12/02/nets/",
    "/2026/12/03/secret/",
    "/2026/12/04/empty/",
    "/about/",
    "/author/ana/",
    "/tag/rare/",
    "/tag/sea/",
    "/thanks/",
];

/// The folder of the example site.
fn example() -> PathBuf {
    fixture("rust", "seo").join("../../site-seo")
}

/// The addresses that the sitemap of `server` has, below the address of the site.
fn listed(server: &Serving) -> Vec<String> {
    let mut all = addresses(&crawled(server, MAP).text());
    server.log_when(|_| writings(server) > 0);
    for address in &mut all {
        *address = address.replace("https://example.com", "");
    }
    all.sort();
    all
}

/// [`ALL`] without `less`, and with `more`.
fn expected(less: &[&str], more: &[&str]) -> Vec<String> {
    let stays = ALL.iter().filter(|one| !less.contains(one));
    let mut all: Vec<_> = stays.chain(more).map(|one| (*one).to_owned()).collect();
    all.sort();
    all
}

const UNWANTED: [&str; 4] = [
    "/2026/12/03/secret/",
    "/2026/12/04/empty/",
    "/tag/rare/",
    "/thanks/",
];

#[test]
fn a_plugin_keeps_out_what_nobody_should_find() {
    let theme = theme();
    for language in LANGUAGES {
        let plugin = built(language, "seo");
        let grants = format!("{NEEDS}, \"guide-crawlers\"");
        let extensions = [(THEME, &theme, "\"log\""), (SEO, &plugin, &*grants)];
        let site = site_with(&example(), THEME, &extensions);
        let server = start(&site);
        assert_eq!(
            listed(&server),
            expected(&UNWANTED, &[]),
            "{language} {}",
            server.log()
        );
        let log = server.log_with(&["an extension decided about the sitemap"]);
        assert!(log.contains("left_out=4"), "{log}");
        // What it says in pages goes with it.
        let page = server.get("/thanks/").text();
        let robots = "<meta name=\"robots\" content=\"noindex\">";
        assert!(page.contains(robots), "{page}");
        assert!(!server.get("/about/").text().contains(robots));
        stop(server);
    }
}

/// Stops `server` as its owner does, not as a crash.
#[cfg(unix)]
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn stop(mut server: Serving) {
    let process = server.child.id().to_string();
    let sent = std::process::Command::new("kill")
        .args(["-TERM", &process])
        .status();
    assert!(sent.unwrap().success());
    assert_eq!(server.child.wait().unwrap().code(), Some(0));
}

#[cfg(not(unix))]
fn stop(server: Serving) {
    drop(server);
}

/// A plugin that adds an address at which visitors find nothing, and its test.
#[test]
fn the_report_of_a_test_says_why_an_address_is_not_added() {
    const ANSWER: &str = r#"{"add":[{"address":"/no/"}]}"#;
    let module = format!(
        r#"(module (import "whispercms:sitemap" "answer" (func $answer (param i32 i32) (result i32)))
            (memory (export "memory") 1) (data (i32.const 0) "{}")
            (func (export "whispercms_event") (param i32 i32)
                (drop (call $answer (i32.const 0) (i32.const {})))))"#,
        ANSWER.replace('"', "\\\""),
        ANSWER.len()
    );
    let shop = Shop::new();
    let folder = shop.work().join("adds");
    let package = guiding("sitemap.additions", &module);
    package.write(&folder).unwrap();
    let text = "format = 1\nsite = \"site\"\n\n[[test]]\nname = \"adds\"\n\
                moment = 2026-12-21T09:00:00Z\n\n[[test.step]]\nsitemap = true\n\
                expect.not_added = { nothing = 1 }\n";
    let project = tests_project(&shop, "project", &[("adds.toml", text)]);
    for (path, bytes) in files_of(&example()) {
        let path = project.join("tests/site").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let args = [&*arg(&project), "--package", &arg(&folder)];
    let report = test_report(&shop, &args, 0);
    let result = &report["files"][0]["tests"][0]["steps"][0]["sitemap"];
    let expected = serde_json::json!({
        "adds": [],
        "leaves_out": [],
        "not_added": [{"address": "/no/", "reason": "nothing"}],
    });
    assert_eq!(*result, expected, "{report}");
}

#[test]
fn a_theme_adds_its_own_pages() {
    for language in LANGUAGES {
        let theme = built(language, "theme-seo");
        let of = |grants: &str| {
            let site = site_with(&example(), THEME_SEO, &[(THEME_SEO, &theme, grants)]);
            let server = start(&site);
            (listed(&server), crawled(&server, MAP).text(), server)
        };
        let (all, text, server) = of(GUIDES);
        let more = ["/shop/", "/guides/new/"];
        assert_eq!(all, expected(&["/author/ana/"], &more), "{language}");
        let changed = "<loc>https://example.com/shop/</loc><lastmod>2026-12-01T00:00:00Z</lastmod>";
        assert!(text.replace(['\n', ' '], "").contains(changed), "{text}");
        for address in more {
            assert_eq!(server.get(address).status, 200, "{address}");
        }
        // A theme that needs what the site does not grant is not shown, and decides nothing.
        let (all, _, server) = of("\"log\"");
        assert_eq!(all, expected(&[], &[]), "{language}");
        let log = server.log();
        assert!(
            log.contains("requires the capability `guide-crawlers`"),
            "{log}"
        );
        assert!(!log.contains("decided"), "{log}");
    }
}

/// A plugin that handles the questions about entries with `handler`, in the text form of WebAssembly.
fn handling(handler: &str) -> Package {
    let module = format!(
        r#"(module (memory (export "memory") 1)
            (func (export "whispercms_event") (param i32 i32) {handler}))"#
    );
    guiding("sitemap.entries", &module)
}

/// A plugin that handles `event` with `module`, in the text form of WebAssembly.
fn guiding(event: &str, module: &str) -> Package {
    Package::plugin("other/bad", "1.0.0")
        .subscribing(&[event])
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::GuideCrawlers, Need::Required)
        .with("module.wasm", &modules::text(module))
}

/// FR-027 and FR-030: the sitemap is made without it, and nobody asks it again until something changes.
#[test]
fn a_plugin_that_fails_is_told_and_not_asked_again() {
    const WITHOUT: &str = "the sitemap is made without what this extension decides";
    let theme = built("rust", "theme-seo");
    for (handler, why) in [
        ("unreachable", "unreachable"),
        (
            // Never ends either, and has used up its work long before its time, also on a slow computer.
            "(loop (memory.fill (i32.const 0) (i32.const 0) (i32.const 65536)) (br 0))",
            "it did more work than an extension may at a time",
        ),
    ] {
        let bad = handling(handler);
        let extensions = [
            (THEME_SEO, &theme, GUIDES),
            ("other/bad", &bad, "\"guide-crawlers\""),
        ];
        let site = site_with(&example(), THEME_SEO, &extensions);
        let server = start(&site);
        let right = expected(&["/author/ana/"], &["/shop/", "/guides/new/"]);
        assert_eq!(listed(&server), right);
        let log = server.log_with(&[WITHOUT]);
        assert!(log.contains("other/bad") && log.contains(why), "{log}");
        assert_eq!(server.get("/").status, 200);
        drop(server);
        // The next server says it again, and has asked nobody.
        let server = start(&site);
        assert_eq!(server.get(MAP).status, 200);
        let log = server.log_with(&[WITHOUT]);
        assert_eq!((writings(&server), log.contains(why)), (0, true), "{log}");
    }
}

#[test]
fn a_plugin_that_was_removed_decides_nothing_more() {
    let (theme, plugin) = (theme(), built("rust", "seo"));
    let grants = format!("{NEEDS}, \"guide-crawlers\"");
    let files = files_of(&example());
    let site = Site::new(ONE);
    let with = [(THEME, &theme, "\"log\""), (SEO, &plugin, &*grants)];
    extend(&site, files.clone(), THEME, &with);
    assert_eq!(listed(&start(&site)), expected(&UNWANTED, &[]));
    // A plugin that may no longer do what it needs is not there.
    extend(
        &site,
        files.clone(),
        THEME,
        &[with[0], (SEO, &plugin, NEEDS)],
    );
    assert_eq!(listed(&start(&site)), expected(&[], &[]));
    extend(&site, files, THEME, &with);
    assert_eq!(listed(&start(&site)), expected(&UNWANTED, &[]));
    // Without its package it is not there at all.
    let folder = "extensions/fixtures/seo";
    let remove = ["rm", "-r", "--quiet", folder];
    let reset = ["reset", "--hard", "--quiet"];
    site.git.run(&site.origin, &reset).unwrap();
    site.git.run(&site.origin, &remove).unwrap();
    site.commit("main", &[("index.md", b"another\n")]);
    assert_eq!(listed(&start(&site)), expected(&[], &[]));
}
