//! The conformance suite of the `Surroundings` port, and the handlers of routes that every
//! `Sandbox` must run alike in the surroundings [`here`].

use std::collections::BTreeMap;

use application::extensions::{Call, Invocation, LookupRefusal, RouteCall, Surroundings};
use domain::address::Address;
use domain::content::{ContentChange, ContentKind};
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, HostCall, InvocationLimits, Need,
};
use domain::plugin_event::EmitRefusal;
use domain::proposal::ProposalRefusal;
use domain::repository::CommitId;
use domain::service::CallRefusal;
use domain::theme::{AnswerLimits, LookupLimits};

use super::verdict;
use crate::fakes::FakeSurroundings;
use crate::packages::modules;

/// A lookup that [`check`] asks, and [`here`] has an answer to.
pub const LOOKUP: &str = r#"{"item":"/a/"}"#;
/// A lookup that [`here`] refuses, as on a site without a search.
const OFF: &str = r#"{"words":"a"}"#;
/// A lookup that [`here`] refuses, as while too many others are searching.
const BUSY: &str = r#"{"words":"b"}"#;
/// The asset that the surroundings under test must have.
pub const ASSET: &str = "site.css";

const FOUND: &str = r#"{"title":"A"}"#;
const ADDRESS: &str = "/assets/site.css?v=0123456789abcdef";
const REQUEST: &str = r#"{"path":"/"}"#;
const HERE: &str = r#"{"kind":"home"}"#;

/// The surroundings of [`route_samples`].
#[must_use]
pub fn here() -> FakeSurroundings {
    FakeSurroundings::default()
        .finding(LOOKUP, FOUND)
        .asset_at(ASSET, ADDRESS)
        .refusing_lookup(OFF, LookupRefusal::NoSearch)
        .refusing_lookup(BUSY, LookupRefusal::Busy)
}

