//! The handlers of plugins that call services, which every `Sandbox` must run alike in the
//! surroundings of each, and the rules of `Surroundings` that take such calls
//! (specs/028-outbound-network contracts/host-interface.md).

use std::collections::BTreeMap;

use application::extensions::{Call, During, Invocation, Occurrence, OutcomeCall, Surroundings};
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, HostCall, InvocationLimits, Need,
    Phase,
};
use domain::service::{CallRefusal, ServiceCallLimits};

use super::answering::{asked, gives, others};
use super::emitting::{EVENT, told};
use super::verdict;
use crate::fakes::FakeSurroundings;
use crate::packages::modules;

/// A call that [`check`] hands over, whose service the surroundings under test must have granted.
pub const HEAD: &str = r#"{"service":"api.mail.example","method":"POST","path":"/v1/send"}"#;
/// Its message, which is no text.
pub const MESSAGE: &[u8] = b"a\xffb";
/// The outcome that the samples handle.
pub const OUTCOME: &str = r#"{"service":"api.mail.example","status":200,"headers":[],"content":3}"#;

const MESSAGE_AT: i32 = 2_000;
const EVENT_AT: i32 = 3_000;
const PAGES: u32 = 1;

/// The functions, in the order of [`permitted`].
const CALLS: [HostCall; 4] = [
    HostCall::ServiceCall,
    HostCall::ServiceOutcome,
    HostCall::ServiceContent,
    HostCall::ServiceWait,
];

fn length(bytes: &[u8]) -> i32 {
    i32::try_from(bytes.len()).unwrap_or(i32::MAX)
}

/// The handling of the outcome of a call to service number 1, whose text has `length` bytes.
#[must_use]
pub fn ended(length: usize) -> Call {
    let outcome = OutcomeCall { number: 1, length };
    Call::outcome(outcome, &InvocationLimits::STANDARD)
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// The capabilities that it asked for and does not have.
    pub denied: Vec<Capability>,
    /// What it runs in.
    pub here: FakeSurroundings,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
    /// The calls that its surroundings must have got.
    pub called: Vec<(Vec<u8>, Vec<u8>)>,
    /// The calls that it must have waited for.
    pub waited: Vec<(Vec<u8>, Vec<u8>)>,
    /// The events that they must have got.
    pub emitted: Vec<String>,
}

impl CallSample {
    /// Its access: it asks for everything, and can do without.
    #[must_use]
    pub fn access(&self) -> Access {
        let all = [
            Capability::CallServices,
            Capability::WaitForServices,
            Capability::EmitEvents,
            Capability::Log,
        ];
        let requests = all.map(|one| (one, Need::Optional)).into();
        let granted = all.into_iter().filter(|one| !self.denied.contains(one));
        Access::decide(&requests, &granted.collect()).unwrap_or_default()
    }

    /// Whether `result` is as expected, and `around` got what it must.
    #[must_use]
    pub fn accepts(&self, result: &Invocation, around: &FakeSurroundings) -> bool {
        let ending = match (&self.expected.ending, &result.ending) {
            (Ending::Fault { reason: part }, Ending::Fault { reason }) => reason.contains(part),
            (expected, ending) => expected == ending,
        };
        ending
            && result.work >= self.expected.work
            && result.denied == self.expected.denied
            && result.out_of_phase == self.expected.out_of_phase
            && result.not_called == self.expected.not_called
            && around.called() == self.called
            && around.waited_for() == self.waited
            && around.emitted() == self.emitted
    }
}

