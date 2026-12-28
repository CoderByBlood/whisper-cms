//! The event bus: who subscribes to what, and which handlers each phase of a request runs, with
//! what (specs/022-event-bus-phases US1, FR-005 to FR-008, FR-013 to FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

use application::extensions::{
    AnswerFacts, Applied, EventBus, Invocation, LoadPorts, LoadedExtensions, NoReading,
    RequestEvents, RequestFacts, RequestPhases, SentFacts, Spent, load_installed, subscriptions,
};
use application::proposals::Made;
use application::serving::FoundItem;
use domain::address::Address;
use domain::content::{ContentChange, ContentKind};
use domain::extension::{Capability, Ending, EventName, Need, PluginOrder};
use domain::policy::{Grants, PolicySet};
use testkit::fakes::{
    FakeExtensionStates, FakeInsertionMarkup, FakeKeptSnippets, FakeMetrics, FakePackageFiles,
    FakeSandbox, proposing,
};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, extension, module, policy, signed};
use testkit::fakes::served_commit;

/// A plugin `id` that subscribes to `events`, and requests `observe-requests` as `need` says.
fn plugin(id: &str, events: &[&str], need: Need) -> Package {
    Package::plugin(id, "1.0.0")
        .subscribing(events)
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, need)
        .with("module.wasm", &module(id))
}

/// A policy that grants `log` to every extension, and `observe-requests` to those of `observing`.
fn grants(all: &[&str], observing: &[&str]) -> PolicySet {
    granting(all, observing, Capability::ObserveRequests)
}

/// The same, with `capability` granted to those of `some`.
fn granting(all: &[&str], some: &[&str], capability: Capability) -> PolicySet {
    let grants = all.iter().map(|id| {
        let mut capabilities = vec![Capability::Log];
        if some.contains(id) {
            capabilities.push(capability);
        }
        Grants::new(extension(id), capabilities).unwrap()
    });
    policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap()
}

/// `packages`, loaded with `policy`; their modules are the bytes of their ids.
fn load(packages: &[(&str, Package)], policy: &PolicySet) -> LoadedExtensions<Vec<u8>> {
    let files = packages
        .iter()
        .fold(FakePackageFiles::default(), |files, (id, package)| {
            signed(package.clone()).add_to(files, &Path::new("/x").join(id))
        });
    let mut shop = Shop::new(files);
    for (id, _) in packages {
        shop.modules = shop.modules.shaping(&module(id), modules::echoing_shape());
    }
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    load_installed(
        &ports,
        Path::new("/x"),
        policy,
        (None, &PluginOrder::default()),
    )
    .without_templates()
}

const IDS: [&str; 5] = ["acme/d", "acme/a", "acme/c", "acme/b", "acme/e"];

/// Five plugins: `acme/c` does without `observe-requests`, and `acme/e` cannot.
fn site() -> LoadedExtensions<Vec<u8>> {
    let packages = [
        plugin("acme/d", &["content.resolved"], Need::Required),
        plugin(
            "acme/a",
            &["request.received", "response.answering", "response.sent"],
            Need::Required,
        ),
        plugin(
            "acme/c",
            &["content.resolved", "system.stopping"],
            Need::Optional,
        ),
        plugin(
            "acme/b",
            &["system.started", "request.received"],
            Need::Optional,
        ),
        plugin("acme/e", &["request.received"], Need::Required),
    ];
    let packages: Vec<_> = IDS.into_iter().zip(packages).collect();
    load(&packages, &grants(&IDS, &["acme/a", "acme/b", "acme/d"]))
}

fn names(ids: &[domain::policy::ExtensionId]) -> Vec<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[test]
fn subscriptions_are_those_of_the_loaded_extensions_in_name_order() {
    let found = site();
    let refused: Vec<_> = found.refused.iter().map(|one| one.place.clone()).collect();
    assert_eq!(refused, ["extensions/acme/e"]);
    let subscriptions = subscriptions(&found);
    let of = |event| names(subscriptions.handlers(event));
    assert_eq!(of(EventName::RequestReceived), ["acme/a", "acme/b"]);
    assert_eq!(of(EventName::ContentResolved), ["acme/d"]);
    assert_eq!(of(EventName::ResponseAnswering), ["acme/a"]);
    assert_eq!(of(EventName::ResponseSent), ["acme/a"]);
    assert_eq!(of(EventName::SystemStarted), ["acme/b"]);
    // Without `observe-requests`, `acme/c` gets only what needs nothing.
    assert_eq!(of(EventName::SystemStopping), ["acme/c"]);
    assert_eq!(subscriptions.request_handlers(), 4);
}

