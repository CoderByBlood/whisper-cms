//! What showing a site through its theme writes to the log, traces, and counts, without anything of
//! the request or the page (specs/025-theme-runtime FR-029). In a binary of its own, as it captures the
//! telemetry of its thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use application::extensions::Invocation;
use domain::extension::Ending;
use testkit::fakes::FakeSandbox;
use testkit::telemetry::{Captured, capture};

#[expect(dead_code, reason = "this test uses only part of the sites")]
#[path = "it/support/history.rs"]
mod history;
#[path = "it/support/nth.rs"]
mod nth;
#[expect(dead_code, reason = "this test uses only part of the served site")]
#[path = "it/support/served.rs"]
mod served;
#[path = "it/support/mod.rs"]
mod support;
#[expect(dead_code, reason = "this test uses only part of the themes")]
#[path = "it/support/themed.rs"]
mod themed;

use served::{Served, ask};
use themed::{now, post, says, site, theme_module, themed as with_theme};

const ROUTES: [&str; 2] = ["GET fallback", "GET /own/{name}/"];

/// What the site records of asking for `requests`.
fn recorded(served: &Served, requests: &[&str]) -> Captured {
    let ((), mut captured) = capture(|_| {
        for request in requests {
            let _answer = ask(served, request, now());
        }
    });
    captured.metrics = served.metrics.recorded();
    captured
}

/// The site, whose theme asks for `lookups` and gives `results`.
fn shown(lookups: &[&str], results: Vec<Invocation>) -> Served {
    let sandbox = FakeSandbox::default()
        .asking(&theme_module(), lookups)
        .running(&theme_module(), results);
    let files = [(
        "content/posts/a.md",
        post("Hidden-title", 2, "", "Hidden-body\n"),
    )];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    with_theme(site(&files), &ROUTES, sandbox)
}

/// The sum of the counter `name` for each outcome.
fn counted(captured: &Captured, name: &str) -> BTreeMap<String, f64> {
    let mut sums = BTreeMap::new();
    for metric in captured.metrics.iter().filter(|one| one.name == name) {
        let outcome = metric.labels.iter().find(|(key, _)| *key == "outcome");
        *sums.entry(outcome.unwrap().1.to_owned()).or_default() += metric.value;
    }
    sums
}

fn sums<const N: usize>(all: [(&str, f64); N]) -> BTreeMap<String, f64> {
    all.map(|(name, sum)| (name.to_owned(), sum)).into()
}

/// The route, the outcome, and the lookups of each answer.
fn spans(captured: &Captured) -> Vec<[String; 3]> {
    let spans = captured.spans.iter();
    spans
        .filter(|span| span.name == "whisper.theme.answer")
        .map(|span| {
            ["route", "outcome", "lookups"]
                .map(|name| span.fields.get(name).cloned().unwrap_or_default())
        })
        .collect()
}

#[test]
fn each_answer_is_traced_counted_and_timed() {
    let lookups = [r#"{"items":"post"}"#, r#"{"item":"/secret-lookup/"}"#];
    let served = shown(
        &lookups,
        vec![
            says(r#"{"template":"post","context":{"a":"secret-value"}}"#),
            says(r#"{"redirect":"/secret-place/"}"#),
            says(r#"{"template":"post","headers":[["Link","secret-header"]]}"#),
        ],
    );
    let requests = ["/?q=secret-query", "/2026/01/02/a/", "/own/secret-name/"];
    let captured = recorded(&served, &requests);
    let span = |route: &str, outcome: &str| [route.to_owned(), outcome.to_owned(), "2".to_owned()];
    assert_eq!(
        spans(&captured),
        [
            span("fallback", "page"),
            span("fallback", "redirect"),
            span("/own/{name}/", "page"),
        ]
    );
    let answers = counted(&captured, "whisper.theme.answers");
    assert_eq!(answers, sums([("page", 2.0), ("redirect", 1.0)]));
    let timed = counted(&captured, "whisper.theme.answer.duration");
    assert_eq!(timed.len(), 2);
    let found = counted(&captured, "whisper.theme.lookups");
    assert_eq!(found, sums([("found", 3.0), ("nothing", 3.0)]));
    let parents: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.invoke")
        .map(|span| span.parent.as_deref())
        .collect();
    assert_eq!(parents, [Some("whisper.theme.answer"); 3]);
    let text = format!("{captured:?}");
    assert!(
        !text.contains("secret") && !text.contains("Hidden"),
        "{text}"
    );
}

#[test]
fn a_failure_is_in_the_log_with_the_theme_the_route_and_the_reason() {
    let served = shown(&[], vec![Invocation::ended(Ending::OutOfWork)]);
    let captured = recorded(&served, &["/own/a/", "/", "/", "/", "/", "/"]);
    let warnings: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.message == "a theme failed to answer")
        .collect();
    assert_eq!(warnings.len(), 5);
    let field = |name: &str| warnings[0].fields.get(name).unwrap().as_str();
    assert_eq!(
        (field("theme"), field("route")),
        ("acme/plain", "/own/{name}/")
    );
    assert!(field("reason").contains("more work"));
    assert_eq!(
        counted(&captured, "whisper.theme.answers"),
        sums([("failed", 5.0), ("quarantined", 1.0)])
    );
}

#[test]
fn every_other_outcome_has_a_name() {
    let captured = recorded(&site(&[]), &["/"]);
    let answers = counted(&captured, "whisper.theme.answers");
    assert_eq!(answers, sums([("no-theme", 1.0)]));
    assert_eq!(spans(&captured)[0][0], "");
    let served = shown(&["nonsense"], vec![Invocation::ended(Ending::Completed)]);
    let refused = counted(&recorded(&served, &["/"]), "whisper.theme.lookups");
    assert_eq!(refused, sums([("refused", 1.0)]));
    let served = shown(&[], vec![Invocation::ended(Ending::Busy)]);
    let busy = counted(&recorded(&served, &["/"]), "whisper.theme.answers");
    assert_eq!(busy, sums([("busy", 1.0)]));
}
