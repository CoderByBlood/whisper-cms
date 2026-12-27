//! What loading and invoking extensions writes to the log and counts
//! (specs/021-extension-sandbox-host/contracts/library-api.md *Telemetry*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use application::extensions::{
    Call, Invocation, InvokePorts, Judged, LineLevel, LoadPorts, LoadedExtension, LogLine,
    NoSurroundings, Spent, invoke, invoke_judged, load_installed,
};
use domain::extension::{Capability, Ending, InvocationLimits, Need, PluginOrder, Voice};
use testkit::fakes::{FakeExtensionStates, FakeMetrics, FakePackageFiles, FakeSandbox};
use testkit::packages::Package;
use testkit::telemetry::{Captured, CapturedEvent, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::{Shop, granting, module, signed};

/// What loading an extension that requests to write as `need` says gives, if the site grants it as
/// `granted` says, and trying it gives `trial`.
fn load(
    need: Need,
    granted: bool,
    trial: Invocation,
) -> (Option<LoadedExtension<Vec<u8>>>, Captured) {
    let package = Package::plugin("acme/a", "1.0.0")
        .with("module.wasm", &module("a"))
        .requesting(Capability::Log, need);
    let files = signed(package).add_to(FakePackageFiles::default(), Path::new("/x/acme/a"));
    let shop = Shop::new(files);
    let sandbox = FakeSandbox::default().running(&module("a"), [trial]);
    let grants: &[&str] = if granted { &["acme/a"] } else { &[] };
    let (found, mut captured) = capture(|_| {
        let ports = LoadPorts {
            check: shop.ports(),
            sandbox: &sandbox,
        };
        load_installed(
            &ports,
            Path::new("/x"),
            &granting(grants),
            (None, &PluginOrder::default()),
        )
        .without_templates()
    });
    captured.metrics = shop.metrics.recorded();
    (found.loaded.into_iter().next(), captured)
}

/// What invoking an extension gives at each of `seconds`, if every invocation gives `result`.
fn invoking(result: Invocation, seconds: &[u64]) -> Captured {
    let (extension, _) = load(Need::Optional, true, Invocation::ended(Ending::Completed));
    let extension = extension.unwrap();
    let sandbox = FakeSandbox::default().running(&module("a"), [result]);
    let states = FakeExtensionStates::default();
    let metrics = FakeMetrics::default();
    let ((), mut captured) = capture(|_| {
        let ports = InvokePorts {
            sandbox: &sandbox,
            states: &states,
            metrics: &metrics,
        };
        for second in seconds {
            let now = Duration::from_secs(*second);
            invoke(
                &ports,
                &extension,
                &Call::start(&InvocationLimits::STANDARD),
                now,
            );
        }
    });
    captured.metrics = metrics.recorded();
    captured
}

fn lines(count: usize, text: &str) -> Invocation {
    let line = LogLine {
        level: LineLevel::Info,
        text: text.to_owned(),
    };
    Invocation {
        lines: vec![line; count],
        ..Invocation::ended(Ending::Completed)
    }
}

/// The events of `captured` whose message has `text`.
fn events<'a>(captured: &'a Captured, text: &str) -> Vec<&'a CapturedEvent> {
    let events = captured.events.iter();
    events
        .filter(|event| event.message.contains(text))
        .inspect(|event| assert_eq!(event.fields.get("extension").unwrap(), "acme/a"))
        .collect()
}

/// The sum of the counter `name`, for each value of its label `label`.
fn counted(captured: &Captured, name: &str, label: &str) -> BTreeMap<&'static str, f64> {
    let mut sums = BTreeMap::new();
    for metric in captured.metrics.iter().filter(|one| one.name == name) {
        let value = metric.labels.iter().find(|(key, _)| *key == label);
        *sums.entry(value.unwrap().1).or_default() += metric.value;
    }
    sums
}

