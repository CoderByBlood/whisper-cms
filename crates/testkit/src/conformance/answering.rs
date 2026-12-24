//! The handlers of endpoints, which every `Sandbox` must run alike in the surroundings [`here`], and
//! the rule of `Surroundings` that gives a message (specs/027-plugin-endpoints
//! contracts/host-interface.md).

use std::collections::BTreeMap;

use application::extensions::{
    Call, During, EndpointCall, Invocation, Occurrence, Reply, Surroundings,
};
use domain::endpoint::{EndpointAnswerLimits, MessageLimit};
use domain::extension::{Access, Capability, Ending, EntryPoint, HostCall, InvocationLimits, Need};

use super::calling::ended;
use super::emitting::{EVENT, told};
use super::surroundings::route;
use super::verdict;
use crate::fakes::FakeSurroundings;
use crate::packages::modules;

/// The request that the samples answer, and its length.
const REQUEST: &str = r#"{"endpoint":"paid"}"#;
const REQUEST_LENGTH: i32 = 19;
/// The head that the samples answer with, which is at [`HEAD_AT`] in their memory, and its length.
const HEAD: &str = r#"{"status":200}"#;
const HEAD_LENGTH: i32 = 14;
const HEAD_AT: i32 = 1_200_000;
/// What the samples emit, at this place in their memory.
const EVENT_AT: i32 = 1_201_000;
/// The pages of a memory with all of that.
const PAGES: u32 = 19;
/// The room for the largest message.
const ROOM: i32 = 1_100_000;

/// The surroundings of a sample: they have its message, and take every event.
#[must_use]
pub fn here(sample: &AnswerSample) -> FakeSurroundings {
    FakeSurroundings::default()
        .taking()
        .with_message(&sample.message)
}

/// The request of the samples: one to endpoint number 1.
#[must_use]
pub fn asked() -> Call {
    let call = EndpointCall {
        number: 1,
        request: REQUEST.to_owned(),
    };
    Call::endpoint(call, &InvocationLimits::STANDARD)
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// Whether it may answer at endpoints.
    pub granted: bool,
    /// The message that its surroundings have.
    pub message: Vec<u8>,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
    /// The events that its surroundings must have got.
    pub emitted: Vec<String>,
}

impl AnswerSample {
    /// Its access: it asks for endpoints, and can do without, and it may emit events.
    #[must_use]
    pub fn access(&self) -> Access {
        let both = [Capability::ServeEndpoints, Capability::EmitEvents];
        let requests = both.map(|one| (one, Need::Optional)).into();
        let granted = both.into_iter();
        let granted = granted.filter(|one| self.granted || *one == Capability::EmitEvents);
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
            && result.reply == self.expected.reply
            && result.denied == self.expected.denied
            && result.out_of_phase == self.expected.out_of_phase
            && around.emitted() == self.emitted
    }
}

