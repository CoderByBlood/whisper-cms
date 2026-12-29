//! Each way that a theme can fail, at each kind of address (specs/025-theme-runtime FR-018, FR-020,
//! FR-021, SC-003, research R9).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use application::extensions::Invocation;
use application::serving::Answer;
use domain::extension::Ending;
use testkit::fakes::{FakeSandbox, FakeTemplates};
use testkit::packages::Package;

use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{PLAIN, activated, now, post, says, site, theme_module, themed};

const ROUTES: [&str; 2] = ["GET fallback", "GET /own/"];

/// Every way to fail, with a part of the reason that the log gets.
fn failures() -> Vec<(Invocation, &'static str)> {
    let fault = Ending::Fault {
        reason: "out of memory".to_owned(),
    };
    let large = format!(
        r#"{{"template":"post","context":{{"a":"{}"}}}}"#,
        "x".repeat(1 << 20)
    );
    vec![
        (Invocation::ended(fault), "out of memory"),
        (Invocation::ended(Ending::OutOfWork), "more work"),
        (Invocation::ended(Ending::OutOfTime), "longer"),
        (Invocation::ended(Ending::Completed), "gave no answer"),
        (says("no JSON"), "not an object of JSON"),
        (says(&large), "larger than 1 MiB"),
        (says(r#"{"template":"none"}"#), "none"),
        (says(r#"{"template":"broken"}"#), "broken"),
        (says(r#"{"template":"post","status":301}"#), "`status`"),
        (
            says(r#"{"template":"post","headers":[["Set-Cookie","a=b"]]}"#),
            "header 1",
        ),
        (
            says(r#"{"template":"post","context":{"a":{"$value":"lookup.1"}}}"#),
            "a lookup that was not made",
        ),
        (says(r#"{"redirect":"/a//b"}"#), "away from the site"),
    ]
}

/// The site, whose theme's runs give `results`.
fn failing(results: &[Invocation]) -> Served {
    let mut served = site(&[("content/posts/a.md", &post("A", 2, "", "Hi\n"))]);
    let broken = domain::template::TemplateName::new("broken").unwrap();
    let reason = domain::template::RenderReason::TooLarge;
    themes(&mut served).engine = FakeTemplates::default().failing(&broken, reason);
    let results = results.iter().cloned();
    let sandbox = FakeSandbox::default().running(&theme_module(), results);
    themed(served, &ROUTES, sandbox)
}

#[test]
fn a_failure_ends_only_its_call_and_never_shows_part_of_a_page() {
    for (result, reason) in failures() {
        let served = failing(&[result]);
        for (request, status) in [
            ("/2026/01/02/a/", 200),
            ("/search/?q=hi", 200),
            ("/nothing/", 404),
        ] {
            let answer = ask(&served, request, now()).unwrap();
            let good = matches!(&answer, Answer::BuiltIn(page) if page.status == status);
            assert!(good, "{reason}: {answer:?}");
        }
        let own = ask(&served, "/own/", now()).unwrap();
        let good = matches!(&own, Answer::ThemeFailed { reason: said } if said.contains(reason));
        assert!(good, "{reason}: {own:?}");
        // Whose template it was goes without saying for a theme without a parent.
        let whose =
            matches!(&own, Answer::ThemeFailed { reason } if reason.contains("in a template of"));
        assert!(!whose, "{own:?}");
    }
}

#[test]
fn a_theme_without_templates_can_only_redirect() {
    let mut served = failing(&[
        says(r#"{"template":"post"}"#),
        says(r#"{"redirect":"/2026/01/02/a/"}"#),
    ]);
    let package = Package::theme(PLAIN, "1.0.0")
        .routing(&ROUTES, &theme_module())
        .without("templates/post.html");
    let theme = activated(package, &served.themes.engine, served.site.base_address());
    themes(&mut served).active = Some(theme);
    let page = ask(&served, "/own/", now()).unwrap();
    let good = matches!(&page, Answer::ThemeFailed { reason } if reason.ends_with(": the theme has no templates"));
    assert!(good, "{page:?}");
    let redirect = ask(&served, "/own/", now()).unwrap();
    assert!(matches!(redirect, Answer::Detour { .. }), "{redirect:?}");
}

#[test]
fn five_failures_of_any_kind_are_a_quarantine() {
    for (result, reason) in failures() {
        let served = failing(&[result]);
        for _ in 0..5 {
            let own = ask(&served, "/own/", now()).unwrap();
            assert!(matches!(own, Answer::ThemeFailed { .. }), "{reason}");
        }
        let own = ask(&served, "/own/", now()).unwrap();
        let Answer::ThemeUnavailable { retry } = own else {
            panic!("{reason}: {own:?}");
        };
        let minute = Duration::from_secs(60);
        assert!(retry <= minute && retry > minute / 2, "{retry:?}");
        assert_eq!(served.themes.sandbox.calls().len(), 5);
    }
}

#[test]
fn no_free_place_is_no_failure_of_the_theme() {
    let served = failing(&[Invocation::ended(Ending::Busy)]);
    for _ in 0..20 {
        let retry = Duration::from_secs(1);
        let own = ask(&served, "/own/", now()).unwrap();
        assert_eq!(own, Answer::ThemeUnavailable { retry });
    }
    assert_eq!(served.themes.sandbox.calls().len(), 20);
}

#[test]
fn a_refused_lookup_that_is_none_ends_the_call() {
    let sandbox = FakeSandbox::default()
        .asking(&theme_module(), &["nonsense"])
        .running(&theme_module(), [says(r#"{"template":"post"}"#)]);
    let served = themed(site(&[]), &ROUTES, sandbox);
    let own = ask(&served, "/own/", now()).unwrap();
    assert!(matches!(own, Answer::ThemeFailed { .. }), "{own:?}");
}