#[test]
fn the_fingerprint_changes_with_the_subscriptions() {
    let packages = |events: &[&str]| [("acme/a", plugin("acme/a", events, Need::Optional))];
    let policy = grants(&["acme/a"], &["acme/a"]);
    let one = load(&packages(&["system.started"]), &policy);
    let other = load(&packages(&["system.stopping"]), &policy);
    let without = load(&packages(&["request.received"]), &grants(&["acme/a"], &[]));
    let with = load(&packages(&["request.received"]), &policy);
    assert_ne!(one.fingerprint(), other.fingerprint());
    assert_ne!(without.fingerprint(), with.fingerprint());
    assert_eq!(
        one.fingerprint(),
        load(&packages(&["system.started"]), &policy).fingerprint()
    );
}

type Bus =
    EventBus<FakeSandbox, FakeExtensionStates, FakeMetrics, FakeInsertionMarkup, FakeKeptSnippets>;

fn bus(found: LoadedExtensions<Vec<u8>>) -> Bus {
    EventBus::new(
        FakeSandbox::default(),
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        found,
        proposing("https://example.com/", None).unwrap(),
    )
}

/// What the bus ran: whose module, for which event, with which work and time.
fn ran(bus: &Bus) -> Vec<(String, String, u64, Duration)> {
    let runs = bus.sandbox().runs();
    let calls = bus.sandbox().calls();
    runs.iter()
        .zip(calls)
        .map(|((module, _), call)| {
            let id = IDS
                .iter()
                .find(|id| self::module(id) == *module)
                .unwrap_or(&"?");
            let event = call.event.map_or("start", |event| event.during().as_str());
            ((*id).to_owned(), event.to_owned(), call.work, call.time)
        })
        .collect()
}

fn facts(item: bool) -> (RequestFacts, Option<FoundItem>) {
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: "/2026/hello/".to_owned(),
        query: Some("a=1".to_owned()),
        headers: vec![
            ("user-agent".to_owned(), b"Browser".to_vec()),
            ("cookie".to_owned(), b"secret".to_vec()),
        ],
    };
    let item = item.then(|| FoundItem {
        kind: ContentKind::Post,
        address: "/2026/hello/".to_owned(),
    });
    (request, item)
}

fn answer() -> AnswerFacts {
    AnswerFacts {
        status: 200,
        headers: vec![("content-type".to_owned(), b"text/html".to_vec())],
    }
}

/// A request up to the moment before it is sent: with an item, or without.
fn up_to_sending(bus: &Bus, item: bool) -> Applied<RequestEvents> {
    let (proposed, _) = bus.propose(bus.observe(None, || facts(item)), &NoReading);
    let (answered, ()) = bus.answer(proposed, || (), |()| answer(), &NoReading);
    bus.apply(answered, Made::Other).0
}

const SENT: SentFacts = SentFacts {
    status: 200,
    bytes: 1_234,
    complete: true,
    time: Duration::from_millis(7),
};

#[test]
fn each_phase_runs_its_handlers_in_order_with_their_shares() {
    let bus = bus(site());
    let observed = bus.observe(None, || facts(true));
    let (proposed, _) = bus.propose(observed, &NoReading);
    let share = (10_000_000, Duration::from_micros(12_500));
    let event = |id: &str, event: &str, (work, time): (u64, Duration)| {
        (id.to_owned(), event.to_owned(), work, time)
    };
    assert_eq!(
        ran(&bus),
        [
            event("acme/a", "request.received", share),
            event("acme/b", "request.received", share),
            event("acme/d", "content.resolved", share),
        ]
    );
    // The answer is made after these, and before anyone hears of it.
    let (answered, before) = bus.answer(proposed, || ran(&bus).len(), |_| answer(), &NoReading);
    assert_eq!(before, 3);
    assert_eq!(
        ran(&bus).last(),
        Some(&event("acme/a", "response.answering", share))
    );
    let (applied, _) = bus.apply(answered, Made::Other);
    assert_eq!(ran(&bus).len(), 4, "nothing runs in apply");
    bus.finalize(applied, SENT);
    let all = ran(&bus);
    assert_eq!(
        all.last(),
        Some(&event(
            "acme/a",
            "response.sent",
            (20_000_000, Duration::from_millis(50))
        ))
    );
    let calls = bus.sandbox().calls();
    let data: Vec<_> = calls
        .iter()
        .filter_map(|call| call.event.as_ref())
        .map(|event| event.data().to_owned())
        .collect();
    assert_eq!(
        data,
        [
            r#"{"method":"GET","path":"/2026/hello/","query":"a=1","feed":null,"headers":{"user-agent":"Browser"},"cut":[]}"#,
            r#"{"method":"GET","path":"/2026/hello/","query":"a=1","feed":null,"headers":{"user-agent":"Browser"},"cut":[]}"#,
            r#"{"kind":"post","address":"/2026/hello/","cut":[]}"#,
            r#"{"status":200,"feed":null,"headers":{"content-type":"text/html"},"cut":[]}"#,
            r#"{"status":200,"feed":null,"bytes":1234,"complete":true,"milliseconds":7,"cut":[]}"#,
        ]
    );
}

