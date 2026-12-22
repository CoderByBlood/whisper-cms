//! The sample instrumented operation from docs/contributing/observability.md ("Instrumenting a use case"),
//! and the capture support that tests it (contracts/library-api.md; FR-007, FR-009, SC-002).

use application::telemetry::{Histogram, Label, Metrics, Unit};
use testkit::telemetry::capture;
use tracing::Level;

/// The sample's metric; a real one is declared in `application::telemetry::catalogue`.
const PUBLISH_DURATION: Histogram = Histogram::new(
    "whisper.sample.publish.duration",
    Unit::Seconds,
    "Time to publish one page.",
    &["outcome"],
);

/// The sample use case: publish a page, instrumented as the conventions describe.
fn publish(page: &str, metrics: &impl Metrics) -> usize {
    let span = tracing::info_span!(
        "whisper.sample.publish",
        page,
        words = tracing::field::Empty
    );
    let _entered = span.enter();
    let words = {
        let _render = tracing::debug_span!("whisper.sample.render").entered();
        tracing::debug!(bytes = page.len(), "rendered the page");
        page.split_whitespace().count()
    };
    span.record("words", words);
    tracing::info!(words, "published the page");
    metrics.record(&PUBLISH_DURATION, 0.25, &[Label::new("outcome", "success")]);
    words
}

#[test]
fn the_sample_operation_can_be_asserted_on() {
    let (words, captured) = capture(|metrics| publish("hello brave new world", metrics));
    assert_eq!(words, 4);

    let names: Vec<&str> = captured.spans.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["whisper.sample.publish", "whisper.sample.render"]);
    let publish = captured.spans.first();
    assert_eq!(publish.and_then(|s| s.parent.clone()), None);
    assert_eq!(
        publish
            .and_then(|s| s.fields.get("page").cloned())
            .as_deref(),
        Some("hello brave new world")
    );
    assert_eq!(
        publish
            .and_then(|s| s.fields.get("words").cloned())
            .as_deref(),
        Some("4")
    );
    assert_eq!(
        captured
            .spans
            .get(1)
            .and_then(|s| s.parent.clone())
            .as_deref(),
        Some("whisper.sample.publish")
    );

    let rendered = captured.events.first();
    assert_eq!(rendered.map(|e| e.level), Some(Level::DEBUG));
    assert_eq!(
        rendered.map(|e| e.message.as_str()),
        Some("rendered the page")
    );
    assert_eq!(
        rendered
            .and_then(|e| e.fields.get("bytes").cloned())
            .as_deref(),
        Some("21")
    );
    assert_eq!(
        rendered.map(|e| e.spans.clone()),
        Some(vec![
            "whisper.sample.publish".into(),
            "whisper.sample.render".into()
        ])
    );
    let published = captured.events.get(1);
    assert_eq!(published.map(|e| e.level), Some(Level::INFO));
    assert_eq!(published.map(|e| e.target.as_str()), Some("telemetry"));
    assert_eq!(
        published.map(|e| e.spans.clone()),
        Some(vec!["whisper.sample.publish".into()])
    );

    let metric = captured.metrics.first();
    assert_eq!(
        metric.map(|m| m.name),
        Some("whisper.sample.publish.duration")
    );
    assert_eq!(metric.map(|m| m.value), Some(0.25));
    assert_eq!(
        metric.map(|m| m.labels.clone()),
        Some(vec![("outcome", "success")])
    );
}

#[test]
fn events_outside_any_span_have_no_spans() {
    let ((), captured) = capture(|_| tracing::warn!(code = 7, "alone"));
    let event = captured.events.first();
    assert_eq!(event.map(|e| e.spans.is_empty()), Some(true));
    assert_eq!(
        event.and_then(|e| e.fields.get("code").cloned()).as_deref(),
        Some("7")
    );
    assert_eq!(captured.spans, [] as [testkit::telemetry::CapturedSpan; 0]);
    assert_eq!(captured.metrics, [] as [testkit::fakes::Recorded; 0]);
}

#[test]
fn every_field_type_is_captured_as_text() {
    let ((), captured) = capture(|_| {
        tracing::info!(
            text = "plain",
            debug = ?vec![1, 2],
            shown = %1.5,
            flag = true,
            signed = -3_i64,
            unsigned = 3_u64,
            float = 0.5_f64,
            "typed"
        );
    });
    let fields = captured.events.first().map_or_default(|e| e.fields.clone());
    for (name, value) in [
        ("text", "plain"),
        ("debug", "[1, 2]"),
        ("shown", "1.5"),
        ("flag", "true"),
        ("signed", "-3"),
        ("unsigned", "3"),
        ("float", "0.5"),
    ] {
        assert_eq!(fields.get(name).map(String::as_str), Some(value), "{name}");
    }
}

#[test]
fn spans_with_an_explicit_parent_or_none_are_linked_correctly() {
    let ((), captured) = capture(|_| {
        let outer = tracing::info_span!("outer");
        let _inside = tracing::info_span!("inside").entered();
        let _child = tracing::info_span!(parent: &outer, "child");
        let _root = tracing::info_span!(parent: None, "root");
    });
    let parent = |name: &str| {
        captured
            .spans
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.parent.clone())
    };
    assert_eq!(parent("child").as_deref(), Some("outer"));
    assert_eq!(parent("root"), None);
}

#[test]
fn concurrent_captures_see_only_their_own_telemetry() {
    let workers: Vec<_> = (0..4)
        .map(|n| {
            std::thread::spawn(move || {
                capture(|_| {
                    for _ in 0..50 {
                        tracing::info!(worker = n, "tick");
                    }
                })
                .1
            })
        })
        .collect();
    for (n, worker) in workers.into_iter().enumerate() {
        let captured = worker.join().unwrap_or_default();
        assert_eq!(captured.events.len(), 50);
        let own = n.to_string();
        assert!(
            captured
                .events
                .iter()
                .all(|e| e.fields.get("worker") == Some(&own))
        );
    }
}
