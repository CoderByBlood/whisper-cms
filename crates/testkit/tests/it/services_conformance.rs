//! Runs the suites of the ports for calls to services against the fakes, and against implementations that
//! break the contracts, which the suites must reject (specs/028-outbound-network).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Instant;

use application::extensions::outbound::{
    HandlerPlace, NoPlace, NoServices, Ready, ServiceCaller, ServiceKeys, ServiceTable, take_keys,
};
use application::extensions::{Call, NoSurroundings, Sandbox, Surroundings};
use domain::certificate::CertificatePair;
use domain::extension::{Access, Capability, Ending, HostCall, InvocationLimits, Need};
use domain::secrets::SecretValue;
use domain::service::{
    CallFailure, CallRefusal, Service, ServiceAnswer, ServiceGrant, ServiceHost, WrittenKey,
    WrittenService,
};
use testkit::certificates::TestAuthority;
use testkit::conformance::answering::asked;
use testkit::conformance::calling::ended;
use testkit::conformance::{handler_place, service_caller};
use testkit::fakes::{
    Attempted, FakeHandlerPlaces, FakeSandbox, FakeServiceCaller, FakeSurroundings,
};
use testkit::proxy::TestProxy;
use testkit::service::{Answering, TestService};

fn grant(host: &str) -> ServiceGrant {
    ServiceGrant::of(ServiceHost::parse(host).unwrap()).unwrap()
}

fn services() -> service_caller::ServiceSamples {
    service_caller::ServiceSamples {
        echo: grant("echo.example"),
        silent: grant("silent.example"),
        nowhere: grant("nowhere.example"),
        forbidden: grant("forbidden.example"),
    }
}

fn fake() -> FakeServiceCaller {
    FakeServiceCaller::default()
        .giving(
            "silent.example",
            [Err(CallFailure::TimedOut { sent: true })],
        )
        .giving("nowhere.example", [Err(CallFailure::NotFound)])
        .giving("forbidden.example", [Err(CallFailure::NotPermitted)])
}

#[test]
fn the_fake_of_the_caller_honors_the_contract() {
    let fake = fake();
    service_caller::check(&fake, &services()).unwrap();
    let called = fake.called();
    assert_eq!(called.len(), 5);
    assert!(called.iter().all(|one| one.key.is_none()));
}

#[test]
fn a_caller_that_reaches_nobody_or_everybody_is_rejected() {
    let error = service_caller::check(&NoServices, &services()).unwrap_err();
    assert!(error.contains("must get the call"), "{error}");
    let error = service_caller::check(&FakeServiceCaller::default(), &services()).unwrap_err();
    assert!(error.contains("may not be called"), "{error}");
}

/// Never says what came of a call.
struct Mute;

impl ServiceCaller for Mute {
    fn call(&self, _: Ready, _: impl FnOnce(Attempted) + Send + 'static) {}
}

#[test]
fn a_caller_that_says_nothing_is_rejected() {
    let error = service_caller::check(&Mute, &services()).unwrap_err();
    assert!(error.contains("time is over"), "{error}");
}

#[test]
fn the_fake_gives_what_it_was_told_one_after_the_other() {
    let answer = ServiceAnswer::new(503, Vec::new(), Vec::new());
    let fake = FakeServiceCaller::default()
        .giving("a.example", [answer.clone(), Err(CallFailure::BrokenOff)]);
    let none = |_: &_| ServiceKeys::default();
    let results: Vec<_> = (0..3)
        .map(|_| {
            let service = Service::default();
            let head = r#""method":"GET","path":"/""#;
            let ready = service_caller::ready(&grant("a.example"), (&service, none), head, b"");
            let (sender, receiver) = std::sync::mpsc::channel();
            fake.call(ready.unwrap(), move |result| drop(sender.send(result)));
            receiver.recv().unwrap()
        })
        .collect();
    let broken = Err(CallFailure::BrokenOff);
    assert_eq!(results, [answer, broken.clone(), broken]);
}

#[test]
fn the_fake_of_the_places_honors_the_contract() {
    let places = FakeHandlerPlaces::new(1);
    handler_place::check(|| places.take()).unwrap();
}

/// Keeps its place while it waits.
struct Stubborn;

impl HandlerPlace for Stubborn {
    fn without<R>(&mut self, _: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        Some(wait())
    }
}

#[test]
fn a_place_that_is_not_given_back_is_rejected() {
    let free = std::cell::Cell::new(true);
    let error = handler_place::check(|| free.replace(false).then_some(Stubborn)).unwrap_err();
    assert!(error.contains("must be free while it waits"), "{error}");
}

/// A service that wants a key, which is made of `secret`.
fn keyed(secret: &'static [u8]) -> (Service, impl Fn(&ServiceTable) -> ServiceKeys) {
    let key = WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    };
    let written = WrittenService {
        key: Some(key),
        ..WrittenService::default()
    };
    let keys = |table: &ServiceTable| {
        take_keys(table, |_| Ok(SecretValue::new(secret.to_vec()).unwrap())).0
    };
    (Service::read(&written).unwrap(), keys)
}

