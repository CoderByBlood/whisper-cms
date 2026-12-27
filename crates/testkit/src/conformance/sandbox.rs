//! The conformance suite of the `Sandbox` port.

use std::collections::BTreeMap;
use std::time::Duration;

use application::extensions::{
    Call, Invocation, LineLevel, LogLine, NoSurroundings, Occurrence, Sandbox,
};
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, HostCall, InvocationLimits, Need,
};

use super::answering::{self, answer_samples};
use super::calling::{self, call_samples};
use super::configured::{SettingsSample, settings_samples};
use super::deciding::decision_samples;
use super::emitting::{self, emission_samples, told};
use super::proposing::{self, proposal_samples};
use super::surroundings::{here, route, route_samples};
use super::verdict;
use crate::attackers::{Expected, hostile_handlers};
use crate::packages::modules;

/// The modules that [`check`] runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samples {
    /// Has no entry point, and nothing else.
    pub silent: Vec<u8>,
    /// Writes the line `hello` as information when the server starts.
    pub writing: Vec<u8>,
    /// Does what WebAssembly does not allow when the server starts.
    pub faulty: Vec<u8>,
    /// Never comes to its end when the server starts.
    pub endless: Vec<u8>,
    /// Is no module.
    pub broken: Vec<u8>,
    /// Writes the data of each event as information ([`modules::echoing`]).
    pub echoing: Vec<u8>,
    /// Reads each event with room for 1 byte, and writes `untouched` if it got the event's length.
    pub cramped: Vec<u8>,
    /// Reads each event into room that ends outside its memory.
    pub outside: Vec<u8>,
    /// Reads each event, with no room, at an address outside its memory.
    pub beyond: Vec<u8>,
    /// Reads when the server starts, and writes `out of phase` if that gives `-1`.
    pub early: Vec<u8>,
    /// Reads each event, and does nothing else.
    pub reader: Vec<u8>,
    /// Never comes to its end when it handles an event.
    pub spinning: Vec<u8>,
}

/// A module that imports `read` and `write`, has `data` at 0 in its memory, and runs `body` as its
/// function `export`, which gets `parameters`.
fn reading(export: &str, parameters: &str, data: &str, body: &str) -> Vec<u8> {
    modules::text(&format!(
        r#"(module
            (import "whispercms:events" "read" (func $read (param i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "{data}")
            (func (export "{export}") {parameters} {body}))"#
    ))
}

/// A handler of events that runs `body`, with `data` at 0 in its memory.
fn handler(data: &str, body: &str) -> Vec<u8> {
    reading(
        "whispercms_event",
        "(param $event i32) (param $length i32)",
        data,
        body,
    )
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            silent: modules::small(),
            writing: modules::writing(1, "hello"),
            faulty: modules::text("(module (func (export \"whispercms_start\") unreachable))"),
            endless: modules::text("(module (func (export \"whispercms_start\") (loop br 0)))"),
            broken: b"nothing".to_vec(),
            echoing: modules::echoing(1),
            cramped: handler(
                "untouched",
                "(if (i32.ne (call $read (i32.const 0) (i32.const 1)) (local.get $length))
                    (then unreachable))
                 (drop (call $write (i32.const 1) (i32.const 0) (i32.const 9)))",
            ),
            outside: handler("", "(drop (call $read (i32.const 65530) (i32.const 100)))"),
            beyond: handler("", "(drop (call $read (i32.const 70000) (i32.const 0)))"),
            early: reading(
                "whispercms_start",
                "",
                "out of phase",
                "(if (i32.eq (call $read (i32.const 0) (i32.const 100)) (i32.const -1))
                    (then (drop (call $write (i32.const 1) (i32.const 0) (i32.const 12)))))",
            ),
            reader: handler("", "(drop (call $read (i32.const 0) (i32.const 65536)))"),
            spinning: handler("", "(loop br 0)"),
        }
    }
}

/// The access of an extension that requests to write to the log, and does or does not get it.
#[must_use]
pub fn log_access(granted: bool) -> Access {
    let requests = BTreeMap::from([(Capability::Log, Need::Optional)]);
    let grants = granted.then_some(Capability::Log).into_iter().collect();
    Access::decide(&requests, &grants).unwrap_or_default()
}

