//! What dispatching events writes to the log, traces, and counts, without any of their data
//! (specs/022-event-bus-phases FR-011, FR-017, FR-020, research R11). In a binary of its own, as it
//! captures the telemetry of its thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use application::extensions::{
    AnswerFacts, Call, EventBus, Invocation, InvokePorts, LoadPorts, LoadedExtensions, NoReading,
    RequestFacts, RequestPhases, SentFacts, Spent, invoke, load_installed,
};
use application::proposals::Made;
use application::serving::FoundItem;
use domain::extension::{Capability, Ending, HostCall, InvocationLimits, Need, PluginOrder};
use domain::policy::Grants;
use domain::repository::CommitId;
use testkit::fakes::{FakeExtensionStates, FakeMetrics, FakePackageFiles, FakeSandbox, proposing};
use testkit::packages::{Package, modules};
use testkit::telemetry::{Captured, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::{Shop, extension, module, policy, signed};

/// What a visitor's request shows, which must be in no telemetry.
const SECRET: &str = "/private-path/";

/// The plugins `ids`, each subscribing to the events of a request and writing to the log, with all
/// they ask granted.
fn loaded(ids: &[&str]) -> LoadedExtensions<Vec<u8>> {
    let events = ["request.received", "response.answering", "response.sent"];
    let files = ids.iter().fold(FakePackageFiles::default(), |files, id| {
        let package = Package::plugin(id, "1.0.0")
            .subscribing(&events)
            .requesting(Capability::Log, Need::Required)
            .requesting(Capability::ObserveRequests, Need::Required)
            .with("module.wasm", &module(id));
        signed(package).add_to(files, &Path::new("/x").join(id))
    });
    let mut shop = Shop::new(files);
    for id in ids {
        shop.modules = shop.modules.shaping(&module(id), modules::echoing_shape());
    }
    let grants = ids.iter().map(|id| {
        Grants::new(
            extension(id),
            vec![Capability::Log, Capability::ObserveRequests],
        )
        .unwrap()
    });
    let policy = policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap();
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    load_installed(
        &ports,
        Path::new("/x"),
        &policy,
        (None, &PluginOrder::default()),
    )
    .without_templates()
}

fn facts() -> (RequestFacts, Option<FoundItem>) {
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: SECRET.to_owned(),
        query: Some("q=private".to_owned()),
        headers: vec![("user-agent".to_owned(), b"Private".to_vec())],
    };
    (request, None)
}

/// What `requests` requests give to the extensions `ids`, whose runs end as `endings` say.
fn dispatching(ids: &[&str], endings: &[(&str, Ending)], requests: usize) -> Captured {
    let gave = |(id, ending): &(_, Ending)| (*id, Invocation::ended(ending.clone()));
    let gave: Vec<_> = endings.iter().map(gave).collect();
    dispatching_as(ids, &gave, requests)
}

/// The same, whose runs give `results`.
fn dispatching_as(ids: &[&str], results: &[(&str, Invocation)], requests: usize) -> Captured {
    let sandbox = results
        .iter()
        .fold(FakeSandbox::default(), |sandbox, (id, result)| {
            sandbox.running(&module(id), [result.clone()])
        });
    let bus = EventBus::new(
        sandbox,
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        loaded(ids),
        CommitId::parse(&"ab".repeat(20)).unwrap(),
        proposing("https://example.com/", None).unwrap(),
    );
    let sent = SentFacts {
        status: 200,
        bytes: 5,
        complete: true,
        time: Duration::from_millis(3),
    };
    let ((), mut captured) = capture(|_| {
        for _ in 0..requests {
            let answer = |(): &()| AnswerFacts {
                status: 200,
                headers: vec![],
            };
            let (proposed, _) = bus.propose(bus.observe(None, facts), &NoReading);
            let (answered, ()) = bus.answer(proposed, || (), answer, &NoReading);
            bus.finalize(bus.apply(answered, Made::Other).0, sent);
        }
    });
    captured.metrics = bus.metrics().recorded();
    captured
}

/// The sum of the counter `name` for each of its labels' values, in the order of `labels`.
fn counted(captured: &Captured, name: &str, labels: &[&str]) -> BTreeMap<Vec<String>, f64> {
    let mut sums = BTreeMap::new();
    for metric in captured.metrics.iter().filter(|one| one.name == name) {
        let key = labels
            .iter()
            .map(|label| {
                let found = metric.labels.iter().find(|(key, _)| key == label);
                found.unwrap().1.to_owned()
            })
            .collect();
        *sums.entry(key).or_default() += metric.value;
    }
    sums
}