#[test]
fn content_is_resolved_only_for_a_found_item() {
    let bus = bus(site());
    bus.finalize(
        up_to_sending(&bus, false),
        SentFacts {
            complete: false,
            ..SENT
        },
    );
    let events: Vec<_> = ran(&bus)
        .into_iter()
        .map(|(id, event, ..)| format!("{id} {event}"))
        .collect();
    assert_eq!(
        events,
        [
            "acme/a request.received",
            "acme/b request.received",
            "acme/a response.answering",
            "acme/a response.sent",
        ]
    );
}

#[test]
fn the_system_events_carry_the_commit_with_the_limits_of_an_invocation() {
    let bus = bus(site());
    bus.started(&served_commit(), &NoReading);
    // Told that the server closes, it stops.
    bus.closing(&served_commit(), &NoReading);
    let limits = (20_000_000, Duration::from_millis(100));
    let ran: Vec<_> = ran(&bus)
        .into_iter()
        .map(|(id, event, work, time)| (id, event, (work, time)))
        .collect();
    assert_eq!(
        ran,
        [
            ("acme/b".to_owned(), "system.started".to_owned(), limits),
            ("acme/c".to_owned(), "system.stopping".to_owned(), limits),
        ]
    );
    let data = bus.sandbox().calls()[0].event.clone().unwrap();
    assert_eq!(
        data.data(),
        format!("{{\"commit\":\"{}\"}}", "ab".repeat(20))
    );
}

#[test]
fn without_subscriptions_nothing_is_gathered_or_run() {
    let found = load(
        &[("acme/a", Package::plugin("acme/a", "1.0.0"))],
        &grants(&["acme/a"], &[]),
    );
    assert_eq!(found.loaded.len(), 1);
    let bus = bus(found);
    assert!(bus.subscriptions().is_empty());
    assert_eq!(bus.extensions().loaded.len(), 1);
    let asked = Cell::new(false);
    let observed = bus.observe(None, || {
        asked.set(true);
        facts(true)
    });
    let (answered, ()) = bus.answer(
        bus.propose(observed, &NoReading).0,
        || (),
        |()| {
            asked.set(true);
            answer()
        },
        &NoReading,
    );
    bus.finalize(bus.apply(answered, Made::Other).0, SENT);
    bus.started(&served_commit(), &NoReading);
    bus.closing(&served_commit(), &NoReading);
    assert!(!asked.get());
    assert_eq!(bus.sandbox().runs().len(), 0);
    assert_eq!(bus.metrics().recorded().len(), 0);
}

#[test]
fn only_what_was_sent_is_heard_without_handlers_before_the_answer() {
    let packages = [(
        "acme/a",
        plugin("acme/a", &["response.sent"], Need::Required),
    )];
    let bus = bus(load(&packages, &grants(&["acme/a"], &["acme/a"])));
    let asked = Cell::new(false);
    let observed = bus.observe(None, || {
        asked.set(true);
        facts(true)
    });
    let (answered, ()) = bus.answer(
        bus.propose(observed, &NoReading).0,
        || (),
        |()| {
            asked.set(true);
            answer()
        },
        &NoReading,
    );
    assert!(bus.finalizes());
    bus.finalize(bus.apply(answered, Made::Other).0, SENT);
    assert!(!asked.get());
    let events: Vec<_> = ran(&bus).into_iter().map(|(_, event, ..)| event).collect();
    assert_eq!(events, ["response.sent"]);
}

