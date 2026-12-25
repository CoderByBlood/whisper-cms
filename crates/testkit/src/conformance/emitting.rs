//! The handlers of events that emit events of their own, which every `Sandbox` must run alike in
//! the surroundings [`here`], and the rules of `Surroundings` that take such events
//! (specs/081-plugin-events contracts/host-interface.md).

use std::collections::BTreeMap;

use application::extensions::{Call, During, Invocation, Surroundings};
use domain::content::ContentKind;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, HostCall, InvocationLimits, Need,
};
use domain::plugin_event::{
    Declaration, Emission, EmitLimits, EmitRefusal, EventShape, LocalEventName, PluginEvent,
};
use domain::policy::ExtensionId;
use domain::repository::CommitId;

use super::verdict;
use crate::fakes::FakeSurroundings;
use crate::packages::modules;

/// An event that [`check`] emits, which the surroundings under test must have declared.
pub const EVENT: &str = r#"{"event":"viewed","data":{}}"#;

/// The surroundings of [`emission_samples`]: they take every event but one that is the name of a
/// refusal.
#[must_use]
pub fn here() -> FakeSurroundings {
    EmitRefusal::ALL
        .iter()
        .fold(FakeSurroundings::default().taking(), |here, refusal| {
            here.refusing_event(refusal.as_str(), *refusal)
        })
}

/// The event `viewed` of `acme/shop`, without values.
fn viewed() -> Option<PluginEvent> {
    let name = LocalEventName::new("viewed").into_iter();
    let declared = name.map(|name| (name, Declaration::default()));
    let emission = Emission::parse(EVENT.as_bytes(), &declared.collect()).ok();
    let shop = ExtensionId::parse("acme/shop").ok();
    emission
        .zip(shop)
        .map(|(emission, shop)| emission.for_subscriber(&shop, &EventShape::default()))
}

/// The handling of an event of a plugin that was emitted `during` something, with the limits of an
/// invocation.
#[must_use]
pub fn told(during: impl Into<During>) -> Call {
    let limits = InvocationLimits::STANDARD;
    viewed().map_or(Call::start(&limits), |event| {
        Call::plugin_event(event, during, limits.work, limits.time)
    })
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmissionSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// Whether it may emit events.
    pub granted: bool,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
    /// The events that its surroundings must have got.
    pub emitted: Vec<String>,
}