/// Checks `surroundings`, which nothing was asked yet, and which have the asset [`ASSET`].
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(surroundings: &mut impl Surroundings) -> Result<(), String> {
    let asset = surroundings.asset(ASSET).map(str::to_owned);
    let bad = surroundings.find(b"no lookup").map(str::to_owned);
    let mut ask = || surroundings.find(LOOKUP.as_bytes()).map(str::to_owned);
    let answers: Vec<_> = (0..LookupLimits::LOOKUPS).map(|_| ask()).collect();
    let more = ask();
    let again = surroundings.asset(ASSET).map(str::to_owned);
    let proposal = br#"{"status":410}"#;
    let proposed = surroundings.propose(HostCall::ResponsePropose, proposal);
    let emitted = surroundings.emit(super::emitting::EVENT.as_bytes());
    let called = surroundings.call_service(super::calling::HEAD.as_bytes(), b"");
    verdict(
        "Surroundings",
        [
            (
                matches!(bad, Err(LookupRefusal::Bad(_))),
                "what is no lookup must be refused as that, and not count",
            ),
            (
                answers.iter().all(|answer| {
                    answer
                        .as_ref()
                        .is_ok_and(|json| serde_json::from_str::<serde_json::Value>(json).is_ok())
                }),
                "as many lookups as a call may ask must be answered in JSON",
            ),
            (
                answers
                    .windows(2)
                    .all(|pair| matches!(pair, [a, b] if a == b)),
                "the same lookup must have the same answer",
            ),
            (
                more == Err(LookupRefusal::Enough),
                "one lookup more must be refused",
            ),
            (
                asset
                    .as_ref()
                    .is_some_and(|address| address.starts_with("/assets/")),
                "an asset must have its address below /assets/",
            ),
            (asset == again, "an asset must keep its address"),
            (
                surroundings.asset("no such asset").is_none(),
                "an asset that the theme does not have must have no address",
            ),
            (
                surroundings.message().is_empty(),
                "a theme must not get a message",
            ),
            (
                proposed == Err(ProposalRefusal::TooLate),
                "a theme must not be able to propose anything",
            ),
            (
                emitted == Err(EmitRefusal::NotDeclared),
                "a theme must not be able to emit anything",
            ),
            (
                called == Err(CallRefusal::Service),
                "a theme must not be able to call a service",
            ),
        ],
    )
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteSample {
    /// What it does.
    pub name: &'static str,
    /// Its module.
    pub module: Vec<u8>,
    /// Where the host calls it.
    pub entry: EntryPoint,
    /// The event that it handles, if that is not one of a request.
    pub event: Option<Event>,
    /// Whether it may read content.
    pub granted: bool,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
}

impl RouteSample {
    /// The call of it.
    #[must_use]
    pub fn call(&self) -> Call {
        let limits = InvocationLimits::STANDARD;
        match self.entry {
            EntryPoint::Route => Call::route(route(), &limits),
            EntryPoint::Endpoint => super::answering::asked(),
            EntryPoint::Event => {
                let request = || Event::request("GET", "/a/", None, None, &[]);
                let event = self.event.clone().unwrap_or_else(request);
                Call::event(event, limits.work, limits.time)
            }
            _ => Call::start(&limits),
        }
    }

    /// Its access.
    #[must_use]
    pub fn access(&self) -> Access {
        content_access(self.granted)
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
            && result.answer == self.expected.answer
            && result.denied == self.expected.denied
            && result.out_of_phase == self.expected.out_of_phase
    }
}

/// The request that the samples answer: that of route number 1.
#[must_use]
pub fn route() -> RouteCall {
    RouteCall {
        number: 1,
        request: REQUEST.to_owned(),
        found: HERE.to_owned(),
    }
}

/// The access of an extension that requests to read content, and does or does not get it.
#[must_use]
pub fn content_access(granted: bool) -> Access {
    let requests = BTreeMap::from([(Capability::ReadContent, Need::Optional)]);
    let grants = granted.then_some(Capability::ReadContent);
    Access::decide(&requests, &grants.into_iter().collect()).unwrap_or_default()
}

/// A module whose `entry` runs `body`. Its memory of `pages` has [`LOOKUP`] at 0, [`ASSET`] at 100,
/// a byte that is no UTF-8 at 200, [`OFF`] at 300, and [`BUSY`] at 400.
fn module(entry: EntryPoint, pages: u32, body: &str) -> Vec<u8> {
    let quoted = |text: &str| text.replace('"', "\\\"");
    let memory = if pages == 0 {
        String::new()
    } else {
        format!(
            r#"(memory (export "memory") {pages}) (data (i32.const 0) "{}")
               (data (i32.const 100) "{ASSET}") (data (i32.const 200) "\ff")
               (data (i32.const 300) "{}") (data (i32.const 400) "{}")"#,
            quoted(LOOKUP),
            quoted(OFF),
            quoted(BUSY)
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
            (import "whispercms:theme" "request" (func $request (type $two)))
            (import "whispercms:theme" "found" (func $found (type $two)))
            (import "whispercms:theme" "asset"
                (func $asset (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:theme" "answer" (func $answer (type $two)))
            (import "whispercms:content" "find" (func $find (type $two)))
            (import "whispercms:content" "read" (func $read (type $two)))
            (import "whispercms:events" "read" (func $event (type $two)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} (local $i i32) {body}))"#,
        entry.export()
    ))
}

/// The call of `$name` with `arguments`, which must give `result`, or trap.
fn gives(name: &str, arguments: &[i32], result: i32) -> String {
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| format!("(i32.const {argument})"))
        .collect();
    let arguments = arguments.join(" ");
    format!("(call $is (call ${name} {arguments}) (i32.const {result}))")
}

/// The handlers that every sandbox must run alike in the surroundings [`here`]: each function of
/// `whispercms:theme` and `whispercms:content` with each of its results
/// (specs/025-theme-runtime contracts/host-interface.md), and those of the latter also in the handlers of
/// plugins (specs/038-sitemaps-discovery contracts/host-interface.md).
#[must_use]
pub fn route_samples() -> Vec<RouteSample> {
    [
        answering(),
        vec![unsearched()],
        refused(),
        faulty(),
        plugins(),
    ]
    .concat()
}

/// Events of the server, whose handlers may look for content as those of a request may.
fn system_events() -> impl Iterator<Item = Event> {
    let commit = CommitId::parse(&"a".repeat(40)).ok();
    let address = Address::home();
    let changed = Event::changed(&[ContentChange::published(ContentKind::Page, address)]);
    let system = commit.map(|commit| [Event::started(&commit), Event::stopping(&commit)]);
    system.into_iter().flatten().chain(changed)
}

/// Handlers of plugins that look for content: when an event of a request or of the server is handled, and at an
/// endpoint.
fn plugins() -> Vec<RouteSample> {
    let end = Invocation::ended(Ending::Completed);
    let size = |text: &str| i32::try_from(text.len()).unwrap_or_default();
    let find = gives("find", &[0, size(LOOKUP)], size(FOUND));
    let reads = gives("read", &[1_000, 100], 0)
        + &find
        + &gives("read", &[1_000, 1], size(FOUND))
        + &gives("read", &[1_000, 100], size(FOUND))
        // The answer is where it was asked for, and nowhere else.
        + "(call $is (i32.load8_u (i32.const 1000)) (i32.const 123))"
        + &gives("find", &[300, size(OFF)], -4)
        + &gives("find", &[400, size(BUSY)], -5);
    let more = format!(
        "(loop {find} (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if 0 (i32.lt_u (local.get $i) (i32.const {}))))
         {}",
        LookupLimits::LOOKUPS,
        gives("find", &[0, size(LOOKUP)], -3)
    );
    let denied = gives("find", &[0, 0], -2) + &gives("read", &[0, 0], -2);
    let wrong = gives("find", &[100, 8], 0);
    let samples = |(entry, event): (EntryPoint, Option<Event>)| {
        let sample = |name: &'static str, body: &str, expected: Invocation| RouteSample {
            name,
            module: module(entry, 1, body),
            entry,
            event: event.clone(),
            granted: true,
            expected,
        };
        let worked = |work| Invocation {
            work,
            ..end.clone()
        };
        let fault = Invocation::ended(Ending::Fault {
            reason: "cannot be asked".to_owned(),
        });
        [
            sample("looks up an item for a plugin", &reads, worked(30_000)),
            sample(
                "looks up more for a plugin than a call may",
                &more,
                worked(210_000),
            ),
            RouteSample {
                granted: false,
                ..sample(
                    "looks up what a plugin may not read",
                    &denied,
                    Invocation {
                        denied: BTreeMap::from([(Capability::ReadContent, 2)]),
                        ..end.clone()
                    },
                )
            },
            sample("asks what is no lookup for a plugin", &wrong, fault),
        ]
    };
    let of_requests = [EntryPoint::Event, EntryPoint::Endpoint].map(|entry| (entry, None));
    let of_server = system_events().map(|event| (EntryPoint::Event, Some(event)));
    { of_requests.into_iter().chain(of_server) }
        .flat_map(samples)
        .collect()
}

/// A sample in a route, with a memory of one page.
fn sample(name: &'static str, body: &str, expected: Invocation) -> RouteSample {
    RouteSample {
        name,
        module: module(EntryPoint::Route, 1, body),
        entry: EntryPoint::Route,
        event: None,
        granted: true,
        expected,
    }
}

/// The end of a handler that answered `answer`, and did `work` at least.
fn answered(answer: &[u8], work: u64) -> Invocation {
    Invocation {
        work,
        answer: Some(answer.to_vec()),
        ..Invocation::ended(Ending::Completed)
    }
}

/// A handler that searches where it cannot.
fn unsearched() -> RouteSample {
    let size = |text: &str| i32::try_from(text.len()).unwrap_or_default();
    sample(
        "searches where it cannot",
        &[
            gives("find", &[300, size(OFF)], -4),
            gives("find", &[400, size(BUSY)], -5),
            // It has what the last answer gave.
            gives("read", &[0, 0], 0),
        ]
        .concat(),
        Invocation {
            work: 20_000,
            ..Invocation::ended(Ending::Completed)
        },
    )
}

/// Handlers that get what they ask for.
fn answering() -> Vec<RouteSample> {
    let end = Invocation::ended(Ending::Completed);
    let size = |text: &str| i32::try_from(text.len()).unwrap_or_default();
    // Copies `text` with `$name`, and answers with the copy.
    let copy = |name: &str, first: &[i32], text: &str| {
        gives(name, &[first, &[1_000, size(text)]].concat(), size(text))
            + &gives("answer", &[1_000, size(text)], 0)
    };
    let find = gives("find", &[0, size(LOOKUP)], size(FOUND));
    let large = AnswerLimits::BYTES + 1;
    vec![
        sample(
            "gets the number of its route and the length of the request",
            "(call $is (local.get $number) (i32.const 1))
             (call $is (local.get $length) (call $request (i32.const 0) (i32.const 0)))",
            end.clone(),
        ),
        sample(
            "reads the request",
            &copy("request", &[], REQUEST),
            answered(REQUEST.as_bytes(), 200),
        ),
        sample(
            "reads what was found",
            &copy("found", &[], HERE),
            answered(HERE.as_bytes(), 200),
        ),
        sample(
            "reads with too little room",
            &[
                gives("request", &[1_000, size(REQUEST) - 1], size(REQUEST)),
                gives("found", &[1_000, 0], size(HERE)),
                gives("asset", &[100, 8, 1_000, 5], size(ADDRESS)),
                find.clone(),
                gives("read", &[1_000, 1], size(FOUND)),
                gives("answer", &[1_000, 4], 0),
            ]
            .concat(),
            answered(&[0; 4], 10_600),
        ),
        sample(
            "reads the address of an asset",
            &copy("asset", &[100, 8], ADDRESS),
            answered(ADDRESS.as_bytes(), 200),
        ),
        sample(
            "asks for an asset that there is not",
            &gives("asset", &[100, 3, 1_000, 100], -3),
            end.clone(),
        ),
        sample(
            "looks up an item",
            &(gives("read", &[1_000, 100], 0) + &find + &copy("read", &[], FOUND)),
            answered(FOUND.as_bytes(), 10_400),
        ),
        sample(
            "looks up more than a call may",
            &format!(
                "(loop {find} (local.set $i (i32.add (local.get $i) (i32.const 1)))
                    (br_if 0 (i32.lt_u (local.get $i) (i32.const {}))))
                 {}",
                LookupLimits::LOOKUPS,
                gives("find", &[0, size(LOOKUP)], -3)
            ),
            Invocation {
                work: 210_000,
                ..end.clone()
            },
        ),
        sample("gives no answer", "", end),
        sample(
            "answers twice",
            &(gives("answer", &[0, 5], 0) + &gives("answer", &[100, 8], 0)),
            answered(ASSET.as_bytes(), 200),
        ),
        RouteSample {
            module: module(
                EntryPoint::Route,
                32,
                &gives(
                    "answer",
                    &[1_000, i32::try_from(large + 99).unwrap_or(0)],
                    0,
                ),
            ),
            ..sample(
                "gives a larger answer than it may",
                "",
                answered(&vec![0; large], 32_768),
            )
        },
    ]
}