#[test]
fn the_fake_keeps_the_key_of_a_call() {
    let (service, keys) = keyed(b"open-sesame");
    let grant = grant("a.example");
    let get = r#""method":"GET","path":"/""#;
    let ready = service_caller::ready(&grant, (&service, &keys), get, b"").unwrap();
    let fake = FakeServiceCaller::default();
    fake.call(ready, drop);
    let expected = ("authorization".to_owned(), "Bearer open-sesame".to_owned());
    assert_eq!(fake.called()[0].key, Some(expected));

    // There is no attempt of what is no call, nor of one that is refused.
    let refused = r#""method":"GET","path":"/","headers":[["authorization","mine"]]"#;
    for more in [r#""method":1"#, refused] {
        let ready = service_caller::ready(&grant, (&service, &keys), more, b"");
        assert!(ready.is_none(), "{more}");
    }
}

#[test]
fn a_server_needs_a_certificate_that_fits_its_key() {
    let [one, other] = [(); 2].map(|()| {
        let authority = TestAuthority::new().unwrap();
        authority.valid(&["a.example"]).unwrap()
    });
    let mixed = CertificatePair::new(
        one.chain().to_owned(),
        SecretValue::new(other.key().expose().to_vec()).unwrap(),
    )
    .unwrap();
    assert!(TestService::start([Answering::Echo], Some(&one)).is_some());
    assert!(TestService::start([Answering::Echo], Some(&mixed)).is_none());
    assert!(TestProxy::start(Some(&mixed)).is_none());
}

#[test]
fn the_fake_of_the_surroundings_grants_no_service_unless_told_so() {
    let mut none = FakeSurroundings::default();
    assert_eq!(none.call_service(b"{}", b""), Err(CallRefusal::Service));
    assert_eq!(none.wait_for_service(b"{}", b""), Err(CallRefusal::Service));
    assert_eq!((none.called(), none.waited_for()), (&[][..], &[][..]));
    // Nor do surroundings that say nothing of services, in which nobody has to stop.
    let mut nothing = NoSurroundings;
    assert_eq!(
        nothing.wait_for_service(b"{}", b""),
        Err(CallRefusal::Service)
    );
    assert!(nothing.waited(&mut NoPlace));
    // One that has nothing to tell later leaves what it has.
    let mut told = FakeSurroundings::default().with_outcome("{}", b"old");
    assert!(told.waited(&mut NoPlace));
    assert_eq!((told.outcome(), told.content()), ("{}", &b"old"[..]));
}

/// Takes the calls whose head is not empty, and gives the place back or not.
struct Picky(bool);

impl Surroundings for Picky {
    fn wait_for_service(&mut self, head: &[u8], _: &[u8]) -> Result<(), CallRefusal> {
        let taken = (!head.is_empty()).then_some(());
        taken.ok_or(CallRefusal::Malformed)
    }

    fn waited(&mut self, _: &mut impl HandlerPlace) -> bool {
        self.0
    }
}

#[test]
fn the_fake_of_the_sandbox_waits_as_a_sandbox_does() {
    let calls: [(&[u8], &[u8]); 3] = [(b"", b""), (b"{}", b""), (b"{}", b"")];
    let fake = FakeSandbox::default().waiting(b"shop", &calls);
    let module = fake.prepare(b"shop").unwrap();
    let limits = InvocationLimits::STANDARD;
    let endpoint = Call::endpoint(asked().endpoint.unwrap(), &limits);
    let requests = [(Capability::WaitForServices, Need::Optional)].into();
    let access = |granted: &[Capability]| {
        Access::decide(&requests, &granted.iter().copied().collect()).unwrap()
    };
    let granted = access(&[Capability::WaitForServices]);
    let run = |call: &Call, access: &Access, goes_on| {
        fake.run(&module, call, access, &mut Picky(goes_on))
    };

    let busy = run(&endpoint, &granted, false);
    assert_eq!(busy.ending, Ending::Busy);
    assert_eq!(busy.not_called, [(CallRefusal::Malformed, 1)].into());
    assert_eq!(fake.waited(), [Err(CallRefusal::Malformed)]);
    let done = run(&endpoint, &granted, true);
    assert_eq!(done.ending, Ending::Completed);
    assert_eq!(fake.waited().len(), 4);
    let denied = run(&endpoint, &access(&[]), true);
    assert_eq!(denied.denied, [(Capability::WaitForServices, 3)].into());
    let elsewhere = run(&ended(0), &granted, true);
    assert_eq!(elsewhere.out_of_phase, [(HostCall::ServiceWait, 3)].into());
}
