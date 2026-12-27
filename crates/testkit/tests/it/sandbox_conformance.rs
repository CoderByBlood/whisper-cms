//! The fakes of the ports that run extensions pass their conformance suites, and implementations
//! that break a rule do not.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::fmt;

use application::extensions::{
    Call, ExtensionState, ExtensionStates, Invocation, LineLevel, LogLine, NoSurroundings,
    Occurrence, Sandbox, SandboxError, Surroundings,
};
use domain::extension::{Access, Ending, EventName, HostCall, InvocationLimits};
use domain::plugin_event::EmitRefusal;
use domain::policy::ExtensionId;
use domain::proposal::ProposalRefusal;
use domain::service::CallRefusal;
use testkit::attackers::{Expected, hostile_handlers};
use testkit::conformance::{
    answering, calling, configured, deciding, emitting, extension_states, proposing, sandbox,
    surroundings,
};
use testkit::fakes::{FakeExtensionStates, FakeSandbox, FakeShared, FakeSurroundings};

/// A fake that knows the samples of the suite.
fn fake() -> FakeSandbox {
    let samples = sandbox::Samples::default();
    let line = |text: &str| LogLine {
        level: LineLevel::Info,
        text: text.to_owned(),
    };
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let writing = |text: &str| Invocation {
        lines: vec![line(text)],
        ..Invocation::ended(Ending::Completed)
    };
    let [small, large] = sandbox::events();
    let worked = |work| Invocation {
        work,
        ..Invocation::ended(Ending::Completed)
    };
    let more = (large.data().len() / 32) as u64;
    let early = Invocation {
        out_of_phase: BTreeMap::from([(HostCall::EventsRead, 1)]),
        ..writing("out of phase")
    };
    let spinning = [Ending::OutOfWork, Ending::OutOfWork, Ending::OutOfTime];
    let hostile = hostile_handlers()
        .into_iter()
        .fold(FakeSandbox::default(), |fake, one| {
            let ending = match one.expected {
                Expected::Fault(reason) => Ending::Fault {
                    reason: reason.to_owned(),
                },
                Expected::Stopped => Ending::OutOfWork,
                Expected::Completed => Ending::Completed,
            };
            fake.running(&one.module(), [Invocation::ended(ending)])
        });
    let routed = surroundings::route_samples()
        .into_iter()
        .fold(hostile, |fake, one| {
            fake.running(&one.module, [one.expected.clone()])
        });
    let of_plugin = emitting::told(EventName::RequestReceived).event;
    let echoed = of_plugin.as_ref().map_or("", Occurrence::data);
    let echoing = [small.data(), small.data(), echoed, echoed, small.data()];
    reading(calling(answering(deciding(emitting(proposing(routed))))))
        .running(&samples.echoing, echoing.map(writing))
        .running(&samples.cramped, [writing("untouched")])
        .running(&samples.outside, [Invocation::ended(fault.clone())])
        .running(&samples.beyond, [Invocation::ended(fault.clone())])
        .running(&samples.early, [early])
        .running(
            &samples.reader,
            [worked(100), worked(100), worked(100 + more)],
        )
        .running(&samples.spinning, spinning.map(Invocation::ended))
        .refusing(&samples.broken, "it is no module")
        .running(&samples.writing, [writing("hello")])
        .running(&samples.faulty, [Invocation::ended(fault)])
        .running(&samples.endless, [Invocation::ended(Ending::OutOfWork)])
}

/// `fake`, which also knows the samples that propose. The suite runs each twice.
fn proposing(fake: FakeSandbox) -> FakeSandbox {
    let samples = proposing::proposal_samples();
    let results = |module: &[u8]| -> Vec<Invocation> {
        let own = samples.iter().filter(|one| one.module == module);
        own.flat_map(|one| [one.expected.clone(), one.expected.clone()])
            .map(|expected| Invocation {
                // The fake counts what its surroundings refuse.
                refused: BTreeMap::new(),
                ..expected
            })
            .collect()
    };
    samples.iter().fold(fake, |fake, one| {
        let proposed: Vec<_> = one
            .proposed
            .iter()
            .map(|(call, text)| (*call, text.as_str()))
            .collect();
        fake.running(&one.module, results(&one.module))
            .proposing(&one.module, &proposed)
    })
}

