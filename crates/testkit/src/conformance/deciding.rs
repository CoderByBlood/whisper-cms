//! The handlers that decide what the sitemap has, which every `Sandbox` must run alike
//! (specs/038-sitemaps-discovery contracts/host-interface.md).

use std::collections::BTreeMap;

use application::extensions::{Call, Invocation};
use domain::discovery::Answered;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, HostCall, InvocationLimits, Need,
};

use crate::packages::modules;

/// An answer to the question what to leave out.
const ANSWER: &str = r#"{"leave_out":[]}"#;

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// Whether it may guide crawlers.
    pub granted: bool,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
}

impl DecisionSample {
    /// Its access: it asks to guide crawlers, and can do without.
    #[must_use]
    pub fn access(&self) -> Access {
        let capability = Capability::GuideCrawlers;
        let requests = BTreeMap::from([(capability, Need::Optional)]);
        let grants = self.granted.then_some(capability).into_iter().collect();
        Access::decide(&requests, &grants).unwrap_or_default()
    }

    /// Whether `result` is as expected.
    #[must_use]
    pub fn accepts(&self, result: &Invocation) -> bool {
        let ending = match (&self.expected.ending, &result.ending) {
            (Ending::Fault { reason: part }, Ending::Fault { reason }) => reason.contains(part),
            (expected, ending) => expected == ending,
        };
        ending
            && result.work >= self.expected.work
            && result.denied == self.expected.denied
            && result.out_of_phase == self.expected.out_of_phase
            && result.answer == self.expected.answer
    }
}

/// A module whose `entry` runs `body`, with [`ANSWER`] at 0 in its memory of `pages`.
fn module(entry: EntryPoint, pages: usize, body: &str) -> Vec<u8> {
    let memory = if pages == 0 {
        String::new()
    } else {
        let data = ANSWER.replace('"', "\\\"");
        format!("(memory (export \"memory\") {pages}) (data (i32.const 0) \"{data}\")")
    };
    let parameters = if entry == EntryPoint::Start {
        ""
    } else {
        "(param $number i32) (param $length i32)"
    };
    modules::text(&format!(
        r#"(module
            (import "whispercms:sitemap" "answer"
                (func $answer (param i32 i32) (result i32)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The answer of `length` bytes at `address`, which must give `result`, or trap.
fn gives(address: usize, length: usize, result: i32) -> String {
    format!(
        "(call $is (call $answer (i32.const {address}) (i32.const {length})) (i32.const {result}))"
    )
}

/// The end of a handler that came to its end after `work` at least, with `answer`.
fn ended(work: u64, answer: Option<&str>) -> Invocation {
    Invocation {
        work,
        answer: answer.map(|answer| answer.as_bytes().to_vec()),
        ..Invocation::ended(Ending::Completed)
    }
}

/// The handling of `event` with the limits of an invocation.
fn handling(event: Event) -> Call {
    let limits = InvocationLimits::STANDARD;
    Call::event(event, limits.work, limits.time)
}

/// A handler that may decide about the entries of a sitemap, with a memory of one page.
fn sample(name: &str, body: &str, expected: Invocation) -> DecisionSample {
    DecisionSample {
        name: name.to_owned(),
        module: module(EntryPoint::Event, 1, body),
        call: handling(Event::entries(&[], "").0),
        granted: true,
        expected,
    }
}

/// The handlers: `answer` with each of its results, during both questions and elsewhere.
#[must_use]
pub fn decision_samples() -> Vec<DecisionSample> {
    let once = gives(0, ANSWER.len(), 0);
    let most = Answered::BYTES;
    let pages = most / 65_536 + 1;
    let answered = |answer: &str, ending: &str| Invocation {
        answer: (!answer.is_empty()).then(|| answer.as_bytes().to_vec()),
        ..Invocation::ended(Ending::Fault {
            reason: ending.to_owned(),
        })
    };
    let out_of_phase = Invocation {
        out_of_phase: BTreeMap::from([(HostCall::SitemapAnswer, 1)]),
        ..ended(100, None)
    };
    let denied = Invocation {
        denied: BTreeMap::from([(Capability::GuideCrawlers, 1)]),
        ..ended(100, None)
    };
    let request = Event::request("GET", "/", None, None, &[]);
    vec![
        sample("decides about entries", &once, ended(100, Some(ANSWER))),
        DecisionSample {
            call: handling(Event::additions(0)),
            ..sample("decides what to add", &once, ended(100, Some(ANSWER)))
        },
        DecisionSample {
            module: module(
                EntryPoint::Event,
                pages,
                // Nothing but zeros is there.
                &gives(4_096, most + 100, 0),
            ),
            ..sample(
                "answers more bytes than the host reads",
                "",
                // One byte more tells that it is too large.
                ended(most as u64 / 32, Some(&"\0".repeat(most + 1))),
            )
        },
        sample("says nothing about the sitemap", "", ended(0, None)),
        sample(
            "answers twice about the sitemap",
            &once.repeat(2),
            answered(ANSWER, "it answered twice"),
        ),
        DecisionSample {
            call: handling(request),
            ..sample(
                "decides about the sitemap during a request",
                &gives(0, 0, -1),
                out_of_phase.clone(),
            )
        },
        DecisionSample {
            module: module(EntryPoint::Start, 1, &gives(0, 0, -1)),
            call: Call::start(&InvocationLimits::STANDARD),
            ..sample("decides when the server starts", "", out_of_phase)
        },
        DecisionSample {
            granted: false,
            ..sample("decides without a grant", &gives(0, 0, -2), denied)
        },
        sample(
            "answers from outside its memory",
            &gives(65_530, 7, 0),
            answered("", "outside its memory"),
        ),
        DecisionSample {
            module: module(EntryPoint::Event, 0, &gives(0, 0, 0)),
            ..sample("answers without a memory", "", answered("", "no memory"))
        },
    ]
}
