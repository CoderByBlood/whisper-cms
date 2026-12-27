//! Calls that the handler of an endpoint waits for: how long, how many at one time, and from where
//! (specs/028-outbound-network US5; research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use application::extensions::EndpointOutcome;
use application::extensions::outbound::{
    Due, HandlerPlace, NoPlace, Origin, OutboundLoad, Ready, ServiceCaller, ServiceKeys,
    service_table,
};
use domain::service::{CallFailure, CallRefusal, ServiceAnswer, ServiceCall};
use testkit::fakes::{FakeHandlerPlaces, FakeOutbound, FakeSandbox, FakeServiceCaller};

use crate::endpoints::{call_at, replied, serving};
use crate::support::packages::{extension, module};
use crate::support::telling::{self, ALL, Plugin, bus, counted, load, request};

type Bus<V = FakeServiceCaller> = telling::Bus<FakeSandbox, V>;
type Attempted = Result<ServiceAnswer, CallFailure>;

const HEAD: &[u8] = br#"{"service":"pay.example","method":"POST","path":"/check","note":"17"}"#;
const ENDPOINTS: &str = "[endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
                         [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n";

/// A plugin with endpoints and the service `pay.example`, which it may wait for if `waits`.
fn tables(waits: bool) -> String {
    let wait = if waits { "\nwait = true" } else { "" };
    format!("[services.\"pay.example\"]{wait}\n{ENDPOINTS}")
}

const fn shop<'a>(id: &'a str, tables: &'a str) -> Plugin<'a> {
    Plugin {
        id,
        events: &[],
        tables,
        granted: &ALL,
    }
}

/// A sandbox in which the endpoints of the shop answer 200 after they waited `times`.
fn waiting(times: usize) -> FakeSandbox {
    let module = module("acme/shop");
    let calls = vec![(HEAD, &b"hello"[..]); times];
    FakeSandbox::default()
        .waiting(&module, &calls)
        .running(&module, [replied(r#"{"status":200}"#, b"")])
}

/// A bus whose shop has its endpoints in `sandbox`, and whose calls `services` makes.
fn with<V: ServiceCaller>(waits: bool, sandbox: FakeSandbox, services: V) -> Bus<V> {
    let bus = bus(&[shop("acme/shop", &tables(waits))], FakeSandbox::default());
    let bus = serving(bus, sandbox);
    let outbound = outbound(&service_table(bus.extensions()));
    bus.with_services(Some((FakeSandbox::default(), services, outbound)))
}

fn outbound(table: &application::extensions::outbound::ServiceTable) -> FakeOutbound {
    FakeOutbound::new(table, &ServiceKeys::default())
}

fn waited<V: ServiceCaller>(bus: &Bus<V>) -> Vec<Result<(String, Vec<u8>), CallRefusal>> {
    bus.endpoint_sandbox().unwrap().waited()
}

fn counts<V: ServiceCaller>(bus: &Bus<V>, outcome: &str) -> f64 {
    counted(bus.metrics(), "whisper.service.calls", ("outcome", outcome))
}

const fn answers(outcome: &EndpointOutcome) -> bool {
    matches!(outcome, EndpointOutcome::Answered(_))
}

/// Does `answer` for each call, and keeps the time that each was given.
#[derive(Clone)]
struct Doing<F> {
    answer: F,
    given: Arc<Mutex<Vec<Duration>>>,
}

fn doing<F: Fn(Duration) -> Attempted>(answer: F) -> Doing<F> {
    Doing {
        answer,
        given: Arc::default(),
    }
}

impl<F> ServiceCaller for Doing<F>
where
    F: Fn(Duration) -> Attempted + Send + Sync + 'static,
{
    fn call(&self, ready: Ready, done: impl FnOnce(Attempted) + Send + 'static) {
        assert!(!ready.repeats(), "it is tried once");
        self.given.lock().unwrap().push(ready.time());
        done((self.answer)(ready.time()));
    }
}

/// Scenario 1.
#[test]
fn a_handler_gets_the_answer_in_the_same_invocation_and_has_no_place_meanwhile() {
    let places = FakeHandlerPlaces::new(1);
    let others = places.clone();
    let services = doing(move |_| {
        assert!(others.take().is_some(), "its place is free");
        ServiceAnswer::new(200, Vec::new(), b"paid".to_vec())
    });
    let bus = with(true, waiting(2), services);
    let (outcome, _) = call_at(&bus, &mut places.take().unwrap());
    assert!(answers(&outcome), "{outcome:?}");
    let json = r#"{"content":4,"headers":[],"note":"17","service":"pay.example","status":200}"#;
    let found = Ok((json.to_owned(), b"paid".to_vec()));
    assert_eq!(waited(&bus), [found.clone(), found]);
    assert_eq!(counts(&bus, "answered"), 2.0);
    // Nobody is told of it a second time.
    assert_eq!(bus.work(Instant::now()), None);
    assert_eq!(bus.service_sandbox().unwrap().calls(), []);
    assert!(places.take().is_some());
}

/// Scenario 2.
#[test]
fn a_grant_to_call_is_no_grant_to_wait() {
    let shop_module = module("acme/shop");
    let sandbox = waiting(1).calling(&shop_module, &[(HEAD, b"later")]);
    let services = FakeServiceCaller::default();
    let bus = with(false, sandbox, services.clone());
    assert!(answers(&call_at(&bus, &mut NoPlace).0));
    assert_eq!(waited(&bus), [], "the capability is not granted");
    assert_eq!(services.called(), []);
    assert_eq!(bus.work(Instant::now()), None);
    assert_eq!(services.called().len(), 1);

    // Nor is that for another host, though the plugin has the capability.
    let tables = format!(
        "[services.\"mail.example\"]\n[services.\"pay.example\"]\nwait = true\n{ENDPOINTS}"
    );
    let loaded = load(&[shop("acme/shop", &tables)]);
    let outbound = outbound(&service_table(&loaded));
    let id = extension("acme/shop");
    let other = String::from_utf8_lossy(HEAD).replace("pay.example", "other.example");
    let other = ServiceCall::parse(other.as_bytes(), Vec::new()).unwrap();
    let refused = outbound.wait(&id, other, Instant::now()).err();
    assert_eq!(refused, Some(CallRefusal::Service));
}

#[test]
fn a_host_that_is_not_granted_for_waiting_is_refused() {
    let tables = tables(false);
    let loaded = load(&[shop("acme/shop", &tables)]);
    let outbound = outbound(&service_table(&loaded));
    let id = extension("acme/shop");
    let refused = outbound.wait(&id, check(), Instant::now());
    assert_eq!(refused.err(), Some(CallRefusal::Service));
}

/// Scenario 3, and SC-005: services get 2.5 seconds of a request, however many calls it waits for.
#[test]
fn a_handler_is_told_that_its_time_for_waiting_is_used_up() {
    let services = doing(|time| {
        thread::sleep(time);
        Err(CallFailure::TimedOut { sent: true })
    });
    let given = Arc::clone(&services.given);
    let bus = with(true, waiting(3), services);
    let began = Instant::now();
    let (outcome, _) = call_at(&bus, &mut NoPlace);
    assert!(answers(&outcome), "it can still answer: {outcome:?}");
    assert!(began.elapsed() >= Duration::from_millis(2_500));
    let waited = waited(&bus);
    let (json, _) = waited[0].as_ref().unwrap();
    assert!(json.contains(r#""failure":"timed-out""#), "{json}");
    assert_eq!(
        waited[1..],
        [Err(CallRefusal::Time), Err(CallRefusal::Time)]
    );
    assert_eq!(*given.lock().unwrap(), [Duration::from_millis(2_500)]);
    assert_eq!(counts(&bus, "refused"), 2.0);
}

#[test]
fn what_was_waited_for_is_taken_from_the_time_of_the_next_wait() {
    let services = doing(|_| {
        thread::sleep(Duration::from_millis(200));
        ServiceAnswer::new(200, Vec::new(), Vec::new())
    });
    let given = Arc::clone(&services.given);
    let bus = with(true, waiting(2), services);
    let _ = call_at(&bus, &mut NoPlace);
    let given = given.lock().unwrap().clone();
    assert_eq!(given[0], Duration::from_millis(2_500));
    assert!(given[1] <= Duration::from_millis(2_300), "{given:?}");
}

/// A caller that says nothing at all does not keep the handler.
#[test]
fn a_call_that_is_dropped_counts_as_timed_out() {
    #[derive(Clone)]
    struct Dropping;
    impl ServiceCaller for Dropping {
        fn call(&self, _: Ready, _: impl FnOnce(Attempted) + Send + 'static) {}
    }
    let bus = with(true, waiting(1), Dropping);
    assert!(answers(&call_at(&bus, &mut NoPlace).0));
    assert_eq!(counts(&bus, "timed-out"), 1.0);
}

/// Spec Changes 3.
#[test]
fn a_handler_without_a_place_in_time_ends_as_busy_and_did_not_fail() {
    /// Whether the place is lost.
    struct Place(bool);
    impl HandlerPlace for Place {
        fn without<R>(&mut self, _: Instant, wait: impl FnOnce() -> R) -> Option<R> {
            let waited = wait();
            (!self.0).then_some(waited)
        }
    }
    let bus = with(true, waiting(1), FakeServiceCaller::default());
    for _ in 0..20 {
        assert_eq!(call_at(&bus, &mut Place(true)).0, EndpointOutcome::Busy);
    }
    assert!(answers(&call_at(&bus, &mut Place(false)).0));
    assert_eq!(counts(&bus, "dropped"), 20.0);
}

/// Scenario 5. The other phases are in the suite of the sandbox.
#[test]
fn a_handler_of_an_event_cannot_wait() {
    for event in ["request.received", "response.answering", "response.sent"] {
        let events = [event];
        let plugin = Plugin {
            events: &events,
            ..shop("acme/shop", "[services.\"pay.example\"]\nwait = true\n")
        };
        let services = FakeServiceCaller::default();
        let bus = bus(&[plugin], waiting(1));
        let outbound = outbound(&service_table(bus.extensions()));
        let outcomes = FakeSandbox::default();
        let bus = bus.with_services(Some((outcomes, services.clone(), outbound)));
        request(&bus);
        assert_eq!(bus.sandbox().calls().len(), 1, "{event}");
        assert_eq!(
            (bus.sandbox().waited(), services.called()),
            (vec![], vec![])
        );
        let denials = bus.metrics().recorded();
        let denied = denials.iter().any(|one| {
            let labels = format!("{:?}", one.labels);
            one.name == "whisper.extension.out_of_phase" && labels.contains("wait")
        });
        assert!(denied, "{denials:?}");
    }
}

fn check() -> ServiceCall {
    ServiceCall::parse(HEAD, b"hello".to_vec()).unwrap()
}

/// So many plugins, `acme/p0` and so on, that may each wait for the service.
fn plugins(count: usize) -> FakeOutbound {
    let ids: Vec<_> = (0..count).map(|at| format!("acme/p{at}")).collect();
    let tables = tables(true);
    let plugins: Vec<_> = ids.iter().map(|id| shop(id, &tables)).collect();
    outbound(&service_table(&load(&plugins)))
}

/// FR-016.
#[test]
fn two_handlers_of_a_plugin_and_eight_of_all_wait_at_one_time() {
    let (outbound, now) = (plugins(5), Instant::now());
    let ids: Vec<_> = (0..5).map(|at| extension(&format!("acme/p{at}"))).collect();
    let wait = |at: usize| outbound.wait(&ids[at], check(), now);
    let mut waits: Vec<_> = [0, 0].into_iter().map(|at| wait(at).unwrap()).collect();
    assert_eq!(
        wait(0).err(),
        Some(CallRefusal::Room),
        "a third of a plugin"
    );
    waits.extend([1, 1, 2, 2, 3, 3].map(|at| wait(at).unwrap()));
    assert_eq!(wait(4).err(), Some(CallRefusal::Room), "a ninth of all");
    waits.pop();
    let ninth = wait(4).unwrap();
    assert_eq!(wait(3).err(), Some(CallRefusal::Room));
    drop((waits, ninth));
    assert_eq!(outbound.load(), OutboundLoad::default(), "nothing is kept");
}

#[test]
fn waits_count_as_calls_of_the_minute() {
    let (outbound, now) = (plugins(1), Instant::now());
    let id = extension("acme/p0");
    for _ in 0..120 {
        drop(outbound.wait(&id, check(), now).unwrap());
    }
    let refused = outbound.wait(&id, check(), now);
    assert_eq!(refused.err(), Some(CallRefusal::Minute));
    let refused = outbound.reserve(&id, Origin::first(true), 0, check(), now);
    assert_eq!(refused.err(), Some(CallRefusal::Minute));
    let later = now + Duration::from_secs(61);
    assert!(outbound.wait(&id, check(), later).is_ok());
}

/// It is tried once, though it could be repeated, and a service that fails is paused as for any call.
#[test]
fn a_wait_is_not_repeated_and_goes_by_the_pauses() {
    let outbound = plugins(1);
    let id = extension("acme/p0");
    let services =
        FakeServiceCaller::default().giving("pay.example", [Err(CallFailure::NoConnection)]);
    let more = String::from_utf8_lossy(HEAD).replace("\"note\"", "\"repeat\":true,\"note\"");
    let wait = || {
        let call = ServiceCall::parse(more.as_bytes(), Vec::new()).unwrap();
        let waited = outbound.wait(&id, call, Instant::now()).unwrap();
        let outcome = waited.outcome(&services, Duration::from_secs(1));
        outcome.result().err().map(CallFailure::as_str)
    };
    for tried in 1..=5 {
        assert_eq!(wait(), Some("no-connection"));
        assert_eq!(services.called().len(), tried);
    }
    assert_eq!(wait(), Some("paused"));
    assert_eq!(services.called().len(), 5);
    let due = outbound.due(Instant::now());
    assert!(matches!(due, Due::Turned(_)), "the log says so: {due:?}");
}

#[test]
fn nothing_waits_once_the_server_stops_or_without_the_key() {
    let outbound = plugins(1);
    let id = extension("acme/p0");
    outbound.stop();
    let refused = outbound.wait(&id, check(), Instant::now());
    assert_eq!(refused.err(), Some(CallRefusal::Room));

    let tables = "[services.\"pay.example\"]\nwait = true\nkey = { bearer = \"pay\" }\n";
    let table = service_table(&load(&[shop("acme/shop", tables)]));
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let services = FakeServiceCaller::default();
    let id = extension("acme/shop");
    let waited = outbound.wait(&id, check(), Instant::now()).unwrap();
    let outcome = waited.outcome(&services, Duration::from_secs(1));
    assert_eq!(outcome.result().err(), Some(CallFailure::NoKey));
    assert_eq!(services.called(), []);
}

/// What is no call is not waited for, nor is any where the server calls nobody.
#[test]
fn a_handler_is_told_why_it_does_not_wait() {
    let garbled = FakeSandbox::default()
        .waiting(&module("acme/shop"), &[(b"{", b"")])
        .running(&module("acme/shop"), [replied(r#"{"status":200}"#, b"")]);
    let bus = with(true, garbled, FakeServiceCaller::default());
    assert!(answers(&call_at(&bus, &mut NoPlace).0));
    assert_eq!(waited(&bus), [Err(CallRefusal::Malformed)]);

    let bus = telling::bus(&[shop("acme/shop", &tables(true))], FakeSandbox::default());
    let bus: Bus = serving(bus, waiting(1)).with_services(None);
    assert!(answers(&call_at(&bus, &mut NoPlace).0));
    assert_eq!(waited(&bus), [Err(CallRefusal::Service)]);
}
