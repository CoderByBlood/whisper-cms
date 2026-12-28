//! Process tests of `whisper validate` and of a start for sites that choose a theme, rightly or not
//! (specs/025-theme-runtime US3, SC-010).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use serde_json::Value;
use testkit::packages::Package;

use crate::extension_load::told;
use crate::extensions::{acme, gallery};
use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, answering, shown};

/// What `whisper validate` reports of `site`: what it tells people, and the report for programs.
fn validated(site: &Site, status: i32) -> (String, Value) {
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, status);
    let report = site.whisper(&["validate", "--format", "json"], &[], None);
    assert_status(&report, status);
    let report = serde_json::from_slice(&report.stdout).unwrap();
    (text(&output.stderr), report)
}

/// The site that names `theme` and has `packages`, pulled.
fn pulled(theme: Option<&str>, packages: &[(&str, &Package)]) -> Site {
    let site = shown(theme, packages);
    assert_status(&site.pull(&[]), 0);
    site
}

/// US3 scenarios 1 and 3.
#[test]
fn one_of_two_themes_is_active_and_the_other_only_installed() {
    let (plain, other) = (answering(), gallery("1.2.0"));
    let packages = [(THEME, &plain), ("acme/gallery", &other)];
    let site = pulled(Some(THEME), &packages);
    let (errors, report) = validated(&site, 0);
    assert!(!errors.contains("theme-"), "{errors}");
    assert_eq!(report["extensions"], 2);
    let server = Serving::start(&site, &[]);
    let extensions = &server.report["extensions"];
    assert_eq!(extensions["loaded"][0]["id"], THEME);
    assert_eq!(extensions["loaded"].as_array().unwrap().len(), 1);
    assert_eq!(extensions["installed"][0]["id"], "acme/gallery");
    assert_eq!(server.report["theme"]["id"], THEME);
    // The other one takes its place with one setting.
    drop(server);
    let toml = crate::themes::configuration(Some("acme/gallery"));
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::pulled(&site, &[]);
    assert_eq!(server.report["theme"]["id"], "acme/gallery");
    assert_eq!(server.report["extensions"]["installed"][0]["id"], THEME);
    let page = server.get("/about/").text();
    assert!(page.starts_with("<h1>Hello</h1>"), "{page}");
}

/// US3 scenario 2.
#[test]
fn a_theme_that_cannot_show_the_site_is_a_problem_before_publishing() {
    let plugin = Package::plugin("acme/log", "1.0.0")
        .signed(&acme())
        .unwrap();
    let broken = answering().with("templates/page.html", b"{{ changed }}");
    for (named, id, package, code, why) in [
        (
            "acme/none",
            THEME,
            answering(),
            "theme-not-installed",
            "is not installed",
        ),
        (
            "acme/log",
            "acme/log",
            plugin,
            "theme-not-a-theme",
            "is a plugin",
        ),
        (THEME, THEME, broken, "theme-refused", "is not loaded"),
    ] {
        let site = pulled(Some(named), &[(id, &package)]);
        let (errors, report) = validated(&site, 78);
        let told_people = format!("error[{code}]: the theme `{named}` ");
        assert!(errors.contains(&told_people), "{errors}");
        let files = report["files"].as_array().unwrap();
        let problems = files.iter().flat_map(|file| {
            let path = file["path"].as_str().unwrap();
            let problems = file["problems"].as_array().unwrap().iter();
            problems.map(move |problem| (path, problem))
        });
        let (path, problem) = problems
            .into_iter()
            .find(|(_, problem)| problem["code"] == code)
            .unwrap();
        assert!(path.ends_with("site.toml"), "{path}");
        assert_eq!(problem["setting"], "site.theme");
        // US3 scenario 5: a server starts all the same, and says so.
        let (output, errors) = told(&site);
        let line = format!("\ntheme       {named}, not loaded; the built-in pages are shown\n");
        assert!(output.contains(&line), "{output}");
        let warning = format!("warning: the theme {named} {why}, so the site is shown on");
        assert!(errors.contains(&warning), "{errors}");
    }
}

#[test]
fn a_site_with_a_theme_that_it_does_not_name_is_told_how_to() {
    let theme = answering();
    let site = pulled(None, &[(THEME, &theme)]);
    let (errors, report) = validated(&site, 0);
    assert!(errors.contains("notice[theme-not-chosen]"), "{errors}");
    assert!(errors.contains("theme = \"acme/plain\""), "{errors}");
    let notices = report["notices"].as_array().unwrap();
    assert!(notices.iter().any(|one| one["code"] == "theme-not-chosen"));
}