/// The events that [`check`] gives to handlers: a small one, and one of 3,000 bytes more.
#[must_use]
pub fn events() -> [Event; 2] {
    [
        Event::request("GET", "/", None, None, &[]),
        Event::request("GET", &"/a".repeat(1_500), None, None, &[]),
    ]
}

/// The handling of `event` with the limits of an invocation.
fn handling(event: &Event) -> Call {
    let limits = InvocationLimits::STANDARD;
    Call::event(event.clone(), limits.work, limits.time)
}

/// What `call` of `module` gave, run twice with the access of [`log_access`]: the first result, if
/// the module was accepted and both gave the same, or the time ran out.
fn twice(sandbox: &impl Sandbox, module: &[u8], call: &Call, granted: bool) -> Option<Invocation> {
    twice_with(sandbox, module, call, &log_access(granted))
}

/// As [`twice`], with `access`.
fn twice_with(
    sandbox: &impl Sandbox,
    module: &[u8],
    call: &Call,
    access: &Access,
) -> Option<Invocation> {
    sandbox.prepare(module).ok().and_then(|module| {
        let once = || sandbox.run(&module, call, access, &mut NoSurroundings);
        let (first, second) = (once(), once());
        let late = [&first, &second].map(|one| one.ending == Ending::OutOfTime);
        // Time, unlike work, may run out on one machine and not on another.
        (first == second || late.contains(&true)).then_some(first)
    })
}

/// The line `text` as information.
fn line(text: &str) -> LogLine {
    LogLine {
        level: LineLevel::Info,
        text: text.to_owned(),
    }
}

/// Checks through the port only that each of [`Samples::default`] ends as it must, each time.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(sandbox: &impl Sandbox) -> Result<(), String> {
    let failures: Vec<String> = [
        starts(sandbox),
        events_are_read(sandbox),
        withstands(sandbox),
        routes(sandbox),
        proposals(sandbox),
        emissions(sandbox),
        decisions(sandbox),
        endpoints(sandbox),
        services(sandbox),
        settings(sandbox),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    // A closure, which only a sandbox that fails calls.
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| failures.join("\n"))
}

/// The rules of `whispercms_start` (specs/021-extension-sandbox-host).
fn starts(sandbox: &impl Sandbox) -> Result<(), String> {
    let samples = Samples::default();
    let start = Call::start(&InvocationLimits::STANDARD);
    let run = |module: &[u8], granted| twice(sandbox, module, &start, granted);
    let ending = |module: &[u8]| run(module, true).map(|result| result.ending);
    let writing = run(&samples.writing, true);
    let denied = run(&samples.writing, false);
    let early = run(&samples.early, true);
    verdict(
        "Sandbox",
        [
            (
                run(&samples.silent, true) == Some(Invocation::ended(Ending::Completed)),
                "a module without the entry point must come to its end without any work",
            ),
            (
                writing.as_ref().is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines == [line("hello")]
                        && result.denied.is_empty()
                }),
                "a line of an extension that may write must be given back",
            ),
            (
                denied.as_ref().is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines.is_empty()
                        && result.denied == BTreeMap::from([(Capability::Log, 1)])
                }),
                "a line of an extension that may not write must be denied and counted",
            ),
            (
                matches!(ending(&samples.faulty), Some(Ending::Fault { .. })),
                "a fault must end the invocation as one",
            ),
            (
                matches!(
                    ending(&samples.endless),
                    Some(Ending::OutOfWork | Ending::OutOfTime)
                ),
                "a module that never ends must be stopped",
            ),
            (
                sandbox.prepare(&samples.broken).is_err(),
                "what is no module must not be accepted",
            ),
            (
                early.is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines == [line("out of phase")]
                        && result.out_of_phase == BTreeMap::from([(HostCall::EventsRead, 1)])
                }),
                "reading at the start must give -1 and be counted, and no failure",
            ),
        ],
    )
}