#[test]
fn a_loaded_extension_is_told_with_what_it_requested_and_got() {
    for (need, granted, requested, got) in [
        (Need::Required, true, "log", "log"),
        (Need::Optional, false, "log (optional)", ""),
    ] {
        let (_, captured) = load(need, granted, lines(1, "hello"));
        let told = events(&captured, "is loaded");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].fields.get("requested").unwrap(), requested);
        assert_eq!(told[0].fields.get("granted").unwrap(), got);
        let outcomes = counted(&captured, "whisper.extension.invocations", "outcome");
        assert_eq!(outcomes, BTreeMap::from([("completed", 1.0)]));
        assert_eq!(events(&captured, "says").len(), usize::from(granted));
        assert_eq!(events(&captured, "was denied").len(), usize::from(!granted));
    }
}

#[test]
fn a_trial_that_fails_is_counted_and_told_and_its_check_is_refused() {
    let (extension, captured) = load(Need::Optional, true, Invocation::ended(Ending::OutOfWork));
    assert_eq!(extension, None);
    assert_eq!(events(&captured, "is loaded").len(), 0);
    assert_eq!(events(&captured, "failed").len(), 1);
    let reasons = counted(&captured, "whisper.extension.checks", "reason");
    assert_eq!(reasons, BTreeMap::from([("failed-start", 1.0)]));
}

#[test]
fn an_invocation_has_a_span_and_is_counted_and_timed_without_the_name_of_the_extension() {
    let result = Invocation {
        work: 7,
        ..Invocation::ended(Ending::Completed)
    };
    let captured = invoking(result, &[1]);
    let span = &captured.spans[0];
    assert_eq!(span.name, "whisper.extension.invoke");
    for (field, value) in [
        ("extension", "acme/a"),
        ("entry", "start"),
        ("outcome", "completed"),
        ("work", "7"),
    ] {
        assert_eq!(span.fields.get(field).unwrap(), value);
    }
    assert_eq!(captured.events.len(), 0);
    let names: Vec<_> = captured.metrics.iter().map(|one| one.name).collect();
    assert_eq!(
        names,
        [
            "whisper.extension.invocations",
            "whisper.extension.invocation.duration"
        ]
    );
    for metric in &captured.metrics {
        let values = metric.labels.iter();
        assert!(values.into_iter().all(|(_, value)| !value.contains("acme")));
    }
}

#[test]
fn a_line_is_data_of_an_event_with_its_level_and_controls_nothing() {
    let levels = [
        (LineLevel::Debug, "DEBUG"),
        (LineLevel::Info, "INFO"),
        (LineLevel::Warning, "WARN"),
        (LineLevel::Error, "ERROR"),
    ];
    let result = Invocation {
        lines: levels
            .iter()
            .map(|(level, _)| LogLine {
                level: *level,
                text: "SECRET\u{1b}[2J\nINFO forged".to_owned(),
            })
            .collect(),
        ..Invocation::ended(Ending::Completed)
    };
    let captured = invoking(result, &[1]);
    let told = events(&captured, "an extension says");
    let found: Vec<_> = told.iter().map(|event| event.level.as_str()).collect();
    assert_eq!(found, levels.map(|(_, name)| name));
    for event in told {
        assert_eq!(event.message, "an extension says");
        let text = event.fields.get("text").unwrap();
        assert!(
            text.contains("SECRET") && !text.contains(['\u{1b}', '\n']),
            "{text}"
        );
    }
    let outcomes = counted(&captured, "whisper.extension.lines", "outcome");
    assert_eq!(outcomes, BTreeMap::from([("written", 4.0)]));
}

#[test]
fn a_hundred_lines_a_minute_are_written_and_what_is_left_out_is_said_once() {
    // 7 times 20 lines in one minute, and once in the next.
    let captured = invoking(lines(20, "x"), &[1, 2, 3, 4, 5, 6, 7, 70]);
    assert_eq!(events(&captured, "says").len(), Voice::LINES + 20);
    let left_out = events(&captured, "more to the log than it may");
    assert_eq!(left_out.len(), 1);
    assert_eq!(left_out[0].fields.get("left_out").unwrap(), "20");
    let outcomes = counted(&captured, "whisper.extension.lines", "outcome");
    let expected = BTreeMap::from([("written", 120.0), ("left-out", 40.0)]);
    assert_eq!(outcomes, expected);
    // Those that the sandbox left out already count too.
    let result = Invocation {
        lines_left_out: 5,
        ..lines(20, "x")
    };
    let captured = invoking(result, &[1]);
    assert_eq!(events(&captured, "more to the log than it may").len(), 1);
    let outcomes = counted(&captured, "whisper.extension.lines", "outcome");
    assert_eq!(outcomes.get("left-out"), Some(&5.0));
}