impl EmissionSample {
    /// Its access: it asks to emit events, and can do without.
    #[must_use]
    pub fn access(&self) -> Access {
        let capability = Capability::EmitEvents;
        let requests = BTreeMap::from([(capability, Need::Optional)]);
        let grants = self.granted.then_some(capability).into_iter().collect();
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
            && result.not_emitted == self.expected.not_emitted
            && around.emitted() == self.emitted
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
        "(param $number i32) (param $length i32)"
    };
    modules::text(&format!(
        r#"(module
            (import "whispercms:plugin-events" "emit"
                (func $emit (param i32 i32) (result i32)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The emission of `length` bytes at `address`, which must give `result`, or trap.
fn gives(address: usize, length: usize, result: i32) -> String {
    format!(
        "(call $is (call $emit (i32.const {address}) (i32.const {length})) (i32.const {result}))"
    )
}

/// The handling of `event` with the limits of an invocation.
fn handling(event: Event) -> Call {
    let limits = InvocationLimits::STANDARD;
    Call::event(event, limits.work, limits.time)
}

/// A handler of a request that may emit, with a memory of one page.
fn sample(name: &str, data: &str, body: &str, expected: Invocation) -> EmissionSample {
    EmissionSample {
        name: name.to_owned(),
        module: module(EntryPoint::Event, 1, data, body),
        call: handling(Event::request("GET", "/", None, None, &[])),
        granted: true,
        expected,
        emitted: Vec::new(),
    }
}

/// The end of a handler that came to its end after `work` at least.
fn ended(work: u64) -> Invocation {
    Invocation {
        work,
        ..Invocation::ended(Ending::Completed)
    }
}

/// The handlers: `emit` with each of its results, during every event, and at the start.
#[must_use]
pub fn emission_samples() -> Vec<EmissionSample> {
    [taken(), refused(), not_allowed(), faulty()].concat()
}

/// Every event of WhisperCMS.
pub(super) fn events() -> [Event; 6] {
    let commit = CommitId::from_bytes([1; 20]);
    [
        Event::request("GET", "/", None, None, &[]),
        Event::content(&ContentKind::Post, "/a/"),
        Event::answering(200, None, &[]),
        Event::sent(200, None, 0, true, 0),
        Event::started(&commit),
        Event::stopping(&commit),
    ]
}

fn taken() -> Vec<EmissionSample> {
    let mut samples: Vec<_> = events()
        .into_iter()
        .map(|event| {
            let name = format!("emits when it handles {}", event.name().as_str());
            EmissionSample {
                call: handling(event),
                emitted: vec![EVENT.to_owned()],
                ..sample(&name, EVENT, &gives(0, EVENT.len(), 0), ended(100))
            }
        })
        .collect();
    let most = EmitLimits::BYTES;
    samples.push(EmissionSample {
        module: module(EntryPoint::Event, 4, "", &gives(0, most + 100, 0)),
        // One byte more tells that it is too large.
        emitted: vec!["\0".repeat(most + 1)],
        ..sample(
            "emits more bytes than the host reads",
            "",
            "",
            ended(most as u64 / 32),
        )
    });
    samples
}

fn refused() -> Vec<EmissionSample> {
    let refusals = EmitRefusal::ALL.iter();
    refusals
        .map(|refusal| {
            let text = refusal.as_str();
            EmissionSample {
                emitted: vec![text.to_owned(); 2],
                ..sample(
                    &format!("emits what is refused as {text}"),
                    text,
                    &gives(0, text.len(), refusal.number()).repeat(2),
                    Invocation {
                        not_emitted: BTreeMap::from([(*refusal, 2)]),
                        ..ended(200)
                    },
                )
            }
        })
        .collect()
}

fn not_allowed() -> Vec<EmissionSample> {
    let out_of_phase = Invocation {
        out_of_phase: BTreeMap::from([(HostCall::EventsEmit, 1)]),
        ..ended(100)
    };
    let is_seven = format!(
        "(call $is (local.get $number) (i32.const 7)) {}",
        gives(0, 0, -1)
    );
    let mut samples: Vec<_> = EventName::ALL
        .iter()
        .map(|during| {
            let name = format!("emits when a plugin tells of something during {during}");
            EmissionSample {
                call: told(*during),
                ..sample(&name, "", &is_seven, out_of_phase.clone())
            }
        })
        .collect();
    samples.push(EmissionSample {
        module: module(EntryPoint::Start, 1, "", &gives(0, 0, -1)),
        call: Call::start(&InvocationLimits::STANDARD),
        ..sample("emits when the server starts", "", "", out_of_phase)
    });
    samples.push(EmissionSample {
        granted: false,
        ..sample(
            "emits without a grant",
            "",
            &gives(0, 0, -2),
            Invocation {
                denied: BTreeMap::from([(Capability::EmitEvents, 1)]),
                ..ended(100)
            },
        )
    });
    samples
}

fn faulty() -> Vec<EmissionSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    vec![
        sample(
            "emits from outside its memory",
            "",
            &gives(65_530, 7, 0),
            fault("outside its memory"),
        ),
        sample(
            "emits bytes that are no text",
            "\\ff",
            &gives(0, 1, 0),
            fault("not UTF-8"),
        ),
        EmissionSample {
            module: module(EntryPoint::Event, 0, "", &gives(0, 0, 0)),
            ..sample("emits without a memory", "", "", fault("no memory"))
        },
    ]
}

/// Checks `surroundings`, which have declared [`EVENT`], and to which nothing was emitted yet.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(surroundings: &mut impl Surroundings) -> Result<(), String> {
    let mut emit = |json: &str| surroundings.emit(json.as_bytes());
    let malformed: Vec<_> = (0..EmitLimits::EVENTS).map(|_| emit("no event")).collect();
    let taken: Vec<_> = (0..EmitLimits::EVENTS).map(|_| emit(EVENT)).collect();
    let more = emit(EVENT);
    verdict(
        "Surroundings",
        [
            (
                malformed
                    .iter()
                    .all(|one| *one == Err(EmitRefusal::Malformed)),
                "what is no event must be refused as that, and not count",
            ),
            (
                taken.iter().all(Result::is_ok),
                "as many events as a handler may emit must be taken",
            ),
            (
                more == Err(EmitRefusal::TooMany),
                "one event more must be refused",
            ),
        ],
    )
}