/// The rules of `whispercms_event` and `read` (specs/022-event-bus-phases research R4, R8).
fn events_are_read(sandbox: &impl Sandbox) -> Result<(), String> {
    let samples = Samples::default();
    let [small, large] = events();
    let run = |module: &[u8], event: &Event| twice(sandbox, module, &handling(event), true);
    let ending =
        |module: &[u8], call: &Call| twice(sandbox, module, call, true).map(|result| result.ending);
    let reads = [&small, &large].map(|event| run(&samples.reader, event));
    let [small_work, large_work] = reads.map(|read| {
        read.filter(|read| read.ending == Ending::Completed)
            .map_or(0, |read| read.work)
    });
    let plugin = told(EventName::RequestReceived);
    let bytes = (large.data().len() - small.data().len()) as u64;
    let spin = |work, time| ending(&samples.spinning, &Call::event(small.clone(), work, time));
    verdict(
        "Sandbox",
        [
            (
                run(&samples.echoing, &small).is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines == [line(small.data())]
                        && result.out_of_phase.is_empty()
                }),
                "a handler must read the whole data of its event",
            ),
            (
                run(&samples.cramped, &small).is_some_and(|result| {
                    result.ending == Ending::Completed && result.lines == [line("untouched")]
                }),
                "reading with too little room must give the length and copy nothing",
            ),
            (
                [&samples.outside, &samples.beyond].iter().all(|module| {
                    matches!(
                        ending(module, &handling(&small)),
                        Some(Ending::Fault { .. })
                    )
                }),
                "reading outside the memory must be a fault",
            ),
            (
                twice(sandbox, &samples.echoing, &plugin, true).is_some_and(|result| {
                    let data = plugin.event.as_ref().map(Occurrence::data);
                    result.ending == Ending::Completed
                        && Some(result.lines) == data.map(|data| vec![line(data)])
                }),
                "a handler must read the whole data of an event of a plugin",
            ),
            (
                small_work > 0 && large_work >= small_work + bytes / 32,
                "reading must cost a unit of work for each 32 bytes",
            ),
            (
                spin(100_000, Duration::from_secs(1)) == Some(Ending::OutOfWork),
                "a call must end when it has done its own work",
            ),
            (
                spin(u64::MAX, Duration::from_millis(1)) == Some(Ending::OutOfTime),
                "a call must end when its own time is over",
            ),
        ],
    )
}

/// Every hostile handler of [`hostile_handlers`] ends as it must, and only its own call: a handler
/// beside it reads as before (specs/022-event-bus-phases research R7).
fn withstands(sandbox: &impl Sandbox) -> Result<(), String> {
    let samples = Samples::default();
    let [small, _] = events();
    let limits = InvocationLimits::STANDARD;
    let all = [
        Capability::Log,
        Capability::ServeEndpoints,
        Capability::CallServices,
    ];
    let requests = all.map(|one| (one, Need::Optional)).into();
    let access = Access::decide(&requests, &all.into()).unwrap_or_default();
    let beside = || twice(sandbox, &samples.echoing, &handling(&small), true);
    let before = beside();
    let failed = hostile_handlers().into_iter().filter(|hostile| {
        let call = match hostile.entry {
            EntryPoint::Start => Call::start(&limits),
            EntryPoint::Event => handling(&small),
            EntryPoint::Route => Call::route(route(), &limits),
            EntryPoint::Endpoint => answering::asked(),
            EntryPoint::Outcome => calling::ended(0),
        };
        let ended = twice_with(sandbox, &hostile.module(), &call, &access).is_some_and(|result| {
            let held = match (hostile.expected, &result.ending) {
                (Expected::Fault(text), Ending::Fault { reason }) => reason.contains(text),
                (Expected::Stopped, ending) => {
                    matches!(ending, Ending::OutOfWork | Ending::OutOfTime)
                }
                (expected, ending) => {
                    expected == Expected::Completed && *ending == Ending::Completed
                }
            };
            held && result.work <= limits.work
        });
        !ended || beside() != before
    });
    verdict(
        "Sandbox",
        [
            (before.is_some(), "a handler must read its event"),
            (
                failed.count() == 0,
                "a hostile handler must end as it must, and end only its own call",
            ),
        ],
    )
}