/// `fake`, which also knows the samples that emit, and counts by itself what becomes of that.
fn emitting(fake: FakeSandbox) -> FakeSandbox {
    let samples = emitting::emission_samples();
    let results = |module: &[u8]| -> Vec<Invocation> {
        let own = samples.iter().filter(|one| one.module == module);
        own.flat_map(|one| [one, one])
            .map(|one| match one.call.event {
                Some(_) => Invocation {
                    work: one.expected.work,
                    ..Invocation::ended(one.expected.ending.clone())
                },
                None => one.expected.clone(),
            })
            .collect()
    };
    samples.iter().fold(fake, |fake, one| {
        let faulty = one.expected.ending != Ending::Completed;
        let nothing = if faulty { vec![] } else { vec![""] };
        let emitted: Vec<_> = one.emitted.iter().map(String::as_str).collect();
        let emitted = if emitted.is_empty() { nothing } else { emitted };
        fake.running(&one.module, results(&one.module))
            .emitting(&one.module, &emitted)
    })
}

/// `fake`, which also knows the samples that decide about the sitemap. The suite runs each twice.
fn deciding(fake: FakeSandbox) -> FakeSandbox {
    let samples = deciding::decision_samples();
    let results = |module: &[u8]| -> Vec<Invocation> {
        let own = samples.iter().filter(|one| one.module == module);
        own.flat_map(|one| [one.expected.clone(), one.expected.clone()])
            .collect()
    };
    samples.iter().fold(fake, |fake, one| {
        fake.running(&one.module, results(&one.module))
    })
}

/// `fake`, which also knows the samples that answer at endpoints, and counts by itself what becomes of
/// what they emit.
fn answering(fake: FakeSandbox) -> FakeSandbox {
    let samples = answering::answer_samples();
    let results = |module: &[u8]| -> Vec<Invocation> {
        let own = samples.iter().filter(|one| one.module == module);
        own.flat_map(|one| [one.expected.clone(), one.expected.clone()])
            .collect()
    };
    samples.iter().fold(fake, |fake, one| {
        let emitted: Vec<_> = one.emitted.iter().map(String::as_str).collect();
        fake.running(&one.module, results(&one.module))
            .emitting(&one.module, &emitted)
    })
}

/// `fake`, which also knows the samples that call services, and counts by itself what becomes of the
/// calls and of what they emit.
fn calling(fake: FakeSandbox) -> FakeSandbox {
    let samples = calling::call_samples();
    let results = |module: &[u8]| -> Vec<Invocation> {
        let own = samples.iter().filter(|one| one.module == module);
        own.flat_map(|one| [one.expected.clone(), one.expected.clone()])
            .map(|expected| Invocation {
                not_called: BTreeMap::new(),
                ..expected
            })
            .collect()
    };
    samples.iter().fold(fake, |fake, one| {
        let emitted: Vec<_> = one.emitted.iter().map(String::as_str).collect();
        let called = one.called.iter();
        let called: Vec<_> = called
            .map(|(head, message)| (head.as_slice(), message.as_slice()))
            .collect();
        let waited = one.waited.iter();
        let waited: Vec<_> = waited
            .map(|(head, message)| (head.as_slice(), message.as_slice()))
            .collect();
        fake.running(&one.module, results(&one.module))
            .emitting(&one.module, &emitted)
            .calling(&one.module, &called)
            .waiting(&one.module, &waited)
    })
}

/// `fake`, which also knows the samples that read settings, and counts by itself what is denied.
fn reading(fake: FakeSandbox) -> FakeSandbox {
    let samples = configured::settings_samples();
    samples.iter().fold(fake, |fake, one| {
        let names: Vec<_> = one.reads.iter().map(String::as_str).collect();
        let expected = Invocation {
            denied: BTreeMap::new(),
            ..one.expected.clone()
        };
        fake.running(&one.module, [expected])
            .reading(&one.module, &names)
    })
}

