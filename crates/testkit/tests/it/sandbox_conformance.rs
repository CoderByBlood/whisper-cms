//! The fakes of the ports that run extensions pass their conformance suites, and implementations
//! that break a rule do not.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::{
    ExtensionState, ExtensionStates, Invocation, LineLevel, LogLine, Sandbox, SandboxError,
};
use domain::extension::{Access, Ending, EntryPoint};
use domain::policy::ExtensionId;
use testkit::conformance::{extension_states, sandbox};
use testkit::fakes::{FakeExtensionStates, FakeSandbox};

/// A fake that knows the samples of the suite.
fn fake() -> FakeSandbox {
    let samples = sandbox::Samples::default();
    let hello = LogLine {
        level: LineLevel::Info,
        text: "hello".to_owned(),
    };
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    FakeSandbox::default()
        .refusing(&samples.broken, "it is no module")
        .running(
            &samples.writing,
            [Invocation {
                lines: vec![hello],
                ..Invocation::ended(Ending::Completed)
            }],
        )
        .running(&samples.faulty, [Invocation::ended(fault)])
        .running(&samples.endless, [Invocation::ended(Ending::OutOfWork)])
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
    let error = fake.prepare(&samples.broken).unwrap_err();
    assert!(error.to_string().ends_with("it is no module"));
}

#[test]
fn the_fake_gives_its_results_in_order_and_the_last_one_again() {
    let results = [Ending::OutOfWork, Ending::Completed].map(Invocation::ended);
    let fake = FakeSandbox::default().running(b"x", results);
    let module = fake.prepare(b"x").unwrap();
    let endings = [0; 3].map(|_| {
        fake.run(&module, EntryPoint::Start, &Access::default())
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

    fn run(&self, module: &Self::Module, entry: EntryPoint, access: &Access) -> Invocation {
        let result = self.1.run(module, entry, access);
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
