//! Building, testing, and installing a theme with the SDK of each language (specs/025-theme-runtime
//! US5, FR-024 to FR-026, FR-028).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;

use serde_json::{Value, json};

use crate::extensions::{Shop, acme, publishers};
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::sdk_serve::{files_of, signed};
use crate::serving::Serving;
use crate::site::arg;
use crate::theme_parity::{example, site_of};

const SMALL: &str = "fixtures/theme-small";

/// A test file for the fixture site, with `steps`.
fn on_the_example(steps: &str) -> String {
    let site = serde_json::to_string(&example().display().to_string()).unwrap();
    format!(
        "format = 1\nsite = {site}\n\n[[test]]\nname = \"small\"\n\
         moment = 2026-12-21T09:00:00Z\n{steps}"
    )
}

#[test]
fn a_theme_is_built_with_its_routes_templates_and_assets() {
    let shop = Shop::new();
    for language in LANGUAGES {
        let project = fixture(language, "theme-small");
        let report = build(&shop, &project, "first", 0);
        build(&shop, &project, "second", 0);
        let manifest = &report["manifest"];
        assert_eq!(manifest["kind"], "theme", "{language}");
        assert_eq!(manifest["id"], SMALL);
        let mut routes: Vec<&str> = manifest["routes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|route| route.as_str().unwrap())
            .collect();
        routes.sort_unstable();
        let expected = [
            "GET /hello/{name}/",
            "GET archive:categories",
            "GET fallback",
            "GET home",
            "GET post",
        ];
        assert_eq!(routes, expected, "{language}");
        assert_eq!(report["presentation_files"], 2, "{language}");
        let first = files_of(&shop.work().join("first"));
        let names: Vec<&str> = first.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "assets/img/dot.svg",
                "extension.toml",
                "module.wasm",
                "templates/page.html"
            ]
        );
        assert_eq!(first, files_of(&shop.work().join("second")), "{language}");
        for out in ["first", "second"] {
            fs::remove_dir_all(shop.work().join(out)).unwrap();
        }
    }
}

#[test]
fn a_theme_in_rust_is_tested_sealed_installed_and_serves() {
    is_tested_sealed_installed_and_serves("rust");
}

#[test]
fn a_theme_in_assemblyscript_is_tested_sealed_installed_and_serves() {
    is_tested_sealed_installed_and_serves("assemblyscript");
}