#[test]
fn the_fake_sandbox_conforms() {
    let fake = fake();
    assert_eq!(sandbox::check(&fake), Ok(()));
    let samples = sandbox::Samples::default();
    let prepared = fake.prepared();
    assert!(prepared.contains(&samples.silent) && !prepared.contains(&samples.broken));
    let runs = fake.runs();
    assert!(runs.contains(&(samples.writing, sandbox::log_access(false))));
    let calls = fake.calls();
    assert_eq!(calls.len(), runs.len());
    assert!(calls.contains(&Call::start(&InvocationLimits::STANDARD)));
    let [small, _] = sandbox::events();
    assert!(
        calls
            .iter()
            .any(|call| call.event == Some(Occurrence::Host(small.clone())))
    );
    let read = fake.read();
    let note = |text: &str| ("note".to_owned(), Some(format!("\"{text}\"")));
    assert!(read.contains(&note("hello")) && read.contains(&note("another")));
    assert!(read.contains(&("empty".to_owned(), None)));
    let largest = 1 << 20;
    let messages = fake.messages();
    assert!(messages.iter().any(|message| message.len() == largest));
    let error = fake.prepare(&samples.broken).unwrap_err();
    assert!(error.to_string().ends_with("it is no module"));
}

#[test]
fn the_fake_gives_its_results_in_order_and_the_last_one_again() {
    let results = [Ending::OutOfWork, Ending::Completed].map(Invocation::ended);
    let fake = FakeSandbox::default().running(b"x", results);
    let module = fake.prepare(b"x").unwrap();
    let endings = [0; 3].map(|_| {
        fake.run(
            &module,
            &Call::start(&InvocationLimits::STANDARD),
            &Access::default(),
            &mut NoSurroundings,
        )
        .ending
    });
    assert_eq!(
        endings,
        [Ending::OutOfWork, Ending::Completed, Ending::Completed]
    );
}

/// Accepts everything, and gives the same for it, or something new each time.
struct Wrong(Option<Ending>, FakeSandbox);

impl Sandbox for Wrong {
    type Module = Vec<u8>;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        self.1.prepare(module)
    }

    fn run(
        &self,
        module: &Self::Module,
        call: &Call,
        access: &Access,
        around: &mut impl Surroundings,
    ) -> Invocation {
        let result = self.1.run(module, call, access, around);
        let work = self.1.runs().len() as u64;
        self.0.clone().map_or(
            Invocation {
                work,
                ..Invocation::ended(Ending::Completed)
            },
            |ending| Invocation { ending, ..result },
        )
    }
}

#[test]
fn what_breaks_a_rule_does_not_conform() {
    let endless = Wrong(Some(Ending::OutOfTime), FakeSandbox::default());
    let error = sandbox::check(&endless).unwrap_err();
    for rule in [
        "without any work",
        "given back",
        "denied and counted",
        "end the invocation as one",
        "must not be accepted",
        "whole data",
        "copy nothing",
        "outside the memory",
        "at the start",
        "for each 32 bytes",
        "its own work",
        "hostile handler",
        "reads the request",
        "looks up what it may not",
        "has no memory",
        "proposes HTML",
        "is refused as too-late",
        "proposes without a grant",
        "proposes from outside its memory",
        "an event of a plugin",
        "emits when it handles system.started",
        "emits what is refused as values",
        "emits when a plugin tells of something during response.sent",
        "emits without a grant",
        "emits without a memory",
        "reads a message of 1048576 bytes",
        "answers at the event of a plugin at an endpoint",
        "answers at an endpoint without a grant",
        "answers at an endpoint without a memory",
        "reads a setting without a grant",
        "reads a setting in: route",
        "reads its own setting, and not that of the one before",
    ] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
    let changing = Wrong(None, FakeSandbox::default());
    let error = sandbox::check(&changing).unwrap_err();
    assert!(error.contains("must be stopped"), "{error}");
}

