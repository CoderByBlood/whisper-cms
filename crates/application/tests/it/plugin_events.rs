//! Events of plugins on the event bus: who is told, in what order, and with which part of the
//! emitter's share (specs/081-plugin-events US1 to US3).

use std::time::Duration;

use application::extensions::{
    Call, Invocation, InvokePorts, Invoked, NoReading, Occurrence, RequestPhases, Sandbox,
    SandboxError, Spent, Surroundings, invoke, subscriptions,
};
use application::proposals::{Mode, Proposing};
use domain::extension::{
    Access, Capability, Ending, EventName, HostCall, InvocationLimits, RequestBudget,
};
use domain::plugin_event::{Emission, EmitRefusal};
use testkit::fakes::{FakeExtensionStates, FakeMetrics, FakeSandbox, proposing};

use crate::proposal_trace::{header, visit};
use crate::support::packages::{extension, module};
use crate::support::telling::{
    ALL, Bus, Plugin, bus, counted, counter, emitting, judging_bus, load, ran, request, shop,
    viewed,
};
use testkit::fakes::served_commit;

const RESOLVED: &[&str] = &["content.resolved"];
const EVERY: &[&str] = &[
    "request.received",
    "content.resolved",
    "response.answering",
    "response.sent",
    "system.started",
    "system.stopping",
];
const HANDLED: &str = "whisper.extension.handled";
const EMITTED: &str = "whisper.events.emitted";

/// The data of the events of plugins that `bus` told of, in order.
fn told(bus: &Bus) -> Vec<String> {
    let calls = bus.sandbox().calls();
    let events = calls.iter().filter_map(|call| match &call.event {
        Some(Occurrence::Plugin { event, .. }) => Some(event.data().to_owned()),
        _ => None,
    });
    events.collect()
}

fn pairs(found: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = found
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
    owned.collect()
}

#[test]
fn a_subscriber_is_told_once_with_the_values_that_it_names() {
    let plugins = [counter("acme/count"), shop("acme/shop", RESOLVED)];
    let bus = bus(&plugins, emitting(&[("acme/shop", &[&viewed(9)])]));
    request(&bus);
    assert_eq!(
        ran(bus.sandbox(), &plugins),
        pairs(&[
            ("acme/shop", "content.resolved"),
            ("acme/count", "content.resolved > acme/shop:viewed"),
        ])
    );
    let data = r#"{"event":"acme/shop:viewed","data":{"price":9.0}}"#;
    assert_eq!(told(&bus), [data]);
    assert_eq!(counted(bus.metrics(), EMITTED, ("outcome", "sent")), 1.0);
}

#[test]
fn all_subscribers_of_an_event_are_told_before_the_next_event() {
    let plugins = [
        counter("acme/b"),
        shop("acme/shop", RESOLVED),
        counter("acme/a"),
        counter("beta/c"),
    ];
    let events = [&*viewed(1), &viewed(2)];
    let bus = bus(&plugins, emitting(&[("acme/shop", &events)]));
    request(&bus);
    let event = "content.resolved > acme/shop:viewed";
    let round = [("acme/a", event), ("acme/b", event), ("beta/c", event)];
    let ran = ran(bus.sandbox(), &plugins);
    assert_eq!(ran[1..], pairs(&[round, round].concat()));
    let prices: Vec<_> = told(&bus)
        .iter()
        .map(|data| data.contains("\"price\":1.0"))
        .collect();
    assert_eq!(prices, [true, true, true, false, false, false]);
}

#[test]
fn an_event_that_nobody_hears_is_taken_as_any_other() {
    let plugins = [shop("acme/shop", RESOLVED)];
    let bus = bus(&plugins, emitting(&[("acme/shop", &[&viewed(1)])]));
    request(&bus);
    assert_eq!(ran(bus.sandbox(), &plugins).len(), 1);
    let of = |outcome| counted(bus.metrics(), EMITTED, ("outcome", outcome));
    assert_eq!((of("unheard"), of("sent")), (1.0, 0.0));
    let refused = "whisper.events.refused";
    for refusal in EmitRefusal::ALL {
        let reason = ("reason", refusal.as_str());
        assert_eq!(counted(bus.metrics(), refused, reason), 0.0);
    }
}

#[test]
fn what_does_not_fit_is_refused_and_the_emitter_goes_on() {
    let plugins = [counter("acme/count"), shop("acme/shop", RESOLVED)];
    let events = [
        r#"{"event":"viewed","data":{"product":7,"price":1}}"#,
        r#"{"event":"bought","data":{}}"#,
        "no",
        &viewed(3),
    ];
    let bus = bus(&plugins, emitting(&[("acme/shop", &events)]));
    request(&bus);
    assert_eq!(told(&bus).len(), 1);
    let refused = |reason| counted(bus.metrics(), "whisper.events.refused", ("reason", reason));
    let reasons = ["values", "not-declared", "malformed"];
    assert_eq!(reasons.map(refused), [1.0, 1.0, 1.0]);
    let completed = counted(bus.metrics(), HANDLED, ("outcome", "completed"));
    assert_eq!(completed, 2.0, "a refusal is no failure");
}