#[test]
fn a_million_denials_are_counted_and_a_few_lines_tell_of_them() {
    let result = Invocation {
        denied: BTreeMap::from([(Capability::Log, 10_000)]),
        ..Invocation::ended(Ending::Completed)
    };
    let captured = invoking(result, &[1; 100]);
    let denials = counted(&captured, "whisper.extension.denials", "capability");
    assert_eq!(denials, BTreeMap::from([("log", 1_000_000.0)]));
    let told = events(&captured, "was denied");
    assert_eq!(told.len(), Voice::LINES);
    assert_eq!(told[0].fields.get("capability").unwrap(), "log");
    assert_eq!(told[0].fields.get("times").unwrap(), "10000");
    let mut both = lines(1, "x");
    both.denied = BTreeMap::from([(Capability::Log, 1)]);
    let captured = invoking(both, &[1; 60]);
    assert_eq!(events(&captured, "was denied").len(), 50);
    assert_eq!(events(&captured, "says").len(), 50);
}

#[test]
fn a_slow_extension_is_told_of_once_a_minute() {
    let with = |work, ending| Invocation {
        work,
        ..Invocation::ended(ending)
    };
    let captured = invoking(with(10_000_001, Ending::Completed), &[1, 2, 30, 62]);
    assert_eq!(events(&captured, "is slow").len(), 2);
    for quick in [
        with(10_000_000, Ending::Completed),
        with(20_000_000, Ending::Busy),
    ] {
        assert_eq!(events(&invoking(quick, &[1]), "is slow").len(), 0);
    }
}

/// specs/021-extension-sandbox-host FR-007a, FR-023, FR-026: what took long because the computer was busy is told of, but
/// nobody is held responsible.
#[test]
fn a_delay_is_told_of_once_a_minute_and_is_no_failure() {
    let took = |clock, processor, ending| Invocation {
        spent: Spent {
            processor: Duration::from_millis(processor),
            clock: Duration::from_millis(clock),
        },
        ..Invocation::ended(ending)
    };
    for (ending, clock) in [(Ending::Completed, 101), (Ending::Overdue, 1_000)] {
        let gave = took(clock, 2, ending.clone());
        let captured = invoking(gave, &[1, 1, 1, 1, 1, 1, 2, 62]);
        let told = events(&captured, "took long by the clock");
        assert_eq!(told.len(), 2, "{ending}");
        assert_eq!(told[0].level.as_str(), "WARN");
        assert_eq!(told[0].fields.get("outcome").unwrap(), ending.as_str());
        assert!(
            told[0]
                .fields
                .get("milliseconds")
                .unwrap()
                .starts_with(&clock.to_string())
        );
        for other in ["is slow", "failed", "quarantine"] {
            assert_eq!(events(&captured, other).len(), 0, "{ending}: {other}");
        }
        let outcomes = counted(&captured, "whisper.extension.invocations", "outcome");
        assert_eq!(outcomes, BTreeMap::from([(ending.as_str(), 8.0)]));
    }
    // What it used itself makes it slow, and what it failed by is told as that.
    for (gave, slow, delayed) in [
        (took(100, 51, Ending::Completed), 1, 0),
        (took(100, 50, Ending::Completed), 0, 0),
        (took(300, 100, Ending::OutOfTime), 0, 0),
    ] {
        let captured = invoking(gave, &[1]);
        assert_eq!(events(&captured, "is slow").len(), slow);
        assert_eq!(events(&captured, "took long by the clock").len(), delayed);
    }
}