/// A module whose `entry` runs `body`, with [`HEAD`], [`MESSAGE`], and [`EVENT`] in its memory of
/// `pages`.
fn module(entry: EntryPoint, pages: u32, body: &str) -> Vec<u8> {
    let escaped = |text: &str| text.replace('"', "\\\"");
    let memory = if pages == 0 {
        String::new()
    } else {
        format!(
            r#"(memory (export "memory") {pages}) (data (i32.const 0) "{}")
               (data (i32.const {MESSAGE_AT}) "a\ffb") (data (i32.const {EVENT_AT}) "{}")"#,
            escaped(HEAD),
            escaped(EVENT)
        )
    };
    let parameters = if entry == EntryPoint::Start {
        ""
    } else {
        "(param $number i32) (param $length i32)"
    };
    modules::text(&format!(
        r#"(module
            (type $two (func (param i32 i32) (result i32)))
            (type $four (func (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:services" "call" (func $call (type $four)))
            (import "whispercms:services" "outcome" (func $outcome (type $two)))
            (import "whispercms:services" "content" (func $content (type $two)))
            (import "whispercms:services-wait" "wait" (func $wait (type $four)))
            (import "whispercms:events" "read" (func $event (type $two)))
            (import "whispercms:plugin-events" "emit" (func $emit (type $two)))
            (import "whispercms:log" "write"
                (func $write (param i32 i32 i32) (result i32)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The call of [`HEAD`] with [`MESSAGE`], which must give `result`.
fn calls(result: i32) -> String {
    let arguments = [0, length(HEAD.as_bytes()), MESSAGE_AT, length(MESSAGE)];
    gives("call", &arguments, result)
}

/// What the surroundings get of that.
fn handed_over() -> (Vec<u8>, Vec<u8>) {
    (HEAD.as_bytes().to_vec(), MESSAGE.to_vec())
}

/// A handler that runs `body` in `call`, with everything granted, in surroundings that take every call
/// and have an outcome.
fn sample(name: &str, call: Call, body: &str, expected: Invocation) -> CallSample {
    CallSample {
        name: name.to_owned(),
        module: module(call.entry, PAGES, body),
        call,
        denied: Vec::new(),
        here: FakeSurroundings::default()
            .taking()
            .with_outcome(OUTCOME, MESSAGE),
        expected,
        called: Vec::new(),
        waited: Vec::new(),
        emitted: Vec::new(),
    }
}

/// The handlers: each function with each of its results, in every phase, with and without each
/// grant.
#[must_use]
pub fn call_samples() -> Vec<CallSample> {
    [
        phases(),
        outcomes(),
        refusals(),
        waits(),
        denied(),
        faulty(),
    ]
    .concat()
}

/// Which of [`CALLS`] the contract permits in `call`.
fn permitted(call: &Call) -> [bool; 4] {
    let answering = During::Event(EventName::ResponseAnswering);
    if call.event.as_ref().map(Occurrence::during) == Some(answering) {
        return [false; 4];
    }
    let told = matches!(call.event, Some(Occurrence::Plugin { .. }));
    match (call.phase(), told) {
        (Phase::Endpoint, false) => [true; 4],
        (Phase::Outcome, false) => [true, true, true, false],
        (
            Phase::Propose | Phase::Finalize | Phase::System | Phase::Endpoint | Phase::Outcome,
            _,
        ) => [true, false, false, false],
        _ => [false; 4],
    }
}

/// Every call there is, with its name.
fn every() -> Vec<(String, Call)> {
    let outcomes = [false, true].map(|of_a_request| {
        let during = During::Outcome { of_a_request };
        let name = format!("event of a plugin in an outcome, of a request: {of_a_request}");
        (name, told(during))
    });
    let answering = Event::answering(200, None, &[]);
    let limits = InvocationLimits::STANDARD;
    let ready = Call::event(answering, limits.work, limits.time);
    let mut all = others();
    all.push(("event of an answer that is ready".to_owned(), ready));
    let ready = told(During::Event(EventName::ResponseAnswering));
    all.push((
        "event of a plugin while an answer is ready".to_owned(),
        ready,
    ));
    all.extend(outcomes);
    all.push(("request to an endpoint".to_owned(), asked()));
    all.push(("outcome of a call".to_owned(), ended(OUTCOME.len())));
    all
}

/// Handlers that call each function in every phase. What waiting does where it is permitted, is a
/// rule of its own.
fn phases() -> Vec<CallSample> {
    every()
        .into_iter()
        .map(|(name, call)| {
            let [calling, outcome, content, wait] = permitted(&call);
            let or = |permitted: bool, result: i32| if permitted { result } else { -1 };
            let mut body = calls(or(calling, 0))
                + &gives("outcome", &[0, 0], or(outcome, length(OUTCOME.as_bytes())))
                + &gives("content", &[0, 0], or(content, length(MESSAGE)));
            if !wait {
                body += &gives("wait", &[0, 0, 0, 0], -1);
            }
            let refused = CALLS.into_iter().zip(permitted(&call));
            let refused = refused.filter(|(_, permitted)| !permitted);
            let expected = Invocation {
                work: 300,
                out_of_phase: refused.map(|(call, _)| (call, 1)).collect(),
                ..Invocation::ended(Ending::Completed)
            };
            CallSample {
                called: calling.then(handed_over).into_iter().collect(),
                ..sample(
                    &format!("calls services at the {name}"),
                    call,
                    &body,
                    expected,
                )
            }
        })
        .collect()
}

/// Handlers of outcomes.
fn outcomes() -> Vec<CallSample> {
    let end = Invocation::ended(Ending::Completed);
    let size = length(OUTCOME.as_bytes());
    let (first, last) = (OUTCOME.as_bytes().first(), OUTCOME.as_bytes().last());
    let [first, last] = [first, last].map(|byte| i32::from(byte.copied().unwrap_or_default()));
    let byte = |address: i32, value: i32| {
        format!("(call $is (i32.load8_u (i32.const {address})) (i32.const {value}))")
    };
    let handles =
        |name: &str, body: &str, expected| sample(name, ended(OUTCOME.len()), body, expected);
    vec![
        handles(
            "gets the number of the service and the length of the outcome",
            "(call $is (local.get $number) (i32.const 1))
             (call $is (local.get $length) (call $outcome (i32.const 0) (i32.const 0)))",
            end.clone(),
        ),
        handles(
            "reads its outcome and the content",
            &[
                gives("outcome", &[5_000, size], size),
                byte(5_000, first),
                byte(4_999 + size, last),
                gives("content", &[6_000, 3], 3),
                byte(6_001, 255),
            ]
            .concat(),
            Invocation {
                work: 203,
                ..end.clone()
            },
        ),
        handles(
            "reads its outcome with too little room",
            &[
                gives("outcome", &[5_000, size - 1], size),
                byte(5_000, 0),
                gives("content", &[6_000, 2], 3),
                byte(6_000, 0),
            ]
            .concat(),
            end.clone(),
        ),
        CallSample {
            here: FakeSurroundings::default(),
            ..sample(
                "reads an outcome at an endpoint before it waited",
                asked(),
                &(gives("outcome", &[0, 0], 0) + &gives("content", &[0, 0], 0)),
                end.clone(),
            )
        },
        CallSample {
            emitted: vec![EVENT.to_owned()],
            ..handles(
                "writes to the log and emits an event in an outcome, and reads no event",
                &[
                    gives("write", &[1, 0, 1], 0),
                    gives("emit", &[EVENT_AT, length(EVENT.as_bytes())], 0),
                    gives("event", &[0, 0], -1),
                ]
                .concat(),
                Invocation {
                    out_of_phase: BTreeMap::from([(HostCall::EventsRead, 1)]),
                    ..end
                },
            )
        },
    ]
}

/// Handlers whose calls the surroundings refuse, or which are larger than any call.
fn refusals() -> Vec<CallSample> {
    let reasons = CallRefusal::ALL.into_iter();
    let reasons =
        reasons.filter(|one| !matches!(one, CallRefusal::Phase | CallRefusal::Capability));
    let mut samples: Vec<_> = reasons
        .map(|refusal| CallSample {
            here: FakeSurroundings::default()
                .taking()
                .refusing_call(HEAD, refusal),
            called: vec![handed_over(); 2],
            ..sample(
                &format!("is refused a call for the reason {}", refusal.as_str()),
                ended(0),
                &calls(refusal.code()).repeat(2),
                Invocation {
                    not_called: BTreeMap::from([(refusal, 2)]),
                    ..Invocation::ended(Ending::Completed)
                },
            )
        })
        .collect();
    let (head, message) = (ServiceCallLimits::HEAD, ServiceCallLimits::MESSAGE);
    let [large_head, large_message] =
        [head, message].map(|most| i32::try_from(most + 100).unwrap_or_default());
    samples.push(CallSample {
        module: module(
            EntryPoint::Outcome,
            20,
            &gives("call", &[100_000, large_head, 100_000, large_message], 0),
        ),
        // One byte more than there may be shows that there are too many.
        called: vec![(vec![0; head + 1], vec![0; message + 1])],
        ..sample(
            "hands over a larger call than there is",
            ended(0),
            "",
            Invocation {
                work: ((head + message) / 32) as u64,
                ..Invocation::ended(Ending::Completed)
            },
        )
    });
    samples
}

/// Handlers that wait for a service, which go on where they stopped, with all that they had.
fn waits() -> Vec<CallSample> {
    let waits = |result: i32| {
        let arguments = [0, length(HEAD.as_bytes()), MESSAGE_AT, length(MESSAGE)];
        gives("wait", &arguments, result)
    };
    let end = Invocation::ended(Ending::Completed);
    let size = length(OUTCOME.as_bytes());
    let found = gives("outcome", &[5_000, size], size) + &gives("content", &[6_000, 3], 3);
    let later = FakeSurroundings::default()
        .taking()
        .with_outcome_later(OUTCOME, MESSAGE);
    let mut samples = vec![
        CallSample {
            here: later.clone(),
            waited: vec![handed_over(); 3],
            called: vec![handed_over()],
            emitted: vec![EVENT.to_owned()],
            ..sample(
                "waits three times, and keeps its memory and its place in the work",
                asked(),
                &[
                    "(local $kept i32) (local.set $kept (i32.const 77))
                     (i32.store (i32.const 7_000) (i32.const 88))",
                    &gives("outcome", &[0, 0], 0),
                    &waits(0),
                    &found,
                    "(call $is (local.get $kept) (i32.const 77))
                     (call $is (i32.load (i32.const 7_000)) (i32.const 88))
                     (call $is (i32.load8_u (i32.const 6_001)) (i32.const 255))",
                    &waits(0).repeat(2),
                    &found,
                    &calls(0),
                    &gives("emit", &[EVENT_AT, length(EVENT.as_bytes())], 0),
                ]
                .concat(),
                Invocation {
                    work: 1_000,
                    ..end.clone()
                },
            )
        },
        CallSample {
            here: later,
            waited: vec![handed_over()],
            ..sample(
                "fails after it waited",
                asked(),
                &(waits(0) + "unreachable"),
                Invocation::ended(Ending::Fault {
                    reason: String::new(),
                }),
            )
        },
        sample(
            "waits with a head outside its memory",
            asked(),
            &gives("wait", &[-1, 1, 0, 0], 0),
            Invocation::ended(Ending::Fault {
                reason: "outside its memory".to_owned(),
            }),
        ),
    ];
    let reasons = CallRefusal::ALL.into_iter();
    let reasons =
        reasons.filter(|one| !matches!(one, CallRefusal::Phase | CallRefusal::Capability));
    samples.extend(reasons.map(|refusal| {
        CallSample {
            here: FakeSurroundings::default()
                .taking()
                .refusing_call(HEAD, refusal),
            waited: vec![handed_over(); 2],
            ..sample(
                &format!("may not wait for the reason {}", refusal.as_str()),
                asked(),
                &(waits(refusal.code()).repeat(2) + &gives("outcome", &[0, 0], 0)),
                Invocation {
                    not_called: BTreeMap::from([(refusal, 2)]),
                    ..end.clone()
                },
            )
        }
    }));
    samples
}

/// Handlers without one of the capabilities.
fn denied() -> Vec<CallSample> {
    let (call, wait) = (Capability::CallServices, Capability::WaitForServices);
    let waits = gives("wait", &[0, 0, 0, 0], -2);
    let end = |denied: &[(Capability, u64)]| Invocation {
        denied: denied.iter().copied().collect(),
        ..Invocation::ended(Ending::Completed)
    };
    vec![
        CallSample {
            denied: vec![call, wait],
            ..sample(
                "calls services without a grant",
                asked(),
                &[
                    calls(-2),
                    gives("outcome", &[0, 0], -2),
                    gives("content", &[0, 0], -2),
                    waits.clone(),
                ]
                .concat(),
                end(&[(call, 3), (wait, 1)]),
            )
        },
        CallSample {
            denied: vec![wait],
            called: vec![handed_over()],
            ..sample(
                "waits for a service without the grant to wait",
                asked(),
                &(calls(0) + &waits),
                end(&[(wait, 1)]),
            )
        },
    ]
}

/// Handlers that end in a fault.
fn faulty() -> Vec<CallSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    let end = i32::try_from(PAGES * 65_536).unwrap_or_default();
    let outside: [(&str, Vec<i32>); 7] = [
        ("call", vec![end - 1, 2, 0, 0]),
        ("call", vec![0, 0, end - 1, 2]),
        ("call", vec![-1, 1, 0, 0]),
        ("call", vec![0, 0, 0, -1]),
        ("outcome", vec![end - 1, 100]),
        ("content", vec![end + 1, 0]),
        ("content", vec![16, -1]),
    ];
    let outside = outside.iter().map(|(name, arguments)| {
        sample(
            &format!("gives {name} the addresses {arguments:?} outside its memory"),
            ended(0),
            &gives(name, arguments, 0),
            fault("outside its memory"),
        )
    });
    let without = [("call", 4), ("outcome", 2), ("content", 2)].map(|(name, count)| CallSample {
        module: module(EntryPoint::Outcome, 0, &gives(name, &vec![0; count], 0)),
        ..sample(
            &format!("uses {name} without a memory"),
            ended(0),
            "",
            fault("no memory"),
        )
    });
    outside.chain(without).collect()
}

/// Checks `surroundings`, which are those of a plugin that is granted the service of [`HEAD`] and no
/// other, and in which nothing was called or waited for yet.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(surroundings: &mut impl Surroundings) -> Result<(), String> {
    let nothing = surroundings.outcome().is_empty() && surroundings.content().is_empty();
    let bad = surroundings.call_service(b"no call", b"");
    let other_head = HEAD.replace("mail", "other");
    let other = surroundings.call_service(other_head.as_bytes(), MESSAGE);
    let taken = surroundings.call_service(HEAD.as_bytes(), MESSAGE);
    let not_waited = [
        surroundings.wait_for_service(b"no call", b""),
        surroundings.wait_for_service(other_head.as_bytes(), MESSAGE),
    ];
    verdict(
        "Surroundings",
        [
            (
                nothing,
                "there must be no outcome before something was waited for",
            ),
            (
                bad == Err(CallRefusal::Malformed),
                "what is no call must be refused as that",
            ),
            (
                other == Err(CallRefusal::Service),
                "a call to a service that is not granted must be refused as that",
            ),
            (
                taken == Ok(()),
                "a call to a service that is granted must be taken",
            ),
            (
                not_waited.iter().all(Result::is_err),
                "nobody may wait for what is no call, or for a service that is not granted",
            ),
        ],
    )
}