/// Handlers that ask for what they may not have.
fn refused() -> Vec<RouteSample> {
    let end = Invocation::ended(Ending::Completed);
    let all = |result| {
        let two = ["request", "found", "answer", "find", "read"];
        two.map(|name| gives(name, &[0, 0], result)).concat()
            + &gives("asset", &[0, 0, 0, 0], result)
    };
    vec![
        RouteSample {
            granted: false,
            ..sample(
                "looks up what it may not read",
                &(gives("find", &[0, 0], -2) + &gives("read", &[0, 0], -2)),
                Invocation {
                    denied: BTreeMap::from([(Capability::ReadContent, 2)]),
                    ..end.clone()
                },
            )
        },
        RouteSample {
            module: module(EntryPoint::Start, 1, &all(-1)),
            entry: EntryPoint::Start,
            ..sample(
                "answers when the server starts",
                "",
                Invocation {
                    out_of_phase: [
                        HostCall::ThemeRequest,
                        HostCall::ThemeFound,
                        HostCall::ThemeAsset,
                        HostCall::ThemeAnswer,
                        HostCall::ContentFind,
                        HostCall::ContentRead,
                    ]
                    .map(|call| (call, 1))
                    .into(),
                    ..end.clone()
                },
            )
        },
        sample(
            "reads an event in a route",
            &gives("event", &[0, 0], -1),
            Invocation {
                out_of_phase: BTreeMap::from([(HostCall::EventsRead, 1)]),
                ..end
            },
        ),
    ]
}