#[test]
fn failures_and_every_change_of_quarantine_are_told_and_counted() {
    let fault = Ending::Fault {
        reason: "it \u{1b}broke".to_owned(),
    };
    let captured = invoking(Invocation::ended(fault), &[1, 1, 1, 1, 1, 2, 62, 63]);
    let failed = events(&captured, "an invocation of an extension failed");
    assert_eq!(failed.len(), 6);
    let reason = failed[0].fields.get("reason").unwrap();
    assert!(reason.contains("broke") && !reason.contains('\u{1b}'));
    let quarantine = events(&captured, "is in quarantine");
    let seconds: Vec<_> = quarantine
        .iter()
        .map(|event| {
            assert_eq!(event.level.as_str(), "ERROR");
            assert!(event.fields.contains_key("reason") && event.fields.contains_key("help"));
            assert_eq!(event.fields.get("version").unwrap(), "1.0.0");
            event.fields.get("seconds").unwrap().as_str()
        })
        .collect();
    assert_eq!(seconds, ["60", "120"]);
    let changes = counted(&captured, "whisper.extension.quarantines", "change");
    assert_eq!(changes, BTreeMap::from([("began", 1.0), ("extended", 1.0)]));
    let outcomes = counted(&captured, "whisper.extension.invocations", "outcome");
    assert_eq!(
        outcomes,
        BTreeMap::from([("fault", 6.0), ("quarantined", 2.0)])
    );
    let timed = captured.metrics.iter();
    let timed = timed.filter(|one| one.name == "whisper.extension.invocation.duration");
    assert_eq!(timed.count(), 6);
}

#[test]
fn the_end_of_a_quarantine_is_told() {
    let (extension, _) = load(Need::Optional, true, Invocation::ended(Ending::Completed));
    let extension = extension.unwrap();
    let results = [const { Ending::OutOfTime }; 5]
        .into_iter()
        .chain([Ending::Completed]);
    let sandbox = FakeSandbox::default().running(&module("a"), results.map(Invocation::ended));
    let states = FakeExtensionStates::default();
    let ((), captured) = capture(|metrics| {
        let ports = InvokePorts {
            sandbox: &sandbox,
            states: &states,
            metrics,
        };
        for second in [1, 1, 1, 1, 1, 62] {
            let now = Duration::from_secs(second);
            invoke(
                &ports,
                &extension,
                &Call::start(&InvocationLimits::STANDARD),
                now,
            );
        }
    });
    let ended = events(&captured, "is out of quarantine");
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].level.as_str(), "INFO");
    let changes = counted(&captured, "whisper.extension.quarantines", "change");
    assert_eq!(changes, BTreeMap::from([("began", 1.0), ("ended", 1.0)]));
}

/// specs/025-theme-runtime research R9.
#[test]
fn an_answer_that_is_refused_is_told_and_counted_once_as_the_failure_it_is() {
    let (extension, _) = load(Need::Optional, true, Invocation::ended(Ending::Completed));
    let extension = extension.unwrap();
    let metrics = FakeMetrics::default();
    let (judged, mut captured) = capture(|_| {
        let ports = InvokePorts {
            sandbox: &FakeSandbox::default(),
            states: &FakeExtensionStates::default(),
            metrics: &metrics,
        };
        let call = Call::start(&InvocationLimits::STANDARD);
        let around = &mut NoSurroundings;
        invoke_judged(
            &ports,
            &extension.as_invocable(),
            &call,
            around,
            Duration::ZERO,
            |_, _| Err::<(), _>("it is none".to_owned()),
        )
        .0
    });
    captured.metrics = metrics.recorded();
    assert!(matches!(judged, Judged::Failed(Ending::BadAnswer { .. })));
    let told = events(&captured, "failed");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].fields.get("outcome").unwrap(), "bad-answer");
    let outcomes = counted(&captured, "whisper.extension.invocations", "outcome");
    assert_eq!(outcomes, BTreeMap::from([("bad-answer", 1.0)]));
    let fields = &captured.spans[0].fields;
    assert_eq!(fields.get("outcome").unwrap(), "bad-answer");
}