/// The rules of `whispercms_route` and the functions for it (specs/025-theme-runtime
/// contracts/host-interface.md): every sample ends as it must, each time.
fn routes(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = route_samples()
        .into_iter()
        .filter(|sample| {
            let conforms = sandbox.prepare(&sample.module).is_ok_and(|module| {
                let run = || sandbox.run(&module, &sample.call(), &sample.access(), &mut here());
                let first = run();
                sample.accepts(&first) && first == run()
            });
            !conforms
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms:response` and `whispercms:script` (specs/026-plugin-response-proposals
/// contracts/host-interface.md): every sample ends as it must, each time.
fn proposals(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = proposal_samples()
        .into_iter()
        .filter(|sample| {
            let conforms = sandbox.prepare(&sample.module).is_ok_and(|module| {
                let run = || {
                    let mut around = proposing::here();
                    let result = sandbox.run(&module, &sample.call, &sample.access(), &mut around);
                    (result, around)
                };
                let first = run();
                sample.accepts(&first.0, &first.1) && first == run()
            });
            !conforms
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms:plugin-events` (specs/081-plugin-events contracts/host-interface.md):
/// every sample ends as it must, each time.
fn emissions(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = emission_samples()
        .into_iter()
        .filter(|sample| {
            let conforms = sandbox.prepare(&sample.module).is_ok_and(|module| {
                let run = || {
                    let mut around = emitting::here();
                    let result = sandbox.run(&module, &sample.call, &sample.access(), &mut around);
                    (result, around)
                };
                let first = run();
                sample.accepts(&first.0, &first.1) && first == run()
            });
            !conforms
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms:sitemap` (specs/038-sitemaps-discovery contracts/host-interface.md): every
/// sample ends as it must, each time.
fn decisions(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = decision_samples()
        .into_iter()
        .filter(|sample| {
            let found = twice_with(sandbox, &sample.module, &sample.call, &sample.access());
            !found.is_some_and(|found| sample.accepts(&found))
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms_endpoint` and `whispercms:endpoint` (specs/027-plugin-endpoints
/// contracts/host-interface.md): every sample ends as it must, each time.
fn endpoints(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = answer_samples()
        .into_iter()
        .filter(|sample| {
            let conforms = sandbox.prepare(&sample.module).is_ok_and(|module| {
                let run = || {
                    let mut around = answering::here(sample);
                    let result = sandbox.run(&module, &sample.call, &sample.access(), &mut around);
                    (result, around)
                };
                let first = run();
                sample.accepts(&first.0, &first.1) && first == run()
            });
            !conforms
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms_outcome`, `whispercms:services`, and `whispercms:services-wait`
/// (specs/028-outbound-network contracts/host-interface.md): every sample ends as it must, each time.
fn services(sandbox: &impl Sandbox) -> Result<(), String> {
    let failed: Vec<_> = call_samples()
        .into_iter()
        .filter(|sample| {
            let conforms = sandbox.prepare(&sample.module).is_ok_and(|module| {
                let run = || {
                    let mut around = sample.here.clone();
                    let result = sandbox.run(&module, &sample.call, &sample.access(), &mut around);
                    (result, around)
                };
                let first = run();
                sample.accepts(&first.0, &first.1) && first == run()
            });
            !conforms
        })
        .map(|sample| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}

/// The rules of `whispercms:settings` (specs/029-extension-configuration contracts/host-interface.md): every
/// sample ends as it must, each time, also when that of another extension ran in between.
fn settings(sandbox: &impl Sandbox) -> Result<(), String> {
    let samples = settings_samples();
    let run = |sample: &SettingsSample| {
        let module = sandbox.prepare(&sample.module).ok();
        module.map(|module| sandbox.run(&module, &sample.call, &sample.access, &mut NoSurroundings))
    };
    let first: Vec<_> = samples.iter().map(run).collect();
    let failed: Vec<_> = samples
        .iter()
        .zip(&first)
        .filter(|(sample, first)| {
            let conforms = first.as_ref().is_some_and(|first| sample.accepts(first));
            !conforms || run(sample) != **first
        })
        .map(|(sample, _)| format!("a handler that {} must end as it must", sample.name))
        .collect();
    verdict("Sandbox", failed.iter().map(|rule| (false, rule.as_str())))
}