#[test]
fn a_handler_emits_at_most_sixteen_events() {
    let plugins = [counter("acme/count"), shop("acme/shop", RESOLVED)];
    let event = viewed(1);
    let bus = bus(&plugins, emitting(&[("acme/shop", &[&*event; 18])]));
    request(&bus);
    assert_eq!(told(&bus).len(), 16);
    let refused = ("reason", "too-many");
    assert_eq!(
        counted(bus.metrics(), "whisper.events.refused", refused),
        2.0
    );
}

#[test]
fn nothing_is_sent_of_a_handler_that_fails_nor_later() {
    let plugins = [counter("acme/count"), shop("acme/shop", RESOLVED)];
    let failing = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let results = [failing, Ending::Completed].map(Invocation::ended);
    let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
    let bus = bus(&plugins, sandbox.running(&module("acme/shop"), results));
    request(&bus);
    assert_eq!(told(&bus).len(), 0);
    let of = |outcome| counted(bus.metrics(), EMITTED, ("outcome", outcome));
    assert_eq!((of("discarded"), of("sent")), (1.0, 0.0));
    request(&bus);
    assert_eq!(told(&bus).len(), 1);
}

#[test]
fn events_of_one_name_of_two_plugins_are_two_events() {
    let other = Plugin {
        tables: "[listens.\"beta/shop:viewed\"]\nvalues = { product = \"text\" }\n",
        ..counter("acme/other")
    };
    let plugins = [
        counter("acme/count"),
        other,
        shop("acme/shop", RESOLVED),
        shop("beta/shop", RESOLVED),
    ];
    let event = viewed(1);
    let sandbox = emitting(&[("acme/shop", &[&event]), ("beta/shop", &[&event])]);
    let bus = bus(&plugins, sandbox);
    request(&bus);
    assert_eq!(
        ran(bus.sandbox(), &plugins)[2..],
        pairs(&[
            ("acme/count", "content.resolved > acme/shop:viewed"),
            ("acme/other", "content.resolved > beta/shop:viewed"),
        ])
    );
}

#[test]
fn events_are_sent_after_all_handlers_of_the_event_and_before_the_next() {
    let last = Plugin {
        events: EVERY,
        ..counter("acme/z")
    };
    let plugins = [counter("acme/a"), shop("acme/shop", EVERY), last];
    let run = || {
        let bus = bus(&plugins, emitting(&[("acme/shop", &[&viewed(1)])]));
        bus.started(&served_commit(), &NoReading);
        request(&bus);
        bus.closing(&served_commit(), &NoReading);
        (ran(bus.sandbox(), &plugins), told(&bus))
    };
    let order = [
        "system.started",
        "request.received",
        "content.resolved",
        "response.answering",
        "response.sent",
        "system.stopping",
    ];
    let expected: Vec<_> = order
        .iter()
        .flat_map(|event| {
            let caused = format!("{event} > acme/shop:viewed");
            [
                ("acme/shop".to_owned(), (*event).to_owned()),
                ("acme/z".to_owned(), (*event).to_owned()),
                ("acme/a".to_owned(), caused.clone()),
                ("acme/z".to_owned(), caused),
            ]
        })
        .collect();
    let first = run();
    assert_eq!(first.0, expected);
    assert_eq!(run(), first, "the same requests run the same");
}

