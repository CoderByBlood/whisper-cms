//! What random events of a hostile plugin do to those who listen to it (specs/081-plugin-events
//! SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::sync::Mutex;

use application::extensions::{Call, Invocation, Occurrence, Sandbox, SandboxError, Surroundings};
use domain::extension::{Access, Ending, HostCall};
use testkit::random_emissions::{DECLARED, USED, emission, problem};

use crate::support::packages::module;
use crate::support::telling::{ALL, Plugin, bus, counted, request};

/// As many as one handler emits here, more than it may.
const EACH: u64 = 64;

/// Runs the hostile plugin, which emits the next random events whenever it runs, and those who listen
/// to it, which do the same without asking whether they may.
#[derive(Debug, Default)]
struct Hostile(Mutex<Seen>);

#[derive(Debug, Default)]
struct Seen {
    next: u64,
    /// How many handlers run now.
    running: usize,
    /// The events that the hostile plugin handled.
    handled: u64,
    /// What each of its events was answered.
    answers: BTreeMap<&'static str, usize>,
    /// The events of plugins that anyone was told of.
    told: usize,
    problems: Vec<String>,
}

impl Sandbox for Hostile {
    type Module = Vec<u8>;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        Ok(module.to_vec())
    }

    fn run(
        &self,
        ran: &Self::Module,
        call: &Call,
        _: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation {
        let mut seen = self.0.lock().unwrap();
        if seen.running > 0 {
            seen.problems.push("a handler within another".to_owned());
        }
        seen.running += 1;
        let evil = *ran == module("acme/evil");
        if let Some(Occurrence::Plugin { event, .. }) = &call.event {
            seen.told += 1;
            seen.problems.extend(problem(event.data()));
            if evil {
                seen.problems.push("a second level".to_owned());
            }
            if call.allows(HostCall::EventsEmit) {
                seen.problems.push("a subscriber that may emit".to_owned());
            }
        } else {
            seen.handled += 1;
        }
        for _ in 0..EACH {
            let event = emission(seen.next);
            seen.next += u64::from(evil);
            let answer = match surroundings.emit(&event) {
                Ok(()) => "taken",
                Err(refusal) => refusal.as_str(),
            };
            if evil {
                *seen.answers.entry(answer).or_default() += 1;
            }
        }
        seen.running -= 1;
        Invocation::ended(Ending::Completed)
    }
}

/// Emits the events from `first` on, at least `count`, and gives how often each answer was given and
/// how many events were told of. Fails if any does what it may not.
pub fn emit(first: u64, count: u64) -> (BTreeMap<&'static str, usize>, usize) {
    let both = |own: &str, other: &str| format!("{own}\n[listens.\"{other}\"]\n{USED}");
    // Whoever listens declares the same event, so that nothing but the level stops it.
    let evil = both(DECLARED, "acme/victim:made");
    let victim = both(DECLARED, "acme/evil:made");
    let plugins = [("acme/evil", &evil), ("acme/victim", &victim)];
    let plugins = plugins.map(|(id, tables)| Plugin {
        id,
        events: if id == "acme/evil" {
            &["request.received", "content.resolved", "response.sent"]
        } else {
            &[]
        },
        tables,
        granted: &ALL,
    });
    let sandbox = Hostile::default();
    sandbox.0.lock().unwrap().next = first;
    let bus = bus(&plugins, sandbox);
    let done = || bus.sandbox().0.lock().unwrap().next >= first + count;
    while !done() {
        request(&bus);
    }
    let seen = bus.sandbox().0.lock().unwrap();
    assert_eq!(seen.problems, Vec::<String>::new(), "from {first}");
    assert_eq!(
        seen.answers.values().sum::<usize>() as u64,
        seen.handled * EACH
    );
    // On a slow machine, a handler can leave too little time for its events, which are then discarded.
    let of = |outcome| {
        counted(
            bus.metrics(),
            "whisper.events.emitted",
            ("outcome", outcome),
        )
    };
    let sent = of("sent");
    let taken = seen.answers.get("taken").copied().unwrap_or_default();
    assert_eq!(sent.to_string(), seen.told.to_string());
    assert_eq!((sent + of("discarded")).to_string(), taken.to_string());
    (seen.answers.clone(), seen.told)
}

/// The check of the test below finds what must not happen.
#[test]
fn what_is_not_declared_is_a_problem() {
    let event = |name: &str, more: &str| {
        format!(
            r#"{{"event":"{name}","data":{{"number":1.0,"texts":["a"],"whole":1,"yes":true{more}}}}}"#
        )
    };
    let made = "acme/evil:made";
    assert_eq!(problem(&event(made, "")), None);
    assert_eq!(problem(&event(made, r#","maybe":[1]"#)), None);
    for wrong in [
        event("acme/evil:other", ""),
        event(made, r#","text":"a""#),
        event(made, r#","maybe":["a"]"#),
        event(made, "").replace("true", "1"),
        event(made, "").replace(r#""whole":1,"#, ""),
        "{".to_owned(),
    ] {
        let said = problem(&wrong).unwrap();
        assert!(said.ends_with("is not what is declared"), "{said}");
    }
}

#[test]
fn nothing_but_declared_values_gets_to_a_subscriber() {
    let (answers, told) = emit(0, 20_000);
    let given: Vec<_> = answers.keys().copied().collect();
    let all = [
        "malformed",
        "not-declared",
        "taken",
        "too-large",
        "too-many",
        "values",
    ];
    assert_eq!(given, all);
    assert!(
        told > 2_000 && answers.values().all(|count| *count > 50),
        "{answers:?}"
    );
}
