//! The services of a plugin in its tests: checked as on a server, and answered as the test says
//! (specs/028-outbound-network contracts/test-file.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use application::extensions::{Invocation, LineLevel, LogLine, StepReport};
use domain::extension::trial::{
    EndpointSent, Expectation, Inputs, Level, Line, MadeUpAnswer, MadeUpSecret, Outcome, Sent,
    Step, Trial,
};
use domain::extension::{Capability, Ending, EventName, HostCall, Need};
use domain::proof::SecretLabel;
use domain::service::{CallFailure, CallRefusal, ServiceAnswer, ServiceHost};
use testkit::fakes::FakeSandbox;
use testkit::packages::Package;

use crate::extension_trial::Bench;
use crate::support::packages::module;

const MAIL: &str = "api.mail.example";
const PAY: &str = "pay.example:8443";

/// A plugin that is told of requests and of the end of an answer, answers at an endpoint, and calls a
/// service with a key and one that it may wait for.
fn caller() -> Package {
    Package::plugin("acme/caller", "1.0.0")
        .subscribing(&["request.received", "response.answering"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::ServeEndpoints, Need::Optional)
        .requesting(Capability::CallServices, Need::Optional)
        .requesting(Capability::WaitForServices, Need::Optional)
        .stating(&format!(
            "[endpoints.paid]\nmethod = \"GET\"\npath = \"paid\"\n\
             [services.\"{MAIL}\"]\nkey = {{ bearer = \"mail\" }}\n\
             [services.\"{PAY}\"]\nwait = true\n"
        ))
        .with("module.wasm", &module("caller"))
}

fn head(service: &str, path: &str) -> String {
    format!(r#"{{"service":"{service}","method":"GET","path":"{path}"}}"#)
}

fn answer(host: &str, gives: Result<&str, CallFailure>) -> MadeUpAnswer {
    let content = gives.map(|content| content.as_bytes().to_vec());
    MadeUpAnswer {
        host: ServiceHost::parse(host).unwrap(),
        method: None,
        path: None,
        headers: BTreeMap::new(),
        message: None,
        note: None,
        gives: content.and_then(|content| ServiceAnswer::new(200, Vec::new(), content)),
    }
}

fn requested() -> Sent {
    Sent::Event(Inputs::defaults(EventName::RequestReceived))
}

fn asked() -> Sent {
    Sent::Endpoint(EndpointSent {
        address: "/paid".to_owned(),
        method: "GET".to_owned(),
        headers: BTreeMap::new(),
        message: Vec::new(),
        signed: None,
    })
}

/// What comes of `sent` while services do what `services` say, with everything granted but `without`.
fn ran(
    sandbox: FakeSandbox,
    without: &[Capability],
    sent: Sent,
    services: Vec<MadeUpAnswer>,
) -> (Bench, StepReport) {
    let bench = Bench::new(&caller(), sandbox);
    let all = [
        Capability::Log,
        Capability::ObserveRequests,
        Capability::ServeEndpoints,
        Capability::CallServices,
        Capability::WaitForServices,
    ];
    let label = SecretLabel::new("mail").unwrap();
    let secret = MadeUpSecret::new("made-up-key").unwrap();
    let granted = all.into_iter().filter(|one| !without.contains(one));
    let trial = Trial {
        name: "calls".to_owned(),
        moment: "2026-12-24T10:00:00Z".parse().ok(),
        secrets: [(label, secret)].into(),
        grants: Some(granted.collect()),
        steps: vec![Step {
            shows: None,
            sent,
            services,
            expect: Expectation::default(),
        }],
        ..Trial::default()
    };
    let report = bench.run(vec![trial]).remove(0).steps.pop().unwrap();
    (bench, report)
}

/// The service, whether it was waited for, and the outcome of each call.
fn calls(report: &StepReport) -> Vec<(&str, bool, &str)> {
    let calls = report.result.calls.iter();
    calls
        .map(|one| (one.call.service().as_str(), one.waited, one.outcome))
        .collect()
}

#[test]
fn a_call_follows_the_step_and_its_outcome_may_cause_five_in_all() {
    let head = head(PAY, "/a");
    let sandbox =
        FakeSandbox::default().calling(&module("caller"), &[(head.as_bytes(), b""), (b"{}", b"")]);
    let answers = vec![answer(PAY, Ok("yes")); 5];
    let (bench, report) = ran(sandbox, &[], requested(), answers);
    assert_eq!(calls(&report), [(PAY, false, "answered"); 5]);
    assert_eq!(
        report.result.refused_calls,
        [(CallRefusal::Malformed, 6), (CallRefusal::Chain, 1)].into()
    );
    assert_eq!(report.differences, []);
    let told: Vec<_> = bench
        .sandbox
        .calls()
        .into_iter()
        .filter_map(|call| call.outcome)
        .map(|told| told.number)
        .collect();
    assert_eq!(told, [1; 5], "the number of the service in the manifest");
}

#[test]
fn a_call_without_an_answer_and_an_answer_without_a_call_fail_the_test() {
    let head = head(PAY, "/a");
    let calling =
        |head: &str| FakeSandbox::default().calling(&module("caller"), &[(head.as_bytes(), b"")]);
    let (_, report) = ran(
        calling(&head),
        &[],
        requested(),
        vec![answer(PAY, Ok("yes")); 4],
    );
    assert_eq!(calls(&report)[4], (PAY, false, "no-connection"));
    let shown: Vec<_> = report.differences.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "services: expected an entry for each call, found `GET pay.example:8443/a`, which has none"
        ]
    );
    let (_, report) = ran(
        FakeSandbox::default(),
        &[],
        requested(),
        vec![answer(PAY, Ok("yes"))],
    );
    let shown: Vec<_> = report.differences.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        ["services.1: expected a call of `pay.example:8443`, found none"]
    );
}