#[test]
fn plugins_that_listen_to_each_other_do_not_loop() {
    let both = |id, other| {
        let tables = format!("[emits.x]\n[listens.\"{other}:x\"]\n");
        (id, tables)
    };
    let tables = [both("acme/a", "acme/b"), both("acme/b", "acme/a")];
    let plugins = [&tables[0], &tables[1]].map(|(id, tables)| Plugin {
        id,
        events: RESOLVED,
        tables,
        granted: &ALL,
    });
    let event: &[&str] = &[r#"{"event":"x","data":{}}"#];
    let bus = bus(&plugins, emitting(&[("acme/a", event), ("acme/b", event)]));
    request(&bus);
    assert_eq!(
        ran(bus.sandbox(), &plugins),
        pairs(&[
            ("acme/a", "content.resolved"),
            ("acme/b", "content.resolved"),
            ("acme/b", "content.resolved > acme/a:x"),
            ("acme/a", "content.resolved > acme/b:x"),
        ])
    );
    let call = ("call", "plugin-events.emit");
    let refused = counted(bus.metrics(), "whisper.extension.out_of_phase", call);
    assert_eq!(refused, 2.0);
}

#[test]
fn nothing_is_emitted_at_the_start() {
    let start = Call::start(&InvocationLimits::STANDARD);
    assert!(!start.allows(HostCall::EventsEmit));
}

#[test]
fn the_fingerprint_changes_with_what_is_listened_to() {
    let shop = shop("acme/shop", RESOLVED);
    let with = load(&[counter("acme/count"), shop]);
    let without = load(&[
        Plugin {
            tables: "[listens.\"acme/shop:viewed\"]\n",
            ..counter("acme/count")
        },
        shop,
    ]);
    assert_ne!(with.fingerprint(), without.fingerprint());
    assert!(subscriptions(&with).text().contains("acme/shop:viewed"));
}

/// The work and time that every call of `id` was given.
fn given(sandbox: &FakeSandbox, id: &str) -> Vec<(u64, Duration)> {
    let runs = sandbox.runs();
    let calls = sandbox.calls();
    let those = runs.iter().zip(&calls);
    those
        .filter(|((ran, _), _)| *ran == module(id))
        .map(|(_, call)| (call.work, call.time))
        .collect()
}

/// An ending after so much work.
fn after(work: u64) -> Invocation {
    Invocation {
        work,
        ..Invocation::ended(Ending::Completed)
    }
}

#[test]
fn what_an_event_causes_gets_equal_parts_of_what_the_emitter_left() {
    let watching = Plugin {
        events: RESOLVED,
        ..counter("acme/z")
    };
    let plugins = [counter("acme/a"), shop("acme/shop", RESOLVED), watching];
    let share = RequestBudget::STANDARD.share(2, &InvocationLimits::STANDARD);
    let sandbox = emitting(&[("acme/shop", &[&viewed(1), &viewed(2)])]);
    let sandbox = sandbox.running(&module("acme/shop"), [after(share.0 - 4_000_000)]);
    let bus = bus(&plugins, sandbox);
    request(&bus);
    assert_eq!(given(bus.sandbox(), "acme/shop"), [share]);
    let [own, first, second] = given(bus.sandbox(), "acme/z")[..] else {
        panic!("an event of its own and two of the shop");
    };
    assert_eq!(own, share, "every other handler keeps its share");
    assert_eq!([first.0, second.0], [1_000_000; 2]);
    assert!(first.1 <= share.1 / 4 && first == second, "{first:?}");
    assert_eq!(given(bus.sandbox(), "acme/a"), [first, first]);
}

#[test]
fn no_call_is_made_when_the_parts_would_be_too_small() {
    let plugins = [
        counter("acme/a"),
        counter("acme/b"),
        shop("acme/shop", RESOLVED),
    ];
    let share = RequestBudget::STANDARD.share(1, &InvocationLimits::STANDARD);
    let least = RequestBudget::LEAST_PART.0;
    for (left, calls) in [(2 * least, 2), (2 * least - 1, 0)] {
        let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
        let sandbox = sandbox.running(&module("acme/shop"), [after(share.0 - left)]);
        let bus = bus(&plugins, sandbox);
        for _ in 0..6 {
            request(&bus);
        }
        assert_eq!(told(&bus).len(), 6 * calls);
        let of = |outcome| counted(bus.metrics(), HANDLED, ("outcome", outcome));
        let without = f64::from(6 * (2 - u8::try_from(calls).unwrap()));
        assert_eq!((of("too-little"), of("failed")), (without, 0.0));
        assert_eq!(of("quarantined"), 0.0);
        let sent = counted(bus.metrics(), EMITTED, ("outcome", "sent"));
        assert_eq!(sent > 0.0, calls > 0);
    }
}

/// A developer is shown who was not told, and that no time went into it.
#[test]
fn calls_that_are_not_made_are_shown_in_development_mode() {
    let plugins = [counter("acme/a"), shop("acme/shop", RESOLVED)];
    let share = RequestBudget::STANDARD.share(1, &InvocationLimits::STANDARD);
    let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
    let sandbox = sandbox.running(&module("acme/shop"), [after(share.0)]);
    let judging = proposing("https://example.com/", None).unwrap();
    let mode = Mode::Development { dry_run: false };
    let bus = judging_bus(&plugins, sandbox, Proposing { mode, ..judging });
    let (_, _, trace) = visit(&bus, "<p></p>");
    assert_eq!(
        header(&trace, "x-whisper-handlers").as_deref(),
        Some("acme/shop content.resolved completed acme/a acme/shop:viewed too-little")
    );
}

/// A sandbox in which the shop uses this part of its processor time, and each takes twice as long by the clock.
struct Slow(FakeSandbox, f64);

impl Sandbox for Slow {
    type Module = Vec<u8>;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        self.0.prepare(module)
    }

    fn run(
        &self,
        ran: &Self::Module,
        call: &Call,
        access: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation {
        let shop = *ran == module("acme/shop");
        let gave = self.0.run(ran, call, access, surroundings);
        let spent = Spent {
            processor: call.time.mul_f64(if shop { self.1 } else { 0.0 }),
            clock: call.time * 2,
        };
        Invocation { spent, ..gave }
    }
}

#[test]
fn time_that_the_emitter_took_is_not_left_for_its_events() {
    let plugins = [counter("acme/a"), shop("acme/shop", RESOLVED)];
    // Only the time that it used is gone, and not that in which the computer did something else.
    for (used, runs, expected) in [(1.0, 1, 1.0), (0.5, 2, 0.0)] {
        let sandbox = emitting(&[("acme/shop", &[&viewed(1)])]);
        let bus = bus(&plugins, Slow(sandbox, used));
        request(&bus);
        assert_eq!(ran(&bus.sandbox().0, &plugins).len(), runs);
        let too_little = counted(bus.metrics(), HANDLED, ("outcome", "too-little"));
        assert_eq!(too_little, expected);
    }
}

#[test]
fn a_subscriber_that_used_up_its_part_is_not_held_responsible() {
    let plugins = [
        counter("acme/a"),
        counter("acme/b"),
        shop("acme/shop", RESOLVED),
    ];
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    for ending in [Ending::OutOfWork, Ending::OutOfTime] {
        let sandbox = emitting(&[("acme/shop", &[&viewed(1)])])
            .running(&module("acme/a"), [Invocation::ended(ending)])
            .running(&module("acme/b"), [Invocation::ended(fault.clone())]);
        let bus = bus(&plugins, sandbox);
        for _ in 0..8 {
            request(&bus);
        }
        let of = |outcome| counted(bus.metrics(), HANDLED, ("outcome", outcome));
        assert_eq!(
            (of("used-up"), of("failed"), of("quarantined")),
            (8.0, 5.0, 3.0)
        );
        // The emitter is not either.
        assert_eq!(of("completed"), 8.0);
    }
}

#[test]
fn using_up_its_part_neither_ends_nor_extends_a_quarantine() {
    let found = load(&[counter("acme/a"), shop("acme/shop", RESOLVED)]);
    let one = &found.loaded[0];
    assert_eq!(one.id(), &extension("acme/a"));
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let mut endings = vec![Invocation::ended(fault); 5];
    endings.push(Invocation::ended(Ending::OutOfWork));
    endings.push(Invocation::ended(Ending::Completed));
    let sandbox = FakeSandbox::default().running(&module("acme/a"), endings);
    let (states, metrics) = (FakeExtensionStates::default(), FakeMetrics::default());
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &states,
        metrics: &metrics,
    };
    let declared = &found.loaded[1].package.manifest().emits;
    let emission = Emission::parse(viewed(1).as_bytes(), declared).unwrap();
    let event = subscriptions(&found);
    let name = one.package.manifest().listens.keys().next().unwrap();
    let shape = &event.subscribers(name)[0].shape;
    let event = emission.for_subscriber(name.emitter(), shape);
    let call = Call::plugin_event(
        event,
        EventName::ContentResolved,
        200_000,
        Duration::from_millis(1),
    );
    let run = |seconds| invoke(&ports, one, &call, Duration::from_secs(seconds));
    for _ in 0..5 {
        assert!(matches!(run(1), Invoked::Failed(_)));
    }
    let Invoked::Quarantined { until } = run(1) else {
        panic!("it failed five times");
    };
    let later = until.as_secs() + 1;
    assert_eq!(run(later), Invoked::Failed(Ending::UsedUp));
    // As one that found no free place, it is tried again with the next event.
    assert_eq!(run(later + 1), Invoked::Completed);
    let changes = |change| {
        counted(
            &metrics,
            "whisper.extension.quarantines",
            ("change", change),
        )
    };
    assert_eq!(["began", "extended", "ended"].map(changes), [1.0, 0.0, 1.0]);
}

#[test]
fn without_the_grant_nothing_is_emitted() {
    let silent = Plugin {
        granted: &[Capability::ObserveRequests],
        ..shop("acme/shop", RESOLVED)
    };
    let plugins = [counter("acme/a"), silent];
    let bus = bus(&plugins, emitting(&[("acme/shop", &[&viewed(1)])]));
    request(&bus);
    assert_eq!(told(&bus).len(), 0);
    let denied = ("capability", "emit-events");
    assert_eq!(
        counted(bus.metrics(), "whisper.extension.denials", denied),
        1.0
    );
}
