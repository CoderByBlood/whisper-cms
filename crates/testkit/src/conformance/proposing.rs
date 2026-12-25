//! The handlers of events that propose, which every `Sandbox` must run alike in the surroundings
//! [`here`], and the rules of `Surroundings` that take proposals
//! (specs/026-plugin-response-proposals contracts/host-interface.md).

use std::collections::BTreeMap;

use application::extensions::{Call, Invocation, Surroundings};
use domain::content::ContentKind;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, HostCall, InvocationLimits, Need,
};
use domain::proposal::{ProposalLimits, ProposalRefusal};
use domain::repository::CommitId;

use super::emitting::told;
use super::verdict;
use crate::fakes::FakeSurroundings;
use crate::packages::modules;

const HEADER: &str = r#"{"header":["x-robots-tag","noindex"]}"#;
const SCRIPT: &str = r#"{"insert":"body-end","script":"https://a.example/a.js"}"#;
/// HTML that a host cleans, which is more work than anything else.
const HTML: &str = r#"{"insert":"body-end","html":"<p>0123456789</p>"}"#;

/// The surroundings of [`proposal_samples`]: they take every proposal but one that is the name of a
/// refusal.
#[must_use]
pub fn here() -> FakeSurroundings {
    ProposalRefusal::ALL
        .iter()
        .fold(FakeSurroundings::default().taking(), |here, refusal| {
            here.refusing(refusal.as_str(), *refusal)
        })
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposalSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// The capabilities that it asked for and got.
    pub granted: Vec<Capability>,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
    /// The proposals that its surroundings must have got.
    pub proposed: Vec<(HostCall, String)>,
}

impl ProposalSample {
    /// Its access: it asks for everything, and can do without.
    #[must_use]
    pub fn access(&self) -> Access {
        let all = [Capability::ProposeResponses, Capability::AddScripts];
        let requests = all.map(|one| (one, Need::Optional)).into();
        let grants = self.granted.iter().copied().collect();
        Access::decide(&requests, &grants).unwrap_or_default()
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
            && result.refused == self.expected.refused
            && around.proposed() == self.proposed
    }
}

