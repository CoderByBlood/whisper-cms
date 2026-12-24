//! What events of plugins write to the log, traces, and counts, without any of their values
//! (specs/081-plugin-events FR-022, contracts/configuration.md *Telemetry*). In a binary of its own, as
//! it captures the telemetry of its thread.

use application::extensions::Invocation;
use domain::extension::{Ending, InvocationLimits, RequestBudget};
use testkit::fakes::FakeSandbox;
use testkit::telemetry::{Captured, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::module;
use support::telling::{Plugin, bus, counter, emitting, request, shop, viewed};

const RESOLVED: &[&str] = &["content.resolved"];

/// What `requests` requests write on a site with `plugins` that run in `sandbox`.
fn captured(plugins: &[Plugin<'_>], sandbox: FakeSandbox, requests: usize) -> Captured {
    let bus = bus(plugins, sandbox);
    let ((), mut captured) = capture(|_| (0..requests).for_each(|_| request(&bus)));
    captured.metrics = bus.metrics().recorded();
    let text = format!("{captured:?}");
    assert!(!text.contains("secret"), "a value is in the telemetry");
    captured
}

/// The labels and the sum of every series of the counter `name`.
fn counts(captured: &Captured, name: &str) -> Vec<(String, f64)> {
    let mut sums = std::collections::BTreeMap::<String, f64>::new();
    for one in captured.metrics.iter().filter(|one| one.name == name) {
        let labels: Vec<_> = one.labels.iter().map(|(_, value)| *value).collect();
        *sums.entry(labels.join(" ")).or_default() += one.value;
    }
    sums.into_iter().collect()
}

fn series(expected: &[(&str, f64)]) -> Vec<(String, f64)> {
    let owned = expected
        .iter()
        .map(|(name, sum)| ((*name).to_owned(), *sum));
    owned.collect()
}

/// The fields `names` of the warnings with `message`.
fn warnings(captured: &Captured, message: &str, names: &[&str]) -> Vec<Vec<String>> {
    let events = captured.events.iter();
    events
        .filter(|event| event.message.contains(message))
        .map(|event| {
            let field = |name: &&str| event.fields.get(*name).cloned().unwrap_or_default();
            names.iter().map(field).collect()
        })
        .collect()
}

#[test]
fn what_is_sent_is_counted_timed_and_traced_with_its_full_name() {
    let plugins = [
        counter("acme/a"),
        counter("acme/b"),
        shop("acme/shop", RESOLVED),
    ];
    let captured = captured(&plugins, emitting(&[("acme/shop", &[&viewed(1)])]), 1);
    assert_eq!(
        counts(&captured, "whisper.events.emitted"),
        series(&[("sent", 1.0)])
    );
    assert_eq!(
        counts(&captured, "whisper.extension.handled"),
        series(&[
            ("content.resolved completed", 1.0),
            ("plugin completed", 2.0)
        ])
    );
    let durations = captured.metrics.iter();
    let durations: Vec<_> = durations
        .filter(|one| one.name == "whisper.extension.dispatch.duration")
        .map(|one| one.labels[0].1)
        .collect();
    assert_eq!(durations, ["content.resolved", "plugin"]);
    let spans = captured.spans.iter();
    let spans: Vec<_> = spans
        .filter(|span| span.name == "whisper.extension.dispatch")
        .map(|span| {
            (
                &*span.fields["event"],
                &*span.fields["handlers"],
                &span.parent,
            )
        })
        .collect();
    assert_eq!(
        spans,
        [
            ("content.resolved", "1", &None),
            ("acme/shop:viewed", "2", &None)
        ]
    );
}

#[test]
fn a_refused_event_is_counted_each_time_and_said_once_a_minute() {
    let events = [
        r#"{"event":"viewed","data":{"product":"secret"}}"#,
        "secret",
    ];
    let plugins = [shop("acme/shop", RESOLVED)];
    let captured = captured(&plugins, emitting(&[("acme/shop", &events)]), 2);
    assert_eq!(
        counts(&captured, "whisper.events.refused"),
        series(&[("malformed", 2.0), ("values", 2.0)])
    );
    let said = warnings(
        &captured,
        "an event of a plugin was refused",
        &["extension", "reason"],
    );
    assert_eq!(said, [["acme/shop", "malformed"], ["acme/shop", "values"]]);
}

#[test]
fn events_of_a_failed_handler_and_those_that_nobody_hears_are_counted() {
    let failing = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let results = [failing, Ending::Completed].map(Invocation::ended);
    let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
    let sandbox = sandbox.running(&module("acme/shop"), results);
    let captured = captured(&[shop("acme/shop", RESOLVED)], sandbox, 2);
    assert_eq!(
        counts(&captured, "whisper.events.emitted"),
        series(&[("discarded", 1.0), ("unheard", 1.0)])
    );
}

#[test]
fn an_emitter_that_leaves_too_little_is_named_once_a_minute() {
    let share = RequestBudget::STANDARD.share(1, &InvocationLimits::STANDARD);
    let much = Invocation {
        work: share.0,
        ..Invocation::ended(Ending::Completed)
    };
    let sandbox = emitting(&[("acme/shop", &[&viewed(1), &viewed(2)])]);
    let sandbox = sandbox.running(&module("acme/shop"), [much]);
    let plugins = [counter("acme/a"), shop("acme/shop", RESOLVED)];
    let captured = captured(&plugins, sandbox, 2);
    assert_eq!(
        counts(&captured, "whisper.extension.handled"),
        series(&[
            ("content.resolved completed", 2.0),
            ("plugin too-little", 4.0)
        ])
    );
    assert_eq!(
        counts(&captured, "whisper.events.emitted"),
        series(&[("discarded", 4.0)])
    );
    let said = warnings(&captured, "left too little", &["extension", "calls"]);
    assert_eq!(said, [["acme/shop", "2"]]);
}

#[test]
fn a_subscriber_that_used_up_its_part_is_named_once_a_minute() {
    let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
    let ended = [Invocation::ended(Ending::OutOfWork)];
    let sandbox = sandbox.running(&module("acme/a"), ended);
    let plugins = [counter("acme/a"), shop("acme/shop", RESOLVED)];
    let captured = captured(&plugins, sandbox, 2);
    let handled = counts(&captured, "whisper.extension.handled");
    assert!(
        handled.contains(&("plugin used-up".to_owned(), 2.0)),
        "{handled:?}"
    );
    let said = warnings(&captured, "used up its part", &["extension"]);
    assert_eq!(said, [["acme/a"]]);
    let failed = warnings(&captured, "an invocation of an extension failed", &[]);
    assert_eq!(failed, Vec::<Vec<String>>::new());
}