#[test]
fn nothing_of_one_request_reaches_the_handlers_of_the_next() {
    let bus = bus(site());
    let first = up_to_sending(&bus, true);
    let second = bus.observe(None, || {
        let (mut request, item) = facts(false);
        request.path = "/other/".to_owned();
        request.query = None;
        request.headers.clear();
        (request, item)
    });
    let missing = |(): &()| AnswerFacts {
        status: 404,
        headers: Vec::new(),
    };
    let (second, ()) = bus.answer(
        bus.propose(second, &NoReading).0,
        || (),
        missing,
        &NoReading,
    );
    let (second, _) = bus.apply(second, Made::Other);
    bus.finalize(first, SENT);
    let before = bus.sandbox().calls().len();
    bus.finalize(
        second,
        SentFacts {
            status: 404,
            ..SENT
        },
    );
    let calls = bus.sandbox().calls();
    let data: Vec<_> = calls
        .iter()
        .skip(4)
        .filter_map(|call| call.event.as_ref())
        .map(|event| event.data().to_owned())
        .collect();
    assert_eq!(before, 8);
    assert_eq!(
        data,
        [
            r#"{"method":"GET","path":"/other/","query":null,"feed":null,"headers":{},"cut":[]}"#,
            r#"{"method":"GET","path":"/other/","query":null,"feed":null,"headers":{},"cut":[]}"#,
            r#"{"status":404,"feed":null,"headers":{},"cut":[]}"#,
            r#"{"status":200,"feed":null,"bytes":1234,"complete":true,"milliseconds":7,"cut":[]}"#,
            r#"{"status":404,"feed":null,"bytes":1234,"complete":true,"milliseconds":7,"cut":[]}"#,
        ]
    );
}

/// A bus for `found` whose sandbox ends each run of the modules of `ending` as it says.
fn ending_bus(found: LoadedExtensions<Vec<u8>>, ending: &[(&str, Ending)]) -> Bus {
    let sandbox = ending
        .iter()
        .fold(FakeSandbox::default(), |sandbox, (id, ending)| {
            sandbox.running(&module(id), [Invocation::ended(ending.clone())])
        });
    EventBus::new(
        sandbox,
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        found,
        proposing("https://example.com/", None).unwrap(),
    )
}

/// How often the bus counted an invocation of an event that ended as `outcome`.
fn counted(bus: &Bus, outcome: &str) -> f64 {
    bus.metrics()
        .recorded()
        .iter()
        .filter(|one| one.name == "whisper.extension.invocations")
        .filter(|one| one.labels.contains(&("entry", "event")))
        .filter(|one| one.labels.contains(&("outcome", outcome)))
        .map(|one| one.value)
        .sum()
}

#[test]
fn a_failing_handler_ends_only_its_call_and_then_is_left_out_without_its_share_going_to_others() {
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let bus = ending_bus(site(), &[("acme/a", fault)]);
    for _ in 0..3 {
        bus.finalize(up_to_sending(&bus, true), SENT);
    }
    let ran: Vec<_> = ran(&bus)
        .into_iter()
        .map(|(id, event, work, time)| (format!("{id} {event}"), (work, time)))
        .collect();
    let share = (10_000_000, Duration::from_micros(12_500));
    let request = |a: bool| {
        let mut events = vec![];
        if a {
            events.push("acme/a request.received");
        }
        events.extend(["acme/b request.received", "acme/d content.resolved"]);
        events
    };
    // The fifth failure, the last of the second request before its answer, puts `acme/a` in
    // quarantine: it is not told what was sent, nor anything of the third request.
    let expected: Vec<&str> = [
        request(true),
        vec!["acme/a response.answering", "acme/a response.sent"],
        request(true),
        vec!["acme/a response.answering"],
        request(false),
    ]
    .concat();
    let names: Vec<&str> = ran.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, expected);
    assert!(
        ran.iter()
            .filter(|(name, _)| !name.ends_with("sent"))
            .all(|(_, given)| *given == share)
    );
    assert_eq!(counted(&bus, "fault"), 5.0);
    assert_eq!(counted(&bus, "quarantined"), 4.0);
    assert_eq!(counted(&bus, "completed"), 6.0);
}

