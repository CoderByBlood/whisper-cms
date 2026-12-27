//! Endpoints on the event bus: which are registered, what a handler is given and in what order, what
//! becomes of its answer, and the secrets of proofs (specs/027-plugin-endpoints US1 to US3, US6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::time::Duration;

use application::extensions::outbound::{HandlerPlace, NoPlace, ServiceCaller};
use application::extensions::{
    AnswerFacts, During, EndpointAsked, EndpointOutcome, Invocation, Keys, Need, NoReading,
    Occurrence, Registered, Reply, RequestFacts, RequestPhases, SecretProblem, SentFacts, Spent,
    endpoint_table, take_secrets,
};
use application::proposals::{Made, Mode, Proposing};
use application::secrets::SecretsError;
use domain::configuration::BaseAddress;
use domain::endpoint::{EndpointAnswer, EndpointTable, Found, Lookup};
use domain::extension::{Capability, Ending, HostCall, InvocationLimits, Phase};
use domain::proof::Proven;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use testkit::fakes::{FakeSandbox, proposing};

use crate::proposal_trace::header;
use crate::support::packages::{extension, module};
use crate::support::telling::{
    ALL, Bus, Plugin, bus, counted, counter, judging_bus, load, ran, viewed,
};

/// A shop that is told of a payment, and that emits `viewed`.
const SHOP: Plugin<'_> = Plugin {
    id: "acme/shop",
    events: &[],
    tables: "[endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
             headers = [\"X-Kind\"]\n[endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\
             [emits.viewed]\nvalues = { product = \"text\", price = \"number\", note = \"text?\" }\n",
    granted: &ALL,
};

const PAID: &str = "/_whisper/plugins/acme/shop/orders/17/paid";

/// What the handler of an endpoint gave with this head and content.
pub fn replied(head: &str, content: &[u8]) -> Invocation {
    Invocation {
        reply: Some(Reply {
            head: head.as_bytes().to_vec(),
            content: content.to_vec(),
        }),
        ..Invocation::ended(Ending::Completed)
    }
}

/// `bus`, which asks its endpoints in `sandbox`.
pub fn serving(bus: Bus, sandbox: FakeSandbox) -> Bus {
    let table = endpoint_table(bus.extensions());
    bus.with_endpoints(sandbox, Registered::new(table, Keys::default()))
}

fn asking() -> RequestFacts {
    let header = |name: &str, value: &[u8]| (name.to_owned(), value.to_vec());
    RequestFacts {
        method: "POST".to_owned(),
        path: PAID.to_owned(),
        query: Some("q=private".to_owned()),
        headers: vec![
            header("x-kind", b"card"),
            header("cookie", b"session"),
            header("x-other", b"other"),
        ],
    }
}

fn found<'a>(table: &'a EndpointTable, path: &str, method: &str) -> Found<'a> {
    let Lookup::Found(found) = table.find(path, method) else {
        return found(table, PAID, "POST");
    };
    found
}

/// The request to `bus` whose message is `message`.
fn asked<V: ServiceCaller>(bus: &Bus<FakeSandbox, V>, message: &[u8]) -> EndpointAsked {
    let found = found(bus.endpoints().table(), PAID, "POST");
    let message = Proven::needless(found.endpoint, message.to_vec()).unwrap();
    EndpointAsked::new(&found, &asking(), Timestamp::UNIX_EPOCH, message)
}