/// A module whose `entry` runs `body`, with `data` at 0 in its memory of `pages`.
fn module(entry: EntryPoint, pages: u32, data: &str, body: &str) -> Vec<u8> {
    let memory = if pages == 0 {
        String::new()
    } else {
        let data = data.replace('"', "\\\"");
        format!("(memory (export \"memory\") {pages}) (data (i32.const 0) \"{data}\")")
    };
    let parameters = if entry == EntryPoint::Start {
        ""
    } else {
        "(param i32 i32)"
    };
    modules::text(&format!(
        r#"(module
            (type $two (func (param i32 i32) (result i32)))
            (import "whispercms:response" "propose" (func $response (type $two)))
            (import "whispercms:script" "propose" (func $script (type $two)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The call of `$name` with `address` and `length`, which must give `result`, or trap.
fn gives(name: &str, address: usize, length: usize, result: i32) -> String {
    format!(
        "(call $is (call ${name} (i32.const {address}) (i32.const {length})) (i32.const {result}))"
    )
}

/// The handling of `event` with the limits of an invocation.
fn handling(event: Event) -> Call {
    let limits = InvocationLimits::STANDARD;
    Call::event(event, limits.work, limits.time)
}

/// A handler of a request, with both capabilities and a memory of one page.
fn sample(name: &str, data: &str, body: &str, expected: Invocation) -> ProposalSample {
    ProposalSample {
        name: name.to_owned(),
        module: module(EntryPoint::Event, 1, data, body),
        call: handling(Event::request("GET", "/", None, None, &[])),
        granted: vec![Capability::ProposeResponses, Capability::AddScripts],
        expected,
        proposed: Vec::new(),
    }
}

/// The end of a handler that came to its end after `work` at least.
fn ended(work: u64) -> Invocation {
    Invocation {
        work,
        ..Invocation::ended(Ending::Completed)
    }
}

/// The handlers: both functions with each of their results, in every phase.
#[must_use]
pub fn proposal_samples() -> Vec<ProposalSample> {
    [taken(), refused(), not_allowed(), faulty()].concat()
}

fn taken() -> Vec<ProposalSample> {
    let both = format!("{HEADER}{SCRIPT}");
    let propose_both =
        gives("response", 0, HEADER.len(), 0) + &gives("script", HEADER.len(), SCRIPT.len(), 0);
    let proposed = vec![
        (HostCall::ResponsePropose, HEADER.to_owned()),
        (HostCall::ScriptPropose, SCRIPT.to_owned()),
    ];
    let mut samples: Vec<_> = events(true)
        .into_iter()
        .map(|event| {
            let name = format!("proposes when it handles {}", event.name().as_str());
            ProposalSample {
                call: handling(event),
                proposed: proposed.clone(),
                ..sample(&name, &both, &propose_both, ended(200))
            }
        })
        .collect();
    // As when it handles the event during which that of the plugin was emitted.
    samples.push(ProposalSample {
        call: told(EventName::RequestReceived),
        proposed: proposed.clone(),
        ..sample(
            "proposes when it handles an event of a plugin",
            &both,
            &propose_both,
            ended(200),
        )
    });
    samples.push(ProposalSample {
        proposed: vec![(HostCall::ResponsePropose, HTML.to_owned())],
        ..sample(
            "proposes HTML",
            HTML,
            &gives("response", 0, HTML.len(), 0),
            ended(10_100 + 100 * "<p>0123456789</p>".len() as u64),
        )
    });
    let most = ProposalLimits::BYTES;
    samples.push(ProposalSample {
        module: module(
            EntryPoint::Event,
            4,
            "",
            &gives("response", 0, most + 100, 0),
        ),
        // One byte more tells that it is too large.
        proposed: vec![(HostCall::ResponsePropose, "\0".repeat(most + 1))],
        ..sample(
            "proposes more bytes than a proposal may have",
            "",
            "",
            ended(most as u64 / 32),
        )
    });
    samples
}

/// The events in whose handlers a plugin may or may not propose.
fn events(may: bool) -> Vec<Event> {
    let commit = CommitId::from_bytes([1; 20]);
    [
        Event::request("GET", "/", None, None, &[]),
        Event::content(&ContentKind::Post, "/a/"),
        Event::answering(200, None, &[]),
        Event::sent(200, None, 0, true, 0),
        Event::started(&commit),
        Event::stopping(&commit),
    ]
    .into_iter()
    .filter(|event| event.name().phase().allows(HostCall::ResponsePropose) == may)
    .collect()
}

fn refused() -> Vec<ProposalSample> {
    let refusals = ProposalRefusal::ALL.iter();
    refusals
        .map(|refusal| {
            let text = refusal.as_str();
            let twice = gives("response", 0, text.len(), refusal.number())
                + &gives("script", 0, text.len(), refusal.number());
            ProposalSample {
                proposed: vec![
                    (HostCall::ResponsePropose, text.to_owned()),
                    (HostCall::ScriptPropose, text.to_owned()),
                ],
                ..sample(
                    &format!("is refused as {text}"),
                    text,
                    &twice,
                    Invocation {
                        refused: BTreeMap::from([(*refusal, 2)]),
                        ..ended(200)
                    },
                )
            }
        })
        .collect()
}

fn not_allowed() -> Vec<ProposalSample> {
    let both = |result| gives("response", 0, 0, result) + &gives("script", 0, 0, result);
    let out_of_phase = Invocation {
        out_of_phase: [HostCall::ResponsePropose, HostCall::ScriptPropose]
            .map(|call| (call, 1))
            .into(),
        ..ended(200)
    };
    let denied = |capabilities: &[Capability]| Invocation {
        denied: capabilities
            .iter()
            .fold(BTreeMap::new(), |mut all, capability| {
                *all.entry(*capability).or_default() += 1;
                all
            }),
        ..ended(200)
    };
    let (propose, scripts) = (Capability::ProposeResponses, Capability::AddScripts);
    let mut samples: Vec<_> = events(false)
        .into_iter()
        .map(|event| {
            let name = format!("proposes when it handles {}", event.name().as_str());
            ProposalSample {
                call: handling(event),
                ..sample(&name, "", &both(-1), out_of_phase.clone())
            }
        })
        .collect();
    samples.push(ProposalSample {
        call: told(EventName::ResponseSent),
        ..sample(
            "proposes when a plugin tells of something after an answer was sent",
            "",
            &both(-1),
            out_of_phase.clone(),
        )
    });
    samples.push(ProposalSample {
        module: module(EntryPoint::Start, 1, "", &both(-1)),
        call: Call::start(&InvocationLimits::STANDARD),
        ..sample("proposes when the server starts", "", "", out_of_phase)
    });
    samples.push(ProposalSample {
        granted: Vec::new(),
        ..sample(
            "proposes without a grant",
            "",
            &both(-2),
            denied(&[propose, scripts]),
        )
    });
    samples.push(ProposalSample {
        granted: vec![scripts],
        ..sample(
            "may add scripts, but not propose",
            "",
            &both(-2),
            denied(&[propose, propose]),
        )
    });
    samples.push(ProposalSample {
        granted: vec![propose],
        proposed: vec![(HostCall::ResponsePropose, String::new())],
        ..sample(
            "may propose, but not add scripts",
            "",
            &(gives("response", 0, 0, 0) + &gives("script", 0, 0, -2)),
            denied(&[scripts]),
        )
    });
    samples
}

fn faulty() -> Vec<ProposalSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    ["response", "script"]
        .into_iter()
        .flat_map(|name| {
            let outside = gives(name, 65_530, 7, 0);
            let no_text = gives(name, 0, 1, 0);
            let nothing = gives(name, 0, 0, 0);
            [
                sample(
                    "proposes from outside its memory",
                    "",
                    &outside,
                    fault("outside its memory"),
                ),
                sample(
                    "proposes bytes that are no text",
                    "\\ff",
                    &no_text,
                    fault("not UTF-8"),
                ),
                ProposalSample {
                    module: module(EntryPoint::Event, 0, "", &nothing),
                    ..sample("proposes without a memory", "", "", fault("no memory"))
                },
            ]
        })
        .collect()
}

/// Checks `surroundings`, which take proposals before the page is made, and to which nothing was
/// proposed yet.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(surroundings: &mut impl Surroundings) -> Result<(), String> {
    let mut propose = |json: &str| surroundings.propose(HostCall::ResponsePropose, json.as_bytes());
    let malformed: Vec<_> = (0..ProposalLimits::PROPOSALS)
        .map(|_| propose("no proposal"))
        .collect();
    let taken: Vec<_> = (0..ProposalLimits::PROPOSALS)
        .map(|_| propose(HEADER))
        .collect();
    let more = propose(HEADER);
    let script = surroundings.propose(HostCall::ScriptPropose, HEADER.as_bytes());
    verdict(
        "Surroundings",
        [
            (
                malformed
                    .iter()
                    .all(|one| *one == Err(ProposalRefusal::Malformed)),
                "what is no proposal must be refused as that, and not count",
            ),
            (
                taken.iter().all(Result::is_ok),
                "as many proposals as a handler may make must be taken",
            ),
            (
                more == Err(ProposalRefusal::TooMany) && script.is_err(),
                "one proposal more must be refused",
            ),
        ],
    )
}