fn extensions() -> [ExtensionId; 2] {
    ["acme/one", "acme/two"].map(|id| ExtensionId::parse(id).unwrap())
}

#[test]
fn the_fake_states_conform() {
    let fake = FakeExtensionStates::default();
    assert_eq!(extension_states::check(&fake, &extensions()), Ok(()));
}

/// Forgets every change.
struct Forgetful;

impl ExtensionStates for Forgetful {
    type Shared<V: Send + fmt::Debug + 'static> = FakeShared<V>;

    fn update<T>(
        &self,
        _: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T {
        change(ExtensionState::default()).1
    }
}

#[test]
fn states_that_are_forgotten_do_not_conform() {
    let error = extension_states::check(&Forgetful, &extensions()).unwrap_err();
    assert!(error.contains("must be kept") && error.contains("may be lost"));
}

#[test]
fn the_fake_surroundings_conform() {
    let mut fake = surroundings::here();
    assert_eq!(surroundings::check(&mut fake), Ok(()));
    assert_eq!(fake.asked().len(), 20);
    assert_eq!(fake.asked()[0], surroundings::LOOKUP);
    let mut other = FakeSurroundings::default();
    assert_eq!(other.find(br#"{"item":"/b/"}"#), Ok("null"));
}

#[test]
fn the_fake_surroundings_that_take_proposals_conform() {
    let mut fake = proposing::here();
    let refusing = fake
        .clone()
        .refusing("no proposal", ProposalRefusal::Malformed);
    assert_eq!(proposing::check(&mut refusing.clone()), Ok(()));
    let error = proposing::check(&mut fake).unwrap_err();
    assert!(error.contains("what is no proposal"), "{error}");
    let error = proposing::check(&mut NoSurroundings).unwrap_err();
    assert!(error.contains("must be taken"), "{error}");
    let error = surroundings::check(&mut surroundings::here().taking()).unwrap_err();
    assert!(error.contains("able to propose"), "{error}");
    assert!(error.contains("able to emit"), "{error}");
}

#[test]
fn the_fake_surroundings_that_take_events_conform() {
    let mut fake = emitting::here();
    let mut refusing = fake
        .clone()
        .refusing_event("no event", EmitRefusal::Malformed);
    assert_eq!(emitting::check(&mut refusing), Ok(()));
    let error = emitting::check(&mut fake).unwrap_err();
    assert!(error.contains("what is no event"), "{error}");
    let error = emitting::check(&mut NoSurroundings).unwrap_err();
    assert!(error.contains("must be taken"), "{error}");
}

#[test]
fn the_fake_surroundings_that_have_a_message_conform() {
    let fake = FakeSurroundings::default().with_message(b"\xff");
    assert_eq!(answering::check(&fake, b"\xff"), Ok(()));
    let error = answering::check(&NoSurroundings, b"\xff").unwrap_err();
    assert!(error.contains("unchanged"), "{error}");
}

#[test]
fn the_fake_surroundings_that_take_calls_conform() {
    let fake = FakeSurroundings::default().taking();
    let other = calling::HEAD.replace("mail", "other");
    let mut refusing = fake
        .clone()
        .refusing_call("no call", CallRefusal::Malformed)
        .refusing_call(&other, CallRefusal::Service);
    assert_eq!(calling::check(&mut refusing), Ok(()));
    let error = calling::check(&mut fake.with_outcome("{}", b"")).unwrap_err();
    for rule in [
        "no outcome before",
        "what is no call",
        "is not granted",
        "nobody may wait",
    ] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
    let error = calling::check(&mut NoSurroundings).unwrap_err();
    assert!(error.contains("must be taken"), "{error}");
}

#[test]
fn surroundings_that_have_nothing_do_not_conform() {
    let error = surroundings::check(&mut NoSurroundings).unwrap_err();
    for rule in ["refused as that", "in JSON", "below /assets/"] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
}