/// All phases of a request to the endpoint of the shop, what became of it, and what a developer is
/// shown.
pub fn call<V: ServiceCaller>(
    bus: &Bus<FakeSandbox, V>,
) -> (EndpointOutcome, Vec<(&'static str, String)>) {
    call_at(bus, &mut NoPlace)
}

/// The same for a handler that has `place`.
pub fn call_at<V: ServiceCaller>(
    bus: &Bus<FakeSandbox, V>,
    place: &mut impl HandlerPlace,
) -> (EndpointOutcome, Vec<(&'static str, String)>) {
    let observed = bus.observe(None, || {
        let request = RequestFacts {
            query: None,
            ..asking()
        };
        (request, None)
    });
    let (proposed, _) = bus.propose(observed, &NoReading);
    let facts = |outcome: &EndpointOutcome| AnswerFacts {
        status: match outcome {
            EndpointOutcome::Answered(answer) => answer.status(),
            EndpointOutcome::Failed { .. } => 500,
            _ => 503,
        },
        headers: vec![],
    };
    let asked = asked(bus, b"\0 a message");
    let (answered, outcome) = bus.endpoint(
        proposed,
        asked,
        place,
        (|outcome| outcome, facts),
        &NoReading,
    );
    let (applied, trace) = bus.apply(answered, Made::Endpoint);
    let sent = SentFacts {
        status: 200,
        bytes: 0,
        complete: true,
        time: Duration::ZERO,
    };
    bus.finalize(applied, sent);
    (outcome, trace)
}

/// A sandbox in which the shop answers `replies`, one after the other.
fn replying(replies: impl IntoIterator<Item = Invocation>) -> FakeSandbox {
    FakeSandbox::default().running(&module("acme/shop"), replies)
}

fn reason(outcome: &EndpointOutcome) -> &str {
    match outcome {
        EndpointOutcome::Failed { reason } => reason,
        _ => "",
    }
}

#[test]
fn only_the_endpoints_of_plugins_with_the_grant_are_registered() {
    let denied = Plugin {
        id: "acme/denied",
        granted: &[],
        ..SHOP
    };
    let with = load(&[SHOP, denied, counter("acme/count")]);
    let plugins = endpoint_table(&with);
    let plugins: Vec<_> = plugins.plugins().keys().cloned().collect();
    assert_eq!(plugins, [extension("acme/shop")]);
    // FR-005: another table is another server, though its packages are the same.
    let without = load(&[Plugin {
        granted: &[],
        ..SHOP
    }]);
    assert!(endpoint_table(&without).is_empty());
    assert_ne!(load(&[SHOP]).fingerprint(), without.fingerprint());
}

#[test]
fn the_handler_gets_the_request_and_the_message_and_only_the_headers_it_declares() {
    let bus = serving(
        bus(&[SHOP], FakeSandbox::default()),
        replying([replied(r#"{"status":201}"#, b"")]),
    );
    let (outcome, trace) = call(&bus);
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let expected = EndpointAnswer::parse(br#"{"status":201}"#, vec![], &base).unwrap();
    assert_eq!(outcome, EndpointOutcome::Answered(expected));
    assert_eq!(trace, []);
    let sandbox = bus.endpoint_sandbox().unwrap();
    assert_eq!(sandbox.messages(), [b"\0 a message"]);
    let calls = sandbox.calls();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    let endpoint = call.endpoint.as_ref().unwrap();
    assert_eq!(endpoint.number, 1, "in the order of the names");
    assert_eq!(
        endpoint.request,
        r#"{"endpoint":"paid","headers":{"x-kind":"card"},"message":11,"method":"POST","moment":"1970-01-01T00:00:00Z","path":"/_whisper/plugins/acme/shop/orders/17/paid","query":{"q":["private"]},"segments":{"number":"17"}}"#
    );
    let asked = asked(&bus, b"m");
    assert_eq!(asked.plugin(), &extension("acme/shop"));
    assert_eq!((asked.call().number, asked.message()), (1, &b"m"[..]));
    // Its budget is that of one invocation, whoever else handles something (R7).
    let limits = InvocationLimits::STANDARD;
    assert_eq!((call.work, call.time), (limits.work, limits.time));
}

/// FR-020, FR-021, and research R7.
#[test]
fn events_come_around_the_handler_without_the_query_and_what_it_emits_before_the_answer() {
    let watcher = Plugin {
        id: "beta/watch",
        events: &[
            "request.received",
            "content.resolved",
            "response.answering",
            "response.sent",
        ],
        ..counter("beta/watch")
    };
    let plugins = [SHOP, watcher];
    let shop = module("acme/shop");
    let sandbox = replying([replied("{}", b"")]).emitting(&shop, &[&viewed(5)]);
    let bus = serving(bus(&plugins, FakeSandbox::default()), sandbox);
    call(&bus);
    let told: Vec<_> = ran(bus.sandbox(), &plugins)
        .into_iter()
        .map(|(plugin, event)| format!("{plugin} {event}"))
        .collect();
    assert_eq!(
        told,
        [
            "beta/watch request.received",
            "beta/watch endpoint > acme/shop:viewed",
            "beta/watch response.answering",
            "beta/watch response.sent",
        ]
    );
    let calls = bus.sandbox().calls();
    let Some(Occurrence::Host(event)) = &calls[0].event else {
        panic!("an event of WhisperCMS");
    };
    assert!(event.data().contains(PAID), "{}", event.data());
    assert!(event.data().contains(r#""query":null"#), "{}", event.data());
    let answering = format!("{:?}", calls[2].event);
    assert!(answering.contains("200"), "{answering}");
    assert_eq!(bus.endpoint_sandbox().unwrap().calls().len(), 1);
}

#[test]
fn only_plugins_that_may_observe_requests_hear_what_an_endpoint_emits() {
    let deaf = Plugin {
        granted: &[Capability::EmitEvents],
        ..counter("acme/deaf")
    };
    let plugins = [SHOP, deaf];
    let shop = module("acme/shop");
    let sandbox = replying([replied("{}", b"")]).emitting(&shop, &[&viewed(5)]);
    let bus = serving(bus(&plugins, FakeSandbox::default()), sandbox);
    call(&bus);
    assert_eq!(ran(bus.sandbox(), &plugins), []);
    let unheard = ("outcome", "unheard");
    assert_eq!(
        counted(bus.metrics(), "whisper.events.emitted", unheard),
        1.0
    );
}

/// US6: those who are told share what the handler left, as those of every other event do.
#[test]
fn what_an_endpoint_causes_gets_equal_parts_of_what_its_handler_left() {
    let plugins = [counter("acme/a"), counter("acme/b"), SHOP];
    let shop = module("acme/shop");
    let whole = InvocationLimits::STANDARD.work;
    let gave = Invocation {
        work: whole - 4_000_000,
        ..replied("{}", b"")
    };
    let sandbox = replying([gave]).emitting(&shop, &[&viewed(1), &viewed(2)]);
    let bus = serving(bus(&plugins, FakeSandbox::default()), sandbox);
    call(&bus);
    let calls = bus.sandbox().calls();
    let given: Vec<_> = calls.iter().map(|call| call.work).collect();
    assert_eq!(given, [1_000_000; 4]);
}

/// FR-018, US3 scenario 1, and US6 scenario 2.
#[test]
fn a_handler_that_fails_or_answers_badly_is_a_failure_and_nothing_that_it_emitted_is_sent() {
    let fault = Ending::Fault {
        reason: "a trap".to_owned(),
    };
    for (gave, expected) in [
        (Invocation::ended(fault), "a trap"),
        (Invocation::ended(Ending::OutOfWork), "work"),
        (Invocation::ended(Ending::OutOfTime), "time"),
        (Invocation::ended(Ending::Completed), "without an answer"),
        (replied("no", b""), "JSON"),
        (replied(r#"{"type":"text/html"}"#, b"<p>secret"), "type"),
        (
            replied(r#"{"redirect":"https://example.org/secret"}"#, b""),
            "on the site",
        ),
    ] {
        let plugins = [SHOP, counter("beta/count")];
        let shop = module("acme/shop");
        let sandbox = replying([gave]).emitting(&shop, &[&viewed(5)]);
        let bus = serving(bus(&plugins, FakeSandbox::default()), sandbox);
        let (outcome, _) = call(&bus);
        let reason = reason(&outcome);
        assert!(reason.contains(expected), "{expected}: {outcome:?}");
        assert!(reason.contains("`paid` of acme/shop"), "{reason}");
        assert!(!reason.contains("secret"), "{reason}");
        assert_eq!(ran(bus.sandbox(), &plugins), [], "{expected}");
        let discarded = ("outcome", "discarded");
        assert_eq!(
            counted(bus.metrics(), "whisper.events.emitted", discarded),
            1.0
        );
    }
}

/// US3 scenario 2: quarantine is the plugin's, whatever of it failed.
#[test]
fn a_plugin_that_fails_often_is_in_quarantine_with_all_its_handlers() {
    let shop = Plugin {
        events: &["request.received"],
        ..SHOP
    };
    let bad = replied(r#"{"status":99}"#, b"");
    let bus = serving(bus(&[shop], FakeSandbox::default()), replying([bad]));
    let mut failures = 0;
    let retry = loop {
        match call(&bus).0 {
            EndpointOutcome::Quarantined { retry } => break retry,
            _ => failures += 1,
        }
        assert!(failures < 20);
    };
    assert!(failures > 1);
    assert!(
        Duration::ZERO < retry && retry <= Duration::from_mins(1),
        "{retry:?}"
    );
    let calls = bus.sandbox().calls().len();
    call(&bus);
    assert_eq!(
        bus.sandbox().calls().len(),
        calls,
        "nor is it told of requests"
    );
}

#[test]
fn a_handler_without_a_place_did_not_fail() {
    let busy = Invocation::ended(Ending::Busy);
    let bus = serving(bus(&[SHOP], FakeSandbox::default()), replying([busy]));
    for _ in 0..20 {
        assert_eq!(call(&bus).0, EndpointOutcome::Busy);
    }
}

/// A plugin that hears of requests, and has no endpoints.
fn counted_requests() -> Plugin<'static> {
    Plugin {
        id: "acme/a",
        events: &["request.received"],
        tables: "",
        granted: &ALL,
    }
}

#[test]
fn an_endpoint_that_is_not_registered_fails() {
    let asking = serving(bus(&[SHOP], FakeSandbox::default()), FakeSandbox::default());
    let request = asked(&asking, b"");
    let ask = |bus: &Bus| {
        let (proposed, _) = bus.propose(bus.observe(None, || (self::asking(), None)), &NoReading);
        let facts = |_: &_| AnswerFacts {
            status: 500,
            headers: vec![],
        };
        bus.endpoint(
            proposed,
            request.clone(),
            &mut NoPlace,
            (|outcome| outcome, facts),
            &NoReading,
        )
        .1
    };
    let without = bus(&[SHOP], FakeSandbox::default());
    assert!(without.endpoint_sandbox().is_none());
    assert!(reason(&ask(&without)).contains("not registered"));
    let plain = counted_requests();
    let another = serving(
        bus(&[plain], FakeSandbox::default()),
        FakeSandbox::default(),
    );
    assert!(reason(&ask(&another)).contains("not registered"));
}

/// FR-020: proposals are judged as where there is no page, and a developer is shown who ran.
#[test]
fn no_proposal_applies_to_an_endpoint_and_a_developer_sees_the_handlers() {
    let proposer = Plugin {
        id: "beta/add",
        events: &["request.received"],
        tables: "",
        granted: &ALL,
    };
    let add = [
        (
            HostCall::ResponsePropose,
            r#"{"header":["x-robots-tag","noindex"]}"#,
        ),
        (HostCall::ResponsePropose, r#"{"status":404}"#),
    ];
    let events = FakeSandbox::default().proposing(&module("beta/add"), &add);
    let judging = Proposing {
        mode: Mode::Development { dry_run: false },
        ..proposing("https://example.com/", None).unwrap()
    };
    let bus = judging_bus(&[SHOP, proposer], events, judging);
    let bus = serving(bus, replying([replied("{}", b"")]));
    let (outcome, trace) = call(&bus);
    assert!(matches!(outcome, EndpointOutcome::Answered(_)));
    let handlers = header(&trace, "x-whisper-handlers").unwrap();
    assert_eq!(
        handlers,
        "beta/add request.received completed acme/shop endpoint completed"
    );
    let applied = counted(bus.metrics(), "whisper.proposals", ("decision", "applied"));
    assert_eq!(applied, 0.0);
}

/// A shop whose endpoints need proofs, some with the same secret.
const PROVEN: Plugin<'_> = Plugin {
    id: "acme/shop",
    events: &[],
    tables: "[endpoints.a]\nmethod = \"POST\"\npath = \"a\"\n\
             proof = { signature = \"github\", secret = \"signing\" }\n\
             [endpoints.b]\nmethod = \"POST\"\npath = \"b\"\n\
             proof = { signature = \"standard-webhooks\", secret = \"signing\" }\n\
             [endpoints.c]\nmethod = \"GET\"\npath = \"c\"\n\
             proof = { token = \"X-Token\", secret = \"token\" }\n\
             [endpoints.d]\nmethod = \"GET\"\npath = \"d\"\n",
    granted: &ALL,
};

/// FR-032, FR-034, and research R10.
#[test]
fn each_secret_is_read_once_and_what_is_wrong_with_it_is_told() {
    let table = endpoint_table(&load(&[PROVEN]));
    let read = RefCell::new(Vec::new());
    let (keys, warnings) = take_secrets(&table, |name: &SecretName| {
        read.borrow_mut().push(name.to_string());
        if name.as_str().ends_with("signing") {
            Ok(SecretValue::new(b"private words".to_vec()).unwrap())
        } else {
            Err(SecretsError::WrongKey)
        }
    });
    let names = ["plugin.acme.shop.signing", "plugin.acme.shop.token"];
    assert_eq!(read.into_inner(), names);
    let told: Vec<_> = warnings
        .iter()
        .map(|one| {
            let unfit = matches!(one.problem, SecretProblem::Unfit(_));
            (one.endpoint.as_str(), one.secret.as_str(), unfit)
        })
        .collect();
    assert_eq!(told, [("b", names[0], true), ("c", names[1], false)]);
    assert!(
        warnings
            .iter()
            .all(|one| one.plugin == extension("acme/shop"))
    );
    assert!(matches!(
        &warnings[1].problem,
        SecretProblem::Unread(SecretsError::WrongKey)
    ));
    let shown = format!("{keys:?} {warnings:?}");
    assert!(!shown.contains("private"), "a secret is shown");
    let registered = Registered::new(table, keys);
    let need = |name: &str, method: &str| {
        let path = format!("/_whisper/plugins/acme/shop/{name}");
        let found = found(registered.table(), &path, method);
        match registered.need(&found) {
            Need::Nothing => "nothing",
            Need::Proof(_) => "a proof",
            Need::Secret => "a secret",
        }
    };
    let needs = [
        need("a", "POST"),
        need("b", "POST"),
        need("c", "HEAD"),
        need("d", "GET"),
    ];
    assert_eq!(needs, ["a proof", "a secret", "a secret", "nothing"]);
}

#[test]
fn nothing_is_read_when_no_endpoint_needs_a_secret() {
    let table = endpoint_table(&load(&[SHOP]));
    let (_, warnings) = take_secrets(&table, |_| Err(SecretsError::WrongKey));
    assert!(warnings.is_empty());
}

/// What a handler does at an endpoint, it does in a phase of its own and about the request of a visitor.
#[test]
fn the_handler_of_an_endpoint_is_in_a_phase_of_its_own() {
    let during = std::hint::black_box(During::Endpoint);
    assert_eq!(during.phase(), Phase::Endpoint);
    assert!(during.of_a_request());
    // So is that of an outcome, whose call can have come from elsewhere (specs/028).
    for of_a_request in [true, false] {
        let during = std::hint::black_box(During::Outcome { of_a_request });
        assert_eq!(
            (during.phase(), during.as_str()),
            (Phase::Outcome, "outcome")
        );
        assert_eq!(during.of_a_request(), of_a_request);
    }
}

/// specs/022-event-bus-phases FR-014b: an endpoint takes its time by the clock from the same second, but is no
/// handler of the request.
#[test]
fn an_endpoint_shares_the_second_of_its_request() {
    let watcher = Plugin {
        id: "beta/watch",
        events: &["request.received", "response.answering"],
        ..counter("beta/watch")
    };
    let gave = Invocation {
        spent: Spent {
            processor: Duration::ZERO,
            clock: Duration::from_millis(900),
        },
        ..replied("{}", b"")
    };
    let bus = serving(
        bus(&[SHOP, watcher], FakeSandbox::default()),
        replying([gave]),
    );
    call(&bus);
    let second = Duration::from_secs(1);
    assert_eq!(bus.endpoint_sandbox().unwrap().clocks(), [second]);
    assert_eq!(bus.sandbox().clocks(), [second, second / 10]);
    let counted = bus.metrics().recorded();
    assert!(
        !counted
            .iter()
            .any(|one| one.name == "whisper.extension.delays")
    );
}
