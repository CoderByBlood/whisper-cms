//! Invoking an extension, and its quarantine (specs/021-extension-sandbox-host US3, FR-021 to FR-023).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;
use std::time::Duration;

use application::extensions::{
    Call, Invocation, InvokePorts, Invoked, Judged, LoadPorts, LoadedExtension, NoSurroundings,
    invoke, invoke_judged, invoke_observed, load_installed,
};
use domain::extension::{Ending, Health, InvocationLimits, PluginOrder};
use testkit::fakes::{FakeExtensionStates, FakeMetrics, FakePackageFiles, FakeSandbox};
use testkit::packages::Package;

use crate::support::packages::{Shop, granting, module, signed};

/// Two extensions whose modules are the bytes of their ids.
struct Server {
    sandbox: FakeSandbox,
    states: FakeExtensionStates,
    metrics: FakeMetrics,
    extensions: Vec<LoadedExtension<Vec<u8>>>,
}

impl Server {
    /// One whose extension `acme/a` ends as `endings` say, one after the other.
    fn new(endings: &[Ending]) -> Self {
        let ids = ["acme/a", "acme/b"];
        let files = ids.iter().fold(FakePackageFiles::default(), |files, id| {
            let package = Package::plugin(id, "1.0.0").with("module.wasm", &module(id));
            signed(package).add_to(files, &Path::new("/x").join(id))
        });
        let shop = Shop::new(files);
        let ports = LoadPorts {
            check: shop.ports(),
            sandbox: &FakeSandbox::default(),
        };
        let found = load_installed(
            &ports,
            Path::new("/x"),
            &granting(&[]),
            (None, &PluginOrder::default()),
        )
        .without_templates();
        let results = endings.iter().cloned().map(Invocation::ended);
        Self {
            sandbox: FakeSandbox::default().running(&module("acme/a"), results),
            states: FakeExtensionStates::default(),
            metrics: FakeMetrics::default(),
            extensions: found.loaded,
        }
    }

    /// Invokes extension `index` at `seconds` after the server began.
    fn invoke(&self, index: usize, seconds: u64) -> Invoked {
        let ports = InvokePorts {
            sandbox: &self.sandbox,
            states: &self.states,
            metrics: &self.metrics,
        };
        let now = Duration::from_secs(seconds);
        let extension = self.extensions.get(index).unwrap();
        invoke(
            &ports,
            extension,
            &Call::start(&InvocationLimits::STANDARD),
            now,
        )
    }

    /// As [`Server::invoke`], with what the sandbox gave.
    fn observe(&self, index: usize, seconds: u64) -> (Invoked, Option<Invocation>) {
        let ports = InvokePorts {
            sandbox: &self.sandbox,
            states: &self.states,
            metrics: &self.metrics,
        };
        let extension = self.extensions.get(index).unwrap();
        let call = Call::start(&InvocationLimits::STANDARD);
        invoke_observed(&ports, extension, &call, Duration::from_secs(seconds))
    }

    /// Asks `acme/a` for an answer at `seconds`, which is `judged`.
    fn judge(&self, seconds: u64, judged: Result<u8, &str>) -> Judged<u8> {
        let ports = InvokePorts {
            sandbox: &self.sandbox,
            states: &self.states,
            metrics: &self.metrics,
        };
        let call = Call::start(&InvocationLimits::STANDARD);
        let now = Duration::from_secs(seconds);
        let around = &mut NoSurroundings;
        let extension = self.extensions.first().unwrap();
        invoke_judged(
            &ports,
            &extension.as_invocable(),
            &call,
            around,
            now,
            |result, _| {
                assert_eq!(result.ending, Ending::Completed);
                judged.map_err(str::to_owned)
            },
        )
        .0
    }

    /// How often the sandbox ran anything.
    fn runs(&self) -> usize {
        self.sandbox.runs().len()
    }

    /// Lets `acme/a` fail until it is in quarantine, at second 10.
    fn rest(&self) {
        for _ in 0..Health::FAILURES {
            assert!(matches!(self.invoke(0, 10), Invoked::Failed(_)));
        }
    }
}

/// The second in which the quarantine ends, if `invoked` says that there is one. Each one begins a
/// moment after the invocation that brought it about.
fn until(invoked: &Invoked) -> Option<u64> {
    match invoked {
        Invoked::Quarantined { until } => Some(until.as_secs()),
        _ => None,
    }
}

#[test]
fn each_ending_is_told_to_the_caller() {
    let fault = Ending::Fault {
        reason: "x".to_owned(),
    };
    for (ending, expected) in [
        (Ending::Completed, Invoked::Completed),
        (fault.clone(), Invoked::Failed(fault)),
        (Ending::OutOfWork, Invoked::Failed(Ending::OutOfWork)),
        (Ending::OutOfTime, Invoked::Failed(Ending::OutOfTime)),
        (Ending::Busy, Invoked::Busy),
    ] {
        assert_eq!(Server::new(&[ending]).invoke(0, 0), expected);
    }
}