/// Handlers that end in a fault.
fn faulty() -> Vec<RouteSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    let outside = "outside its memory";
    let mut samples: Vec<_> = [
        ("request", vec![65_530, 100]),
        ("found", vec![-1, 1]),
        ("answer", vec![65_530, 7]),
        ("find", vec![70_000, 0]),
        ("read", vec![16, -1]),
        ("asset", vec![65_530, 7, 0, 0]),
        ("asset", vec![100, 8, 65_530, 100]),
    ]
    .iter()
    .map(|(name, arguments)| {
        let name_of = "gives an address outside its memory";
        sample(name_of, &gives(name, arguments, 0), fault(outside))
    })
    .collect();
    samples.push(sample(
        "asks what is no lookup",
        &gives("find", &[100, 8], 0),
        fault("cannot be asked"),
    ));
    samples.push(sample(
        "names an asset in bytes that are no text",
        &gives("asset", &[200, 1, 0, 0], 0),
        fault("not UTF-8"),
    ));
    let without = ["request", "answer", "find"].map(|name| gives(name, &[0, 0], 0));
    let asset = gives("asset", &[0, 0, 0, 0], 0);
    samples.extend(without.into_iter().chain([asset]).map(|body| RouteSample {
        module: module(EntryPoint::Route, 0, &body),
        ..sample("has no memory", "", fault("no memory"))
    }));
    samples
}