#[test]
fn a_key_is_needed_and_must_not_come_back() {
    let head = head(MAIL, "/a");
    let sandbox = || FakeSandbox::default().calling(&module("caller"), &[(head.as_bytes(), b"")]);
    let gives = ["it is made-up-key", "fine"].map(|content| answer(MAIL, Ok(content)));
    let (_, report) = ran(sandbox(), &[], requested(), gives.to_vec());
    assert_eq!(
        calls(&report)[..2],
        [(MAIL, false, "gave-key"), (MAIL, false, "answered")]
    );

    let bench = Bench::new(&caller(), sandbox());
    let step = Step {
        shows: None,
        sent: requested(),
        services: Vec::new(),
        expect: Expectation::default(),
    };
    let report = bench.run(vec![Trial {
        name: "no secret".to_owned(),
        steps: vec![step],
        ..Trial::default()
    }]);
    assert_eq!(calls(&report[0].steps[0]), [(MAIL, false, "no-key"); 5]);
}

#[test]
fn a_handler_of_an_endpoint_waits_for_its_answers() {
    let (one, two) = (head(PAY, "/a"), head(MAIL, "/b"));
    let heads = [
        (one.as_bytes(), &b""[..]),
        (one.as_bytes(), b""),
        (two.as_bytes(), b""),
    ];
    let sandbox = FakeSandbox::default().waiting(&module("caller"), &heads);
    let answers = vec![
        answer(PAY, Ok("yes")),
        answer(PAY, Err(CallFailure::TimedOut { sent: true })),
    ];
    let (bench, report) = ran(sandbox, &[], asked(), answers.clone());
    assert_eq!(
        calls(&report),
        [(PAY, true, "answered"), (PAY, true, "timed-out")]
    );
    // What was not declared for waiting cannot be waited for.
    assert_eq!(
        report.result.refused_calls,
        [(CallRefusal::Service, 1)].into()
    );
    assert_eq!(report.differences, []);
    let waited = bench.sandbox.waited();
    assert_eq!(waited[0].as_ref().unwrap().1, b"yes");
    assert!(
        waited[1].as_ref().unwrap().0.contains("timed-out"),
        "{waited:?}"
    );

    let sandbox = FakeSandbox::default().waiting(&module("caller"), &heads);
    let (_, report) = ran(sandbox, &[Capability::WaitForServices], asked(), Vec::new());
    assert_eq!(
        report.result.denied,
        [(Capability::WaitForServices, 3)].into()
    );
    assert_eq!(calls(&report), []);
}

