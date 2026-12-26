//! What rendering a template records: a span, a count by outcome and reason, its time, and a
//! warning with the place of a failure, and never a value of the context
//! (specs/023-template-engine FR-022). In its own test binary, as a global subscriber would
//! otherwise race with the capture (docs/contributing/observability.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::templates::{RenderSettings, TemplateEngine, TemplateSource, render};
use domain::configuration::TimeZoneName;
use domain::policy::ExtensionId;
use domain::template::{RenderReason, TemplateLanguage, TemplateName, Value};
use testkit::fakes::{FakeMetrics, FakeTemplates};
use testkit::telemetry::{Captured, capture};

/// Renders `name` of a theme whose `post` renders and whose `page` fails, and what that recorded.
fn rendering(name: &str) -> (Result<String, String>, Captured) {
    let (post, page) = (
        TemplateName::new("post").unwrap(),
        TemplateName::new("page").unwrap(),
    );
    let engine = FakeTemplates::default()
        .rendering(&post, "<p>made</p>")
        .failing(&page, RenderReason::TooMuchWork);
    let file = Path::new("templates/x.html");
    let sources = [&post, &page].map(|name| TemplateSource {
        name,
        file,
        text: b"",
        original: false,
    });
    let templates = engine
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap();
    let themes = ["acme/theme", "acme/child"].map(|id| ExtensionId::parse(id).unwrap());
    // `page` is the child's.
    let whose = |name: &TemplateName, original: bool| {
        let [parent, child] = &themes;
        if *name == page && !original {
            child
        } else {
            parent
        }
    };
    let context = Value::fields([("secret", Value::text("SECRET-VALUE"))]);
    let metrics = FakeMetrics::default();
    let name = TemplateName::new(name).unwrap();
    let (result, mut captured) = capture(|_| {
        render(
            &engine,
            &metrics,
            &whose,
            &templates,
            &name,
            &context,
            &RenderSettings::new(&TimeZoneName::utc()),
        )
    });
    captured.metrics = metrics.recorded();
    (result.map_err(|failure| failure.to_string()), captured)
}

#[test]
fn a_rendering_has_a_span_and_is_counted_and_timed() {
    let (result, captured) = rendering("post");
    assert_eq!(result, Ok("<p>made</p>".to_owned()));
    let span = &captured.spans[0];
    assert_eq!(span.name, "whisper.template.render");
    for (field, value) in [
        ("theme", "acme/theme"),
        ("template", "post"),
        ("outcome", "rendered"),
        ("reason", "none"),
    ] {
        assert_eq!(span.fields.get(field).unwrap(), value, "{field}");
    }
    assert_eq!(captured.events.len(), 0);
    let recorded: Vec<_> = captured
        .metrics
        .iter()
        .map(|metric| (metric.name, metric.labels.clone()))
        .collect();
    assert_eq!(
        recorded,
        [
            (
                "whisper.template.renderings",
                vec![("outcome", "rendered"), ("reason", "none")]
            ),
            (
                "whisper.template.render.duration",
                vec![("outcome", "rendered")]
            ),
        ]
    );
}

#[test]
fn a_failure_is_counted_by_reason_and_told_where_it_is() {
    for (name, reason, template) in [
        ("page", "too-much-work", "page"),
        ("gone", "no-template", "gone"),
    ] {
        let (result, captured) = rendering(name);
        assert!(result.unwrap_err().contains(template));
        let span = &captured.spans[0];
        assert_eq!(span.fields.get("outcome").unwrap(), "failed");
        assert_eq!(span.fields.get("reason").unwrap(), reason);
        assert_eq!(captured.events.len(), 1, "{:?}", captured.events);
        let event = &captured.events[0];
        assert_eq!(event.level.as_str(), "WARN");
        assert_eq!(event.message, "a template failed to render");
        for field in ["theme", "template", "line", "column", "reason"] {
            assert!(event.fields.contains_key(field), "{field}");
        }
        assert_eq!(event.fields.get("reason").unwrap(), reason);
        let theme = if name == "page" { "child" } else { "theme" };
        assert_eq!(event.fields.get("theme").unwrap(), &format!("acme/{theme}"));
        let counted = &captured.metrics[0];
        assert_eq!(counted.labels, [("outcome", "failed"), ("reason", reason)]);
    }
}

#[test]
fn no_value_of_the_context_is_recorded() {
    for name in ["post", "page"] {
        let (_, captured) = rendering(name);
        let recorded = format!(
            "{:?}{:?}{:?}",
            captured.spans, captured.events, captured.metrics
        );
        assert!(!recorded.contains("SECRET"), "{recorded}");
    }
}