#[test]
fn the_fifth_failure_in_a_minute_begins_a_quarantine_for_this_extension_only() {
    let server = Server::new(&[Ending::OutOfWork]);
    server.rest();
    assert_eq!(server.runs(), 5);
    for second in [10, 40, 69] {
        assert_eq!(until(&server.invoke(0, second)), Some(70), "{second}");
    }
    assert_eq!(server.runs(), 5, "it was not asked");
    assert_eq!(server.invoke(1, 11), Invoked::Completed);
}

#[test]
fn failures_that_are_far_apart_begin_none() {
    let server = Server::new(&[Ending::OutOfTime]);
    for number in 0..20 {
        assert!(matches!(server.invoke(0, number * 16), Invoked::Failed(_)));
    }
}

#[test]
fn a_trial_that_succeeds_ends_the_quarantine() {
    let failures = [const { Ending::OutOfWork }; 5].into_iter();
    let server = Server::new(&failures.chain([Ending::Completed]).collect::<Vec<_>>());
    server.rest();
    assert_eq!(server.invoke(0, 71), Invoked::Completed);
    assert_eq!(server.invoke(0, 71), Invoked::Completed);
}

#[test]
fn a_trial_that_fails_doubles_the_wait_up_to_an_hour() {
    let server = Server::new(&[Ending::OutOfWork]);
    server.rest();
    let mut now = 71;
    for wait in [120, 240, 480, 960, 1_920, 3_600, 3_600] {
        assert!(matches!(server.invoke(0, now), Invoked::Failed(_)));
        assert_eq!(until(&server.invoke(0, now + 1)), Some(now + wait));
        now += wait + 1;
    }
    assert_eq!(server.runs(), 12);
}

#[test]
fn busy_is_neither_a_failure_nor_a_trial() {
    let server = Server::new(&[Ending::Busy]);
    for _ in 0..20 {
        assert_eq!(server.invoke(0, 1), Invoked::Busy);
    }
    let endings = [const { Ending::OutOfWork }; 5].into_iter();
    let endings = endings.chain([Ending::Busy, Ending::Completed]);
    let server = Server::new(&endings.collect::<Vec<_>>());
    server.rest();
    assert_eq!(server.invoke(0, 71), Invoked::Busy);
    assert_eq!(server.invoke(0, 72), Invoked::Completed);
}

#[test]
fn observing_gives_what_the_sandbox_gave_exactly_when_it_ran() {
    let failures = (0..Health::FAILURES).map(|_| Ending::OutOfWork);
    let endings: Vec<_> = [Ending::Completed, Ending::Busy]
        .into_iter()
        .chain(failures)
        .collect();
    let server = Server::new(&endings);
    for ending in endings {
        let (invoked, ran) = server.observe(0, 1);
        assert_eq!(ran, Some(Invocation::ended(ending.clone())));
        let expected = match ending {
            Ending::Completed => Invoked::Completed,
            Ending::Busy => Invoked::Busy,
            failure => Invoked::Failed(failure),
        };
        assert_eq!(invoked, expected);
    }
    let runs = server.runs();
    let (invoked, ran) = server.observe(0, 2);
    assert_eq!((until(&invoked), ran), (Some(61), None));
    assert_eq!(server.runs(), runs);
}

#[test]
fn an_answer_that_is_refused_is_one_failure_as_any_other() {
    let bad = || {
        let reason = "it is none".to_owned();
        Judged::Failed(Ending::BadAnswer { reason })
    };
    let server = Server::new(&[Ending::Completed]);
    assert_eq!(server.judge(0, Ok(7)), Judged::Done(7));
    for _ in 0..Health::FAILURES {
        assert_eq!(server.judge(10, Err("it is none")), bad());
    }
    let runs = server.runs();
    assert!(
        matches!(server.judge(11, Ok(7)), Judged::Quarantined { until } if until.as_secs() == 70)
    );
    assert_eq!(server.runs(), runs);
    // A trial with a good answer ends the quarantine, and one with a bad answer does not.
    assert_eq!(server.judge(71, Err("it is none")), bad());
    assert!(matches!(
        server.judge(72, Ok(7)),
        Judged::Quarantined { .. }
    ));
    assert_eq!(server.judge(193, Ok(7)), Judged::Done(7));
    assert_eq!(server.judge(193, Ok(8)), Judged::Done(8));
}

#[test]
fn only_what_came_to_its_end_is_judged() {
    let server = Server::new(&[Ending::OutOfWork, Ending::Busy]);
    assert_eq!(server.judge(0, Ok(1)), Judged::Failed(Ending::OutOfWork));
    assert_eq!(server.judge(0, Ok(1)), Judged::Busy);
}