fn key(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Nothing of the request is in `captured`.
fn without_data(captured: &Captured) {
    let text = format!("{captured:?}");
    // The message names which value got in, and never the value itself.
    for (at, secret) in [SECRET, "private", "Private"].iter().enumerate() {
        assert!(
            !text.contains(secret),
            "value {at} of the request is in the telemetry"
        );
    }
}

#[test]
fn each_dispatch_is_traced_counted_and_timed() {
    let captured = dispatching(&["acme/a", "acme/b"], &[], 1);
    let spans: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.dispatch")
        .map(|span| {
            let field = |name: &str| span.fields.get(name).unwrap().clone();
            (field("event"), field("handlers"))
        })
        .collect();
    let span = |event: &str| (event.to_owned(), "2".to_owned());
    assert_eq!(
        spans,
        [
            span("request.received"),
            span("response.answering"),
            span("response.sent")
        ]
    );
    let parents: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.invoke")
        .map(|span| span.parent.as_deref())
        .collect();
    assert_eq!(parents, [Some("whisper.extension.dispatch"); 6]);
    let handled = counted(
        &captured,
        "whisper.extension.handled",
        &["event", "outcome"],
    );
    assert_eq!(
        handled,
        BTreeMap::from([
            (key(&["request.received", "completed"]), 2.0),
            (key(&["response.answering", "completed"]), 2.0),
            (key(&["response.sent", "completed"]), 2.0),
        ])
    );
    let timed = counted(&captured, "whisper.extension.dispatch.duration", &["event"]);
    assert_eq!(timed.len(), 3);
    without_data(&captured);
}

/// FR-014a: the log says once in a minute that visitors wait, and every such request is counted once.
#[test]
fn a_request_whose_handlers_take_long_by_the_clock_is_counted_and_told_of() {
    let took = |clock| Invocation {
        spent: Spent {
            processor: Duration::from_millis(1),
            clock: Duration::from_millis(clock),
        },
        ..Invocation::ended(Ending::Completed)
    };
    // Two handlers before the page and two after it.
    for (each, delays) in [(12, None), (13, Some(3.0)), (30, Some(3.0))] {
        let both = [("acme/a", took(each)), ("acme/b", took(each))];
        let captured = dispatching_as(&["acme/a", "acme/b"], &both, 3);
        let counted = counted(&captured, "whisper.extension.delays", &[]);
        assert_eq!(counted.get(&vec![]).copied(), delays, "{each}");
        let told: Vec<_> = captured
            .events
            .iter()
            .filter(|event| event.message.contains("its visitor waited"))
            .collect();
        assert_eq!(told.len(), usize::from(delays.is_some()));
        assert!(told.iter().all(|event| event.level.as_str() == "WARN"));
        without_data(&captured);
    }
}

#[test]
fn every_outcome_is_counted_and_a_skipped_handler_is_logged() {
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let endings = [("acme/a", fault), ("acme/b", Ending::Busy)];
    let captured = dispatching(&["acme/a", "acme/b"], &endings, 2);
    let handled = counted(&captured, "whisper.extension.handled", &["outcome"]);
    // `acme/a` fails five times, the last at the second answer, and is then in quarantine.
    assert_eq!(
        handled,
        BTreeMap::from([
            (key(&["busy"]), 6.0),
            (key(&["failed"]), 5.0),
            (key(&["quarantined"]), 1.0),
        ])
    );
    let skipped: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.message.contains("a handler was skipped"))
        .map(|event| {
            let field = |name: &str| event.fields.get(name).unwrap().as_str();
            (field("extension"), field("event"), field("outcome"))
        })
        .collect();
    let busy = |event| ("acme/b", event, "busy");
    assert_eq!(skipped.len(), 7);
    assert!(skipped.contains(&("acme/a", "response.sent", "quarantined")));
    assert!(skipped.contains(&busy("response.answering")));
    without_data(&captured);
}

#[test]
fn a_call_out_of_phase_is_counted_each_time_and_logged_with_the_extensions_name() {
    let found = loaded(&["acme/a"]);
    let extension = &found.loaded[0];
    let result = Invocation {
        out_of_phase: BTreeMap::from([(HostCall::EventsRead, 3)]),
        ..Invocation::ended(Ending::Completed)
    };
    let sandbox = FakeSandbox::default().running(&module("acme/a"), [result]);
    let (states, metrics) = (FakeExtensionStates::default(), FakeMetrics::default());
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &states,
        metrics: &metrics,
    };
    let ((), mut captured) = capture(|_| {
        for second in [1, 2, 62] {
            let call = Call::start(&InvocationLimits::STANDARD);
            invoke(&ports, extension, &call, Duration::from_secs(second));
        }
    });
    captured.metrics = metrics.recorded();
    let calls = counted(&captured, "whisper.extension.out_of_phase", &["call"]);
    assert_eq!(calls, BTreeMap::from([(key(&["events.read"]), 9.0)]));
    let told: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.message.contains("its phase does not allow"))
        .collect();
    // Once in a minute.
    assert_eq!(told.len(), 2);
    assert_eq!(told[0].fields.get("extension").unwrap(), "acme/a");
    assert_eq!(told[0].fields.get("call").unwrap(), "events.read");
    assert_eq!(told[0].fields.get("times").unwrap(), "3");
}