#[test]
fn a_call_that_is_not_granted_or_comes_too_late_is_not_made() {
    let head = head(PAY, "/a");
    let sandbox = || FakeSandbox::default().calling(&module("caller"), &[(head.as_bytes(), b"")]);
    let without = [Capability::CallServices, Capability::WaitForServices];
    let (_, report) = ran(sandbox(), &without, requested(), Vec::new());
    assert_eq!(report.result.denied, [(Capability::CallServices, 1)].into());
    let late = Sent::Event(Inputs::defaults(EventName::ResponseAnswering));
    let (_, report) = ran(sandbox(), &[], late, Vec::new());
    assert_eq!(
        report.result.out_of_phase,
        [(HostCall::ServiceCall, 1)].into()
    );
    assert_eq!(calls(&report), []);
}

/// Lines, work, and a failure of the handler of an outcome are those of the step.
#[test]
fn what_the_handler_of_an_outcome_does_belongs_to_the_step() {
    let says = |text: &str, ending| Invocation {
        lines: vec![LogLine {
            level: LineLevel::Info,
            text: text.to_owned(),
        }],
        work: 5,
        ..Invocation::ended(ending)
    };
    let reason = "boom".to_owned();
    let head = head(PAY, "/a");
    let sandbox = |first, second| {
        FakeSandbox::default()
            .running(
                &module("caller"),
                [says("start", Ending::Completed), first, second],
            )
            .calling(&module("caller"), &[(head.as_bytes(), b"")])
    };
    let fault = says("two", Ending::Fault { reason });
    let first = says("one", Ending::Completed);
    let (_, report) = ran(
        sandbox(first, fault.clone()),
        &[],
        requested(),
        vec![answer(PAY, Ok(""))],
    );
    let line = |text: &str| Line {
        level: Level::Info,
        text: text.to_owned(),
    };
    let result = report.result;
    assert_eq!((result.outcome, result.work), (Outcome::Fault, 10));
    assert_eq!(result.fault.as_deref(), Some("boom"));
    assert_eq!(result.lines, [line("one"), line("two")]);
    assert_eq!(report.differences, []);

    // A handler that fails hands nothing over.
    let last = says("never", Ending::Completed);
    let (_, report) = ran(sandbox(fault, last), &[], requested(), Vec::new());
    assert_eq!(calls(&report), []);
    assert_eq!(report.result.lines, [line("two")]);
}

/// The first handler that fails says how the step came out, also when others follow.
#[test]
fn the_first_fault_of_a_step_is_told() {
    let head = head(PAY, "/a");
    let fault = |reason: &str| {
        let reason = reason.to_owned();
        Invocation::ended(Ending::Fault { reason })
    };
    let first = Invocation::ended(Ending::Completed);
    let sandbox = FakeSandbox::default()
        .running(
            &module("caller"),
            [first.clone(), first, fault("one"), fault("two")],
        )
        .calling(&module("caller"), &[(head.as_bytes(), &b""[..]); 2]);
    let answers = vec![answer(PAY, Ok("")), answer(PAY, Ok(""))];
    let (_, report) = ran(sandbox, &[], requested(), answers);
    assert_eq!(calls(&report).len(), 2);
    assert_eq!(report.result.fault.as_deref(), Some("one"));
}
