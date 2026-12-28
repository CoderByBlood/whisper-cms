//! Calls to services on the event bus: from which handlers they come, when they are made, and who is told
//! what came of them (specs/028-outbound-network US1; research R3, R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::{Duration, Instant};

use application::extensions::outbound::{Origin, ServiceKeys, service_table};
use application::extensions::{Call, Invocation, NoReading, Occurrence};
use domain::extension::Ending;
use domain::service::{CallFailure, ServiceCall};
use testkit::fakes::{FakeOutbound, FakeSandbox, FakeServiceCaller};

use crate::endpoints::{call as ask, replied};
use crate::support::packages::{extension, module};
use crate::support::telling::{self, ALL, Plugin, bus, counted, counter, request, viewed};
use testkit::fakes::served_commit;

type Bus = telling::Bus<FakeSandbox, FakeServiceCaller>;

const HEAD: &[u8] = br#"{"service":"api.mail.example","method":"POST","path":"/send","note":"17"}"#;

/// A shop that may call a service, emits `viewed`, and handles `events`.
const fn shop<'a>(events: &'a [&'a str]) -> Plugin<'a> {
    Plugin {
        id: "acme/shop",
        events,
        tables: "[services.\"api.mail.example\"]\n[emits.viewed]\n\
                 values = { product = \"text\", price = \"number\", note = \"text?\" }\n",
        granted: &ALL,
    }
}

fn shop_module() -> Vec<u8> {
    module("acme/shop")
}

/// A sandbox in which the shop hands over a call with `head` in every handler.
fn calling(head: &[u8]) -> FakeSandbox {
    FakeSandbox::default().calling(&shop_module(), &[(head, b"hello")])
}

/// A bus for `plugins`, whose handlers run in `sandbox`, and those of outcomes in `outcomes`.
fn with_services(
    plugins: &[Plugin<'_>],
    [sandbox, outcomes]: [FakeSandbox; 2],
    services: &FakeServiceCaller,
) -> Bus {
    let bus = bus(plugins, sandbox);
    let table = service_table(bus.extensions());
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    bus.with_services(Some((outcomes, services.clone(), outbound)))
}

/// Does all that is due at `now`.
fn work(bus: &Bus, now: Instant) {
    assert_eq!(bus.work(now), None);
}

fn outcomes(bus: &Bus) -> Vec<Call> {
    let calls = bus.service_sandbox().unwrap().calls();
    calls
        .into_iter()
        .filter(|one| one.outcome.is_some())
        .collect()
}

fn counts(bus: &Bus, outcome: &str) -> f64 {
    counted(bus.metrics(), "whisper.service.calls", ("outcome", outcome))
}

#[test]
fn a_call_is_made_after_its_handler_and_its_plugin_is_told_once() {
    let services = FakeServiceCaller::default();
    let sandboxes = [calling(HEAD), FakeSandbox::default()];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    request(&bus);
    assert_eq!(services.called(), []);
    assert!(bus.rest(None));
    work(&bus, Instant::now());
    let called = services.called();
    assert_eq!(called.len(), 1);
    assert_eq!(called[0].plugin, extension("acme/shop"));
    assert_eq!(called[0].call.message(), b"hello");

    let told = outcomes(&bus);
    assert_eq!(told.len(), 1);
    let expected =
        r#"{"content":16,"headers":[],"note":"17","service":"api.mail.example","status":200}"#;
    let call = told[0].outcome.unwrap();
    assert_eq!((call.number, call.length), (0, expected.len()));
    // With the limits of any handler, and not where events are handled.
    let limits = domain::extension::InvocationLimits::STANDARD;
    assert_eq!((told[0].work, told[0].time), (limits.work, limits.time));
    assert_eq!(bus.sandbox().calls().len(), 1);
    work(&bus, Instant::now());
    assert_eq!(outcomes(&bus).len(), 1);
    assert_eq!(
        (counts(&bus, "answered"), counts(&bus, "refused")),
        (1.0, 0.0)
    );
}

/// Research R3: from every phase that permits it, and from handlers of events of plugins.
#[test]
fn calls_come_from_every_handler_that_may_call() {
    let events = [
        "system.started",
        "request.received",
        "content.resolved",
        "response.answering",
        "response.sent",
        "system.stopping",
    ];
    for event in events {
        let services = FakeServiceCaller::default();
        let events = [event];
        let sandboxes = [calling(HEAD), FakeSandbox::default()];
        let bus = with_services(&[shop(&events)], sandboxes, &services);
        bus.started(&served_commit(), &NoReading);
        request(&bus);
        bus.stopping(&served_commit(), &NoReading);
        work(&bus, Instant::now());
        let expected = usize::from(event != "response.answering");
        assert_eq!(services.called().len(), expected, "{event}");
    }
    let listening = Plugin {
        id: "acme/shop",
        events: &[],
        tables: "[services.\"api.mail.example\"]\n[listens.\"acme/till:viewed\"]\n\
                 values = { price = \"number\" }\n",
        granted: &ALL,
    };
    let till = crate::support::telling::shop("acme/till", &["response.sent"]);
    let services = FakeServiceCaller::default();
    let sandbox = calling(HEAD).emitting(&module("acme/till"), &[&viewed(1)]);
    let sandboxes = [sandbox, FakeSandbox::default()];
    let bus = with_services(&[listening, till], sandboxes, &services);
    request(&bus);
    work(&bus, Instant::now());
    assert_eq!(services.called().len(), 1);
}

#[test]
fn an_endpoint_hands_over_calls() {
    let shop = Plugin {
        tables: "[services.\"api.mail.example\"]\n[endpoints.paid]\nmethod = \"POST\"\n\
                 path = \"orders/{number}/paid\"\n[endpoints.calendar]\nmethod = \"GET\"\n\
                 path = \"events.ics\"\n",
        ..shop(&[])
    };
    let services = FakeServiceCaller::default();
    let endpoints = calling(HEAD).running(&shop_module(), [replied(r#"{"status":200}"#, b"")]);
    let bus = bus(&[shop], FakeSandbox::default());
    let bus = crate::endpoints::serving(bus, endpoints);
    let table = service_table(bus.extensions());
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let bus = bus.with_services(Some((FakeSandbox::default(), services.clone(), outbound)));
    let _ = ask(&bus);
    work(&bus, Instant::now());
    assert_eq!(services.called().len(), 1);
}

/// FR-006.
#[test]
fn nothing_is_made_of_a_handler_that_failed() {
    let failed = Invocation::ended(Ending::Fault {
        reason: "trap".to_owned(),
    });
    let services = FakeServiceCaller::default();
    let sandbox = calling(HEAD).running(&shop_module(), [failed]);
    let sandboxes = [sandbox, FakeSandbox::default()];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    request(&bus);
    work(&bus, Instant::now());
    assert_eq!(services.called(), []);
}

/// What an outcome's handler emits reaches those who may hear of the first call's cause: after a request
/// only those that observe requests.
#[test]
fn what_an_outcome_emits_is_of_a_request_if_the_first_call_was() {
    let observes = counter("acme/a");
    let blind = Plugin {
        granted: &[],
        ..counter("acme/b")
    };
    for (event, heard) in [
        ("response.sent", vec!["acme/a"]),
        ("system.started", vec!["acme/a", "acme/b"]),
    ] {
        let events = [event];
        let plugins = [observes, blind, shop(&events)];
        let outcomes = FakeSandbox::default().emitting(&shop_module(), &[&viewed(3)]);
        let services = FakeServiceCaller::default();
        let bus = with_services(&plugins, [calling(HEAD), outcomes], &services);
        if event == "system.started" {
            bus.started(&served_commit(), &NoReading);
        } else {
            request(&bus);
        }
        work(&bus, Instant::now());
        // All of it runs apart from what visitors wait for.
        assert_eq!(bus.sandbox().calls().len(), 1);
        let sandbox = bus.service_sandbox().unwrap();
        let told: Vec<_> = sandbox
            .runs()
            .iter()
            .zip(sandbox.calls())
            .filter(|(_, call)| matches!(call.event, Some(Occurrence::Plugin { .. })))
            .map(|((ran, _), _)| ran.clone())
            .collect();
        let heard: Vec<_> = heard.into_iter().map(module).collect();
        assert_eq!(told, heard, "{event}");
    }
}

/// FR-013: each outcome may hand over the next call, until the chain has five.
#[test]
fn a_chain_ends_after_five_calls() {
    let services = FakeServiceCaller::default();
    let sandboxes = [calling(HEAD), calling(HEAD)];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    request(&bus);
    work(&bus, Instant::now());
    assert_eq!(services.called().len(), 5);
    assert_eq!(outcomes(&bus).len(), 5);
    assert_eq!(counts(&bus, "refused"), 1.0);
}

/// FR-014: a handler that fails is not called again for the same outcome, and in quarantine none is.
#[test]
fn an_outcome_is_told_once_and_not_in_quarantine() {
    let failed = Invocation::ended(Ending::Fault {
        reason: "trap".to_owned(),
    });
    let services = FakeServiceCaller::default();
    let outcomes_fail = FakeSandbox::default().running(&shop_module(), [failed]);
    let sandboxes = [calling(HEAD), outcomes_fail];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    for _ in 0..10 {
        request(&bus);
    }
    work(&bus, Instant::now());
    let made = services.called().len();
    let told = outcomes(&bus).len();
    assert!(told < made, "{told} of {made}");
    let dropped = u32::try_from(made - told).unwrap();
    assert_eq!(counts(&bus, "dropped"), f64::from(dropped));
}

#[test]
fn a_repeat_is_made_when_its_time_has_come() {
    let services =
        FakeServiceCaller::default().giving("api.mail.example", [Err(CallFailure::NoConnection)]);
    let sandboxes = [calling(HEAD), FakeSandbox::default()];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    request(&bus);
    let now = Instant::now();
    let next = bus.work(now).unwrap();
    assert!(next >= now + Duration::from_secs(2));
    let next = bus.work(next).unwrap();
    assert_eq!(bus.work(next), None);
    assert_eq!(services.called().len(), 3);
    let repeats = bus.metrics().recorded();
    let repeats = repeats
        .iter()
        .filter(|one| one.name == "whisper.service.repeats");
    assert_eq!(repeats.count(), 2);
    assert_eq!(counts(&bus, "no-connection"), 1.0);
}

#[test]
fn a_stop_ends_the_work_and_counts_what_is_lost() {
    let services = FakeServiceCaller::default();
    let sandboxes = [calling(HEAD), FakeSandbox::default()];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    request(&bus);
    bus.stop_services();
    assert_eq!(counts(&bus, "lost"), 1.0);
    assert!(!bus.rest(None));
    work(&bus, Instant::now());
    assert_eq!(services.called(), []);
}

/// SC-001: a server whose plugins call no service has nothing of all this.
#[test]
fn a_bus_without_services_does_nothing_for_them() {
    let plugin = shop(&["response.sent"]);
    let bus = bus(&[plugin], calling(HEAD));
    request(&bus);
    assert!(bus.service_sandbox().is_none());
    assert!(!bus.rest(None));
    assert_eq!(bus.work(Instant::now()), None);
    bus.stop_services();
    let refused = counted(
        bus.metrics(),
        "whisper.service.calls",
        ("outcome", "refused"),
    );
    assert_eq!(refused, 1.0);
}

/// Scenario 2 of US4: the log says when calls to a service are paused.
#[test]
fn a_service_that_fails_again_and_again_is_paused() {
    let services =
        FakeServiceCaller::default().giving("api.mail.example", [Err(CallFailure::BrokenOff)]);
    let sandboxes = [calling(HEAD), FakeSandbox::default()];
    let bus = with_services(&[shop(&["response.sent"])], sandboxes, &services);
    for _ in 0..20 {
        request(&bus);
        work(&bus, Instant::now());
    }
    assert!(services.called().len() < 20, "{}", services.called().len());
    assert!(counts(&bus, "paused") > 0.0);
    // The same bus without services has nothing to do.
    let none: Bus = telling::bus(&[shop(&[])], FakeSandbox::default()).with_services(None);
    assert_eq!(none.work(Instant::now()), None);
}

/// Nobody is told of the call of a plugin that the server does not have.
#[test]
fn the_outcome_of_an_unknown_plugin_is_dropped() {
    let other = Plugin {
        id: "acme/other",
        ..shop(&[])
    };
    let table = service_table(&telling::load(&[other]));
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let call = ServiceCall::parse(HEAD, Vec::new()).unwrap();
    let id = extension("acme/other");
    let first = Origin::first(false);
    let reserved = outbound.reserve(&id, first, 0, call, Instant::now());
    reserved.unwrap().commit();
    let services = FakeServiceCaller::default();
    let bus = bus(&[shop(&[])], FakeSandbox::default());
    let bus: Bus = bus.with_services(Some((FakeSandbox::default(), services.clone(), outbound)));
    work(&bus, Instant::now());
    assert_eq!(services.called().len(), 1);
    assert_eq!(outcomes(&bus), []);
}