#[test]
fn a_busy_handler_is_counted_and_not_held_against_it() {
    let bus = ending_bus(site(), &[("acme/b", Ending::Busy)]);
    for _ in 0..10 {
        bus.finalize(up_to_sending(&bus, false), SENT);
    }
    let b = ran(&bus)
        .into_iter()
        .filter(|(id, ..)| id == "acme/b")
        .count();
    assert_eq!(b, 10);
    assert_eq!(counted(&bus, "busy"), 10.0);
    assert_eq!(counted(&bus, "quarantined"), 0.0);
}

#[test]
fn an_extension_in_quarantine_is_not_told_that_the_server_stops() {
    let found = load(
        &[(
            "acme/x",
            plugin(
                "acme/x",
                &["system.started", "system.stopping"],
                Need::Optional,
            ),
        )],
        &grants(&["acme/x"], &[]),
    );
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let bus = ending_bus(found, &[("acme/x", fault)]);
    for _ in 0..5 {
        bus.started(&served_commit(), &NoReading);
    }
    bus.closing(&served_commit(), &NoReading);
    assert_eq!(bus.sandbox().runs().len(), 5);
    assert_eq!(counted(&bus, "quarantined"), 1.0);
}

/// specs/039-live-content-updates contracts/host-interface.md: all parts go to a plugin one after the other, outside a
/// request, and only to one that may follow content.
#[test]
fn changed_content_is_told_in_parts_to_whom_it_is_granted() {
    let ids = ["acme/a", "acme/b", "acme/c"];
    let follower = |id| {
        plugin(id, &["content.changed"], Need::Optional)
            .manifest_with("\"^0.3\"", "\"^0.3.16\"")
            .requesting(Capability::FollowContent, Need::Optional)
    };
    let packages = ids.map(|id| (id, follower(id)));
    let changes: Vec<_> = (0..60)
        .map(|number| Address::new([format!("p{number}")]).unwrap())
        .map(|address| ContentChange::published(ContentKind::Page, address))
        .collect();
    let told = |granted: &[&str]| {
        let bus = bus(load(
            &packages,
            &granting(&ids, granted, Capability::FollowContent),
        ));
        let parts = [
            bus.changed(&changes, &NoReading),
            bus.changed(&[], &NoReading),
        ];
        (parts, ran(&bus))
    };
    let limits = (20_000_000, Duration::from_millis(100));
    let (parts, runs) = told(&["acme/a", "acme/c"]);
    assert_eq!(parts, [2, 0]);
    let runs: Vec<_> = { runs.iter() }
        .map(|(id, event, work, time)| (id.as_str(), event.as_str(), (*work, *time)))
        .collect();
    let one = |id| (id, "content.changed", limits);
    assert_eq!(
        runs,
        [one("acme/a"), one("acme/c"), one("acme/a"), one("acme/c")]
    );
    // Nobody hears of them.
    assert_eq!(told(&[]), ([0, 0], vec![]));
}

#[test]
fn finalizing_takes_no_time_when_nobody_hears_what_was_sent() {
    let packages = [(
        "acme/a",
        plugin("acme/a", &["request.received"], Need::Required),
    )];
    let bus = bus(load(&packages, &grants(&["acme/a"], &["acme/a"])));
    assert!(!bus.finalizes());
    let applied = up_to_sending(&bus, true);
    let before = ran(&bus).len();
    bus.finalize(applied, SENT);
    assert_eq!(ran(&bus).len(), before);
}

/// FR-014b: whatever a request's handlers took is not left for those after them, and nobody is held responsible.
#[test]
fn the_handlers_of_a_request_have_a_second_by_the_clock_together() {
    let took = |milliseconds| Invocation {
        spent: Spent {
            processor: Duration::from_millis(1),
            clock: Duration::from_millis(milliseconds),
        },
        ..Invocation::ended(Ending::Completed)
    };
    let sandbox = FakeSandbox::default()
        .running(&module("acme/a"), [took(300)])
        .running(&module("acme/b"), [took(500)])
        .running(&module("acme/d"), [took(400)]);
    let bus = EventBus::new(
        sandbox,
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        site(),
        proposing("https://example.com/", None).unwrap(),
    );
    for _ in 0..2 {
        let applied = up_to_sending(&bus, true);
        bus.finalize(applied, SENT);
    }
    let left: Vec<_> = bus.sandbox().clocks();
    let left: Vec<_> = left.iter().map(Duration::as_millis).collect();
    let alone = Duration::MAX.as_millis();
    // Received by `a` and `b`, resolved by `d`, answering by `a`; and when it is sent, no visitor waits.
    assert_eq!(left, [1_000, 700, 200, 0, alone].repeat(2));
}