/// The fixture `theme-small` of `language`, from its project to a page in a server.
fn is_tested_sealed_installed_and_serves(language: &str) {
    let shop = Shop::new();
    shop.trust(&publishers(&[("fixtures", &acme())]));
    let steps = "
[[test.step]]
get = \"/\"
expect = { outcome = \"completed\", route = \"home\", status = 200, template = \"page\", context = { title = \"Sea & Salt\" } }

[[test.step]]
get = \"/2026/12/first/\"
expect = { route = \"post\", context = { title = \"First & <best>\" }, page = [\"<em>first</em>\"] }

[[test.step]]
get = \"/category/guides/\"
expect = { route = \"archive:categories\", page = [\"<title>Guides</title>\"] }

[[test.step]]
get = \"/hello/ana/\"
expect = { route = \"/hello/{name}/\", page = [\"<title>ana</title>\"], page-without = [\"Guides\"] }

[[test.step]]
get = \"/nothing/\"
expect = { route = \"fallback\", status = 404 }

[[test.step]]
get = \"/hello/ana\"
expect.outcome = \"not-called\"
";
    let project = tests_project(&shop, "tests", &[("small.toml", &on_the_example(steps))]);
    let out = format!("small-{language}");
    build(&shop, &fixture(language, "theme-small"), &out, 0);
    let folder = shop.work().join(&out);
    let report = test_report(&shop, &[&arg(&project), "--package", &arg(&folder)], 0);
    let step = &report["files"][0]["tests"][0]["steps"][1];
    assert_eq!(
        (&step["send"], &step["get"]),
        (&json!("get"), &json!("/2026/12/first/"))
    );
    let answer = &step["answer"];
    assert_eq!(
        [&answer["route"], &answer["status"], &answer["template"]],
        [&json!("post"), &json!(200), &json!("page")]
    );
    assert_eq!(answer["headers"]["cache-control"], "no-cache");
    assert_eq!(answer["redirect"], Value::Null);
    shop.run(&["seal", &arg(&folder)], 0);
    let list = fs::read(folder.join("files.sha256")).unwrap();
    let signature = acme().sign("whispercms-extension", &list).unwrap();
    fs::write(folder.join("files.sha256.sig"), signature).unwrap();
    let args = ["install", &arg(&folder), "--site", "site/repository"];
    let installed = shop.report(&args, 0);
    assert_eq!(installed["extension"]["kind"], "theme", "{language}");
    let site = site_of(&example(), SMALL, &signed(&folder), "\"log\"");
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["theme"]["state"], "active");
    let post = server.get("/2026/12/first/").text();
    assert!(post.contains("<em>first</em>"), "{language}: {post}");
    let hello = server.get("/hello/ana/").text();
    assert!(hello.contains("<title>ana</title>"), "{language}: {hello}");
}

#[test]
fn a_failed_expectation_shows_what_the_theme_gave() {
    let shop = Shop::new();
    build(&shop, &fixture("rust", "theme-small"), "small", 0);
    let steps = "\n[[test.step]]\nget = \"/hello/ana/\"\n\
                 expect = { status = 404, page = [\"<title>bo\"] }\n";
    let project = tests_project(&shop, "tests", &[("small.toml", &on_the_example(steps))]);
    let folder = shop.work().join("small");
    let (shown, _) = shop.run(&["test", &arg(&project), "--package", &arg(&folder)], 1);
    assert!(
        shown.contains("step 1 (GET /hello/ana/) status: expected 404, found 200\n"),
        "{shown}"
    );
    assert!(shown.contains("a page with \"<title>bo\""), "{shown}");
}

#[test]
fn a_site_with_problems_runs_no_test() {
    let shop = Shop::new();
    build(&shop, &fixture("rust", "theme-small"), "small", 0);
    let folder = shop.work().join("small");
    let steps = "\n[[test.step]]\nget = \"/\"\n";
    let text = on_the_example(steps).replace(
        &serde_json::to_string(&example().display().to_string()).unwrap(),
        "\"site\"",
    );
    let project = tests_project(&shop, "tests", &[("small.toml", &text)]);
    let site = project.join("tests/site");
    let refusal = || test_report(&shop, &[&arg(&project), "--package", &arg(&folder)], 65);
    let missing = refusal();
    assert_eq!(missing["reason"], "invalid-site");
    assert_eq!(missing["files"][0]["problems"][0]["code"], "not-found");
    let settings = fs::read_to_string(example().join("site.toml")).unwrap();
    fs::create_dir_all(site.join("content/pages")).unwrap();
    fs::write(site.join("site.toml"), settings).unwrap();
    fs::write(site.join("content/pages/about.md"), "no front matter\n").unwrap();
    let refused = refusal();
    let file = refused["files"][0]["path"].as_str().unwrap();
    assert!(file.ends_with("about.md"), "{refused}");
}

#[test]
fn a_site_that_cannot_be_indexed_runs_no_test() {
    let shop = Shop::new();
    build(&shop, &fixture("rust", "theme-small"), "small", 0);
    let folder = arg(&shop.work().join("small"));
    let text = on_the_example("\n[[test.step]]\nget = \"/\"\n");
    let project = arg(&tests_project(&shop, "tests", &[("small.toml", &text)]));
    // The index has no place.
    let missing = arg(&shop.work().join("no/such/folder"));
    let env = ["TMPDIR", "TMP", "TEMP"].map(|name| (name, missing.as_str()));
    let output = shop.whisper(&["extension", "test", &project, "--package", &folder], &env);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(65), "{errors}");
    assert!(
        errors.contains(": the site cannot be indexed: the content index at "),
        "{errors}"
    );
}

#[test]
fn a_mistake_in_a_theme_is_explained_and_fails_the_build() {
    let shop = Shop::new();
    let refused = "the route `GET /a/{two}/` is refused: some addresses would also be those of the \
                   route `GET /a/{one}/`";
    for (language, project, words) in [
        ("rust", "broken-theme-name", "front_page"),
        ("rust", "broken-theme-fallback", "fallback"),
        ("rust", "broken-theme-route", refused),
        (
            "assemblyscript",
            "broken-theme-name",
            "exports `frontPage`, which answers nothing",
        ),
        (
            "assemblyscript",
            "broken-theme-fallback",
            "a theme must have the route `GET fallback`",
        ),
        ("assemblyscript", "broken-theme-route", refused),
    ] {
        let folder = arg(&fixture(language, project));
        let out = arg(&shop.work().join("package"));
        let (output, errors) = shop.run(&["build", &folder, "--out", &out], 65);
        assert_eq!(output, "");
        assert!(errors.contains(words), "{language} {project}: {errors}");
        assert!(!shop.work().join("package").exists());
    }
}