/// A module whose `entry` runs `body`, with `data`, such as `(data (i32.const 0) "a")`, in its memory
/// of `pages`.
fn module(entry: EntryPoint, pages: u32, data: &str, body: &str) -> Vec<u8> {
    let memory = if pages == 0 {
        String::new()
    } else {
        format!("(memory (export \"memory\") {pages}) {data}")
    };
    let parameters = if entry == EntryPoint::Start {
        ""
    } else {
        "(param $number i32) (param $length i32)"
    };
    modules::text(&format!(
        r#"(module
            (type $two (func (param i32 i32) (result i32)))
            (import "whispercms:endpoint" "request" (func $request (type $two)))
            (import "whispercms:endpoint" "message" (func $message (type $two)))
            (import "whispercms:endpoint" "answer"
                (func $answer (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:events" "read" (func $event (type $two)))
            (import "whispercms:plugin-events" "emit" (func $emit (type $two)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The call of `$name` with `arguments`, which must give `result`, or trap.
pub(super) fn gives(name: &str, arguments: &[i32], result: i32) -> String {
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| format!("(i32.const {argument})"))
        .collect();
    let arguments = arguments.join(" ");
    format!("(call $is (call ${name} {arguments}) (i32.const {result}))")
}

/// The answer with [`HEAD`] and `length` bytes at `address`.
fn answers(address: i32, length: i32) -> String {
    gives("answer", &[HEAD_AT, HEAD_LENGTH, address, length], 0)
}

/// The end of a handler that answered with [`HEAD`] and `content`, and did `work` at least.
fn answered(content: &[u8], work: u64) -> Invocation {
    Invocation {
        work,
        reply: Some(Reply {
            head: HEAD.as_bytes().to_vec(),
            content: content.to_vec(),
        }),
        ..Invocation::ended(Ending::Completed)
    }
}

/// A handler of an endpoint that runs `body`, without a message.
fn sample(name: &str, body: &str, expected: Invocation) -> AnswerSample {
    let escaped = |text: &str| text.replace('"', "\\\"");
    let data = format!(
        r#"(data (i32.const {HEAD_AT}) "{}") (data (i32.const {EVENT_AT}) "{}")"#,
        escaped(HEAD),
        escaped(EVENT)
    );
    AnswerSample {
        name: name.to_owned(),
        module: module(EntryPoint::Endpoint, PAGES, &data, body),
        call: asked(),
        granted: true,
        message: Vec::new(),
        expected,
        emitted: Vec::new(),
    }
}

/// The handlers: each function of `whispercms:endpoint` with each of its results, in every phase,
/// with and without the grant.
#[must_use]
pub fn answer_samples() -> Vec<AnswerSample> {
    [answering(), messages(), not_allowed(), faulty()].concat()
}

/// Handlers that answer, or do not.
fn answering() -> Vec<AnswerSample> {
    let end = Invocation::ended(Ending::Completed);
    let emitted = i32::try_from(EVENT.len()).unwrap_or_default();
    let (head, content) = (EndpointAnswerLimits::HEAD, EndpointAnswerLimits::CONTENT);
    let [large_head, large_content] =
        [head, content].map(|most| i32::try_from(most + 100).unwrap_or_default());
    vec![
        sample(
            "gets the number of its endpoint and the length of the request",
            "(call $is (local.get $number) (i32.const 1))
             (call $is (local.get $length) (call $request (i32.const 0) (i32.const 0)))",
            end.clone(),
        ),
        sample(
            "reads its request, and answers with it",
            &(gives("request", &[0, ROOM], REQUEST_LENGTH) + &answers(0, REQUEST_LENGTH)),
            answered(REQUEST.as_bytes(), 200),
        ),
        sample(
            "reads its request with too little room",
            &(gives("request", &[0, REQUEST_LENGTH - 1], REQUEST_LENGTH) + &answers(0, 4)),
            answered(&[0; 4], 200),
        ),
        sample("gives no answer to a request", "", end),
        sample(
            "answers a request twice",
            &(gives("answer", &[0, 1, 0, 9], 0) + &answers(0, 0)),
            answered(b"", 200),
        ),
        sample(
            "gives a larger answer to a request than it may",
            &gives("answer", &[0, large_head, 0, large_content], 0),
            Invocation {
                reply: Some(Reply {
                    head: vec![0; head + 1],
                    content: vec![0; content + 1],
                }),
                work: ((head + content) / 32) as u64,
                ..Invocation::ended(Ending::Completed)
            },
        ),
        AnswerSample {
            emitted: vec![EVENT.to_owned()],
            ..sample(
                "emits an event at an endpoint",
                &(gives("emit", &[EVENT_AT, emitted], 0) + &answers(0, 0)),
                answered(b"", 200),
            )
        },
    ]
}

/// Handlers that read messages of every size, and answer with them.
fn messages() -> Vec<AnswerSample> {
    let most = MessageLimit::MAX;
    let mut samples: Vec<_> = [0, 1, 31, 32, 33, 65_535, 65_536, 65_537, most - 1, most]
        .into_iter()
        .map(|size| {
            // Every byte there is, also those that are no text.
            let message: Vec<u8> = (0..=u8::MAX).cycle().take(size).collect();
            let length = i32::try_from(size).unwrap_or_default();
            AnswerSample {
                expected: answered(&message, 200 + 2 * (size / 32) as u64),
                message,
                ..sample(
                    &format!("reads a message of {size} bytes"),
                    &(gives("message", &[0, ROOM], length) + &answers(0, length)),
                    Invocation::ended(Ending::Completed),
                )
            }
        })
        .collect();
    samples.push(AnswerSample {
        message: b"abcde".to_vec(),
        ..sample(
            "reads a message with too little room",
            &(gives("message", &[0, 4], 5) + &gives("message", &[8, 5], 5) + &answers(0, 13)),
            answered(b"\0\0\0\0\0\0\0\0abcde", 300),
        )
    });
    samples
}

/// The three functions, each of which must give `result`.
fn all(result: i32) -> String {
    ["request", "message"]
        .map(|name| gives(name, &[0, 0], result))
        .concat()
        + &gives("answer", &[0, 0, 0, 0], result)
}

/// Every call in which nothing of an endpoint is allowed, with its name.
pub(super) fn others() -> Vec<(String, Call)> {
    let limits = InvocationLimits::STANDARD;
    let events = super::emitting::events().map(|event| {
        let name = event.name();
        (
            format!("event {name}"),
            Call::event(event, limits.work, limits.time),
        )
    });
    let plugins = events.iter().filter_map(|(_, call)| {
        let during = call.event.as_ref().map(Occurrence::during);
        during.map(|during| {
            let name = format!("event of a plugin in {}", during.as_str());
            (name, told(during))
        })
    });
    let at_endpoint = (
        "event of a plugin at an endpoint".to_owned(),
        told(During::Endpoint),
    );
    let start = ("start of the server".to_owned(), Call::start(&limits));
    let route = ("route".to_owned(), Call::route(route(), &limits));
    let plugins: Vec<_> = plugins.collect();
    events
        .into_iter()
        .chain(plugins)
        .chain([at_endpoint, start, route])
        .collect()
}

/// Handlers that ask for what they may not have.
fn not_allowed() -> Vec<AnswerSample> {
    let calls = [
        HostCall::EndpointRequest,
        HostCall::EndpointMessage,
        HostCall::EndpointAnswer,
    ];
    let outcome = ("outcome of a call".to_owned(), ended(0));
    let mut samples: Vec<_> = others()
        .into_iter()
        .chain([outcome])
        .map(|(name, call)| AnswerSample {
            module: module(call.entry, 1, "", &all(-1)),
            call,
            ..sample(
                &format!("answers at the {name}"),
                "",
                Invocation {
                    work: 300,
                    out_of_phase: calls.map(|call| (call, 1)).into(),
                    ..Invocation::ended(Ending::Completed)
                },
            )
        })
        .collect();
    samples.push(AnswerSample {
        call: told(During::Endpoint),
        module: module(
            EntryPoint::Event,
            1,
            "",
            &format!(
                "(call $is (local.get $length) (call $event (i32.const 0) (i32.const 0))) {}",
                gives("emit", &[0, 0], -1)
            ),
        ),
        ..sample(
            "reads its event at an endpoint, and emits another",
            "",
            Invocation {
                work: 200,
                out_of_phase: BTreeMap::from([(HostCall::EventsEmit, 1)]),
                ..Invocation::ended(Ending::Completed)
            },
        )
    });
    samples.push(sample(
        "reads an event at an endpoint",
        &gives("event", &[0, 0], -1),
        Invocation {
            out_of_phase: BTreeMap::from([(HostCall::EventsRead, 1)]),
            ..Invocation::ended(Ending::Completed)
        },
    ));
    samples.push(AnswerSample {
        granted: false,
        ..sample(
            "answers at an endpoint without a grant",
            &all(-2),
            Invocation {
                work: 300,
                denied: BTreeMap::from([(Capability::ServeEndpoints, 3)]),
                ..Invocation::ended(Ending::Completed)
            },
        )
    });
    samples
}

/// Handlers that end in a fault.
fn faulty() -> Vec<AnswerSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    let end = i32::try_from(PAGES * 65_536).unwrap_or_default();
    let mut samples: Vec<_> = [
        ("request", vec![end - 1, 100]),
        ("message", vec![end + 1, 0]),
        ("answer", vec![end - 1, 2, 0, 0]),
        ("answer", vec![0, 0, end - 1, 2]),
        ("answer", vec![-1, 1, 0, 0]),
        ("answer", vec![0, 0, 0, -1]),
    ]
    .iter()
    .map(|(name, arguments)| {
        let what = format!("gives {name} the addresses {arguments:?} outside its memory");
        sample(
            &what,
            &gives(name, arguments, 0),
            fault("outside its memory"),
        )
    })
    .collect();
    let two = ["request", "message"].map(|name| gives(name, &[0, 0], 0));
    let answer = gives("answer", &[0, 0, 0, 0], 0);
    samples.extend(two.into_iter().chain([answer]).map(|body| AnswerSample {
        module: module(EntryPoint::Endpoint, 0, "", &body),
        ..sample(
            "answers at an endpoint without a memory",
            "",
            fault("no memory"),
        )
    }));
    samples
}

/// Checks `surroundings`, which are those of a request with `message`.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(surroundings: &impl Surroundings, message: &[u8]) -> Result<(), String> {
    verdict(
        "Surroundings",
        [(
            [surroundings.message(), surroundings.message()] == [message; 2],
            "the message must be given unchanged, each time",
        )],
    )
}
