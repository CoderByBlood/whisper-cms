//! Testing a plugin as a server runs it (specs/024-extension-sdk research R12, FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{
    CheckError, Invocation, LineLevel, LogLine, TrialLoadPorts, TrialPackage, TrialPorts,
    TrialReport, load_trial, run_plugin_trial, run_trial,
};
use domain::content::Written;
use domain::extension::trial::{
    ComponentUse, Difference, EndpointSent, Expectation, GivenSettings, Inputs, Level, Line,
    MadeUpSecret, Outcome, RefusedSetting, Replied, Sent, SignedBy, Step, StepResult, TestFile,
    Trial,
};
use domain::extension::{
    Capability, Ending, EventName, Health, HostCall, InvocationLimits, Item, ModuleShape, Need,
    PackageLimits, RequestBudget, ShownText,
};
use domain::media::{
    Library, LibraryName, LibrarySource, MediaProvider, ProviderValues, SourceValue, Widths,
    WrittenVariants,
};
use domain::plugin_event::{Emission, EmitRefusal, PluginEventName};
use domain::policy::ExtensionId;
use domain::proof::SecretLabel;
use domain::proposal::{Proposal, ProposalRefusal, ScriptSources};
use domain::setting::SettingName;
use testkit::fakes::{
    FakeCompiled, FakeConfigurationFiles, FakeExtensionStates, FakeMarkup, FakeMetrics,
    FakeModuleReader, FakePackageFiles, FakeSandbox, FakeTemplates, proposing, written_proposal,
};
use testkit::packages::{Package, modules};

use crate::endpoints::replied;
use crate::served::Served;
use crate::support::packages::{module, places, signed};
use crate::theme_trial::shown;

const FOLDER: &str = "/p";

/// A handler of events that writes to the log, with or without a start.
fn shape(starts: bool) -> ModuleShape {
    let mut shape = modules::echoing_shape();
    if starts {
        let start = Item::Function("() -> ()".to_owned());
        shape.exports.push(("whispercms_start".to_owned(), start));
    }
    shape
}

/// A handler of events and endpoints.
fn reading_shape() -> ModuleShape {
    let mut shape = modules::replying_shape();
    shape.exports.extend(modules::echoing_shape().exports);
    shape.exports.dedup();
    shape
}

/// A handler of events, endpoints, and outcomes.
fn calling_shape() -> ModuleShape {
    let mut shape = modules::replying_shape();
    shape.exports.extend(modules::outcome_shape().exports);
    shape.exports.extend(modules::echoing_shape().exports);
    shape.exports.dedup();
    shape
}

/// The plugin `acme/hello`, which handles requests and the start of a server, may write to the log
/// and must observe requests, with `module`.
fn hello(module: &[u8]) -> Package {
    Package::plugin("acme/hello", "1.0.0")
        .subscribing(&["request.received", "system.started"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Required)
        .with("module.wasm", module)
}

/// What loading and running reads and uses.
pub struct Bench {
    files: FakePackageFiles,
    documents: FakeConfigurationFiles,
    modules: FakeModuleReader,
    pub sandbox: FakeSandbox,
    metrics: FakeMetrics,
}

impl Bench {
    /// With `package` in [`FOLDER`], whose modules are `starter` (with a start) and `handler`
    /// (without), and whose runs give what `sandbox` says.
    pub fn new(package: &Package, sandbox: FakeSandbox) -> Self {
        Self::reading(
            package.add_to(FakePackageFiles::default(), Path::new(FOLDER)),
            sandbox,
        )
    }

    fn reading(files: FakePackageFiles, sandbox: FakeSandbox) -> Self {
        Self {
            files,
            documents: FakeConfigurationFiles::default().with_flat_documents(),
            modules: FakeModuleReader::default()
                .shaping(&module("starter"), shape(true))
                .shaping(&module("handler"), shape(false))
                .shaping(&module("asked"), modules::replying_shape())
                .shaping(&module("reader"), reading_shape())
                .shaping(&module("caller"), calling_shape()),
            sandbox,
            metrics: FakeMetrics::default(),
        }
    }

    fn load(&self) -> Result<TrialPackage<Vec<u8>, FakeCompiled>, CheckError> {
        let ports = TrialLoadPorts {
            files: &self.files,
            documents: &self.documents,
            modules: &self.modules,
            sandbox: &self.sandbox,
            templates: &FakeTemplates::default(),
        };
        load_trial(&ports, Path::new(FOLDER))
    }

    pub fn run(&self, tests: Vec<Trial>) -> Vec<TrialReport> {
        let package = self.load().unwrap();
        let ports = TrialPorts {
            sandbox: &self.sandbox,
            states: FakeExtensionStates::default,
            metrics: &self.metrics,
            proposing: &proposing(TestFile::BASE, None).unwrap(),
        };
        run_trial(
            &ports,
            &FakeMarkup,
            &package,
            &TestFile { site: None, tests },
        )
    }

    /// As [`Self::run`], on `served`.
    pub fn run_on(&self, served: &Served, tests: Vec<Trial>) -> Vec<TrialReport> {
        let package = self.load().unwrap();
        let ports = TrialPorts {
            sandbox: &self.sandbox,
            states: FakeExtensionStates::default,
            metrics: &self.metrics,
            proposing: &proposing(TestFile::BASE, None).unwrap(),
        };
        let site = Some("s".to_owned());
        let media = BTreeSet::new();
        run_plugin_trial(
            &ports,
            &package,
            &shown(served, &media),
            &TestFile { site, tests },
        )
    }
}

fn step(name: EventName, expect: Expectation) -> Step {
    Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Event(Inputs::defaults(name)),
        expect,
    }
}

fn trial(name: &str, steps: Vec<Step>) -> Trial {
    Trial {
        name: name.to_owned(),
        steps,
        ..Trial::default()
    }
}

/// The outcome of each step of `report`, the start first.
fn outcomes(report: &TrialReport) -> Vec<(usize, Outcome)> {
    report
        .steps
        .iter()
        .map(|step| (step.step, step.result.outcome))
        .collect()
}

#[test]
fn a_built_package_loads_without_a_list_or_a_signature() {
    let bench = Bench::new(&hello(&module("starter")), FakeSandbox::default());
    let package = bench.load().unwrap();
    assert_eq!(package.manifest().id().to_string(), "acme/hello");
    assert!(package.starts());
    assert_eq!(bench.sandbox.prepared(), [module("starter")]);
    let handler = Bench::new(&hello(&module("handler")), FakeSandbox::default());
    assert!(!handler.load().unwrap().starts());
}

#[test]
fn a_sealed_package_loads_as_it_is() {
    let sealed = signed(hello(&module("handler")));
    assert!(sealed.files().contains_key("files.sha256"));
    let bench = Bench::new(&sealed, FakeSandbox::default());
    assert!(bench.load().is_ok());
}

#[test]
fn a_package_without_its_files_is_not_found() {
    let empty = Bench::reading(FakePackageFiles::default(), FakeSandbox::default());
    assert!(matches!(empty.load(), Err(CheckError::NotFound)));
    let no_module = hello(&module("handler")).without("module.wasm");
    let bench = Bench::new(&no_module, FakeSandbox::default());
    assert!(matches!(bench.load(), Err(CheckError::NotFound)));
}

#[test]
fn what_a_server_refuses_is_refused() {
    let unreadable = FakePackageFiles::default()
        .with_unreadable(&Path::new(FOLDER).join("extension.toml"), "denied");
    let bench = Bench::reading(unreadable, FakeSandbox::default());
    let code = |bench: &Bench| {
        places(bench.load())
            .into_iter()
            .map(|(_, code)| code)
            .collect::<Vec<_>>()
    };
    assert_eq!(code(&bench), [ProblemCode::Unreadable]);
    let wrong = hello(&module("handler")).manifest_with("kind = \"plugin\"", "kind = \"tool\"");
    assert_eq!(
        code(&Bench::new(&wrong, FakeSandbox::default())),
        [ProblemCode::InvalidValue]
    );
    // A module that cannot handle the events that its manifest subscribes to.
    let silent = hello(&modules::small());
    assert_eq!(
        code(&Bench::new(&silent, FakeSandbox::default())),
        [ProblemCode::EventsWithoutHandler]
    );
    let later = hello(&module("handler"))
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^9\"");
    assert_eq!(
        code(&Bench::new(&later, FakeSandbox::default())),
        [ProblemCode::IncompatibleHost]
    );
    let many = (0..PackageLimits::FILES).fold(hello(&module("handler")), |package, number| {
        package.with(&format!("assets/{number}.css"), b"a {}")
    });
    assert_eq!(
        code(&Bench::new(&many, FakeSandbox::default())),
        [ProblemCode::TooManyFiles]
    );
    let refusing = FakeSandbox::default().refusing(&module("handler"), "no");
    assert_eq!(
        code(&Bench::new(&hello(&module("handler")), refusing)),
        [ProblemCode::FailedStart]
    );
}

#[test]
fn a_required_capability_that_is_not_granted_leaves_the_plugin_out() {
    let bench = Bench::new(&hello(&module("starter")), FakeSandbox::default());
    let denied = Trial {
        grants: Some(BTreeSet::from([Capability::Log])),
        ..trial(
            "denied",
            vec![step(EventName::RequestReceived, Expectation::default())],
        )
    };
    let reports = bench.run(vec![denied]);
    assert_eq!(
        outcomes(&reports[0]),
        [(0, Outcome::NotLoaded), (1, Outcome::NotLoaded)]
    );
    assert_eq!(bench.sandbox.runs(), []);
}

#[test]
fn a_failing_start_leaves_the_plugin_out() {
    let fault = Ending::Fault {
        reason: "panicked: boom".to_owned(),
    };
    let sandbox = FakeSandbox::default().running(&module("starter"), [Invocation::ended(fault)]);
    let bench = Bench::new(&hello(&module("starter")), sandbox);
    let expect_start = Expectation {
        outcome: Some(Outcome::Fault),
        fault: Some("boom".to_owned()),
        ..Expectation::default()
    };
    let failing = Trial {
        start: Some(expect_start),
        ..trial(
            "start",
            vec![step(EventName::SystemStarted, Expectation::default())],
        )
    };
    let reports = bench.run(vec![failing]);
    assert_eq!(
        outcomes(&reports[0]),
        [(0, Outcome::Fault), (1, Outcome::NotLoaded)]
    );
    assert!(reports[0].passed());
    assert_eq!(reports[0].steps[0].sent, None);
    assert_eq!(
        reports[0].steps[0].result.fault.as_deref(),
        Some("panicked: boom")
    );
    assert_eq!(bench.sandbox.runs().len(), 1);
}

#[test]
fn an_event_that_is_not_subscribed_does_not_run() {
    let bench = Bench::new(&hello(&module("handler")), FakeSandbox::default());
    let expect = Expectation {
        outcome: Some(Outcome::NotSubscribed),
        ..Expectation::default()
    };
    let reports = bench.run(vec![trial(
        "stopping",
        vec![step(EventName::SystemStopping, expect)],
    )]);
    assert_eq!(outcomes(&reports[0]), [(1, Outcome::NotSubscribed)]);
    assert!(reports[0].passed());
    // Only the start ran, as on a server; a module without one does nothing in it.
    assert_eq!(bench.sandbox.runs().len(), 1);
}

#[test]
fn repeated_failures_quarantine_the_plugin_and_each_test_starts_afresh() {
    let fault = Invocation::ended(Ending::Fault {
        reason: "x".to_owned(),
    });
    let mut results = vec![Invocation::ended(Ending::Completed)];
    results.extend(std::iter::repeat_n(fault, Health::FAILURES));
    results.push(Invocation::ended(Ending::Completed));
    let sandbox = FakeSandbox::default().running(&module("handler"), results);
    let bench = Bench::new(&hello(&module("handler")), sandbox);
    let steps = (0..=Health::FAILURES)
        .map(|_| step(EventName::RequestReceived, Expectation::default()))
        .collect();
    let again = trial(
        "again",
        vec![step(EventName::RequestReceived, Expectation::default())],
    );
    let reports = bench.run(vec![trial("failing", steps), again]);
    let last = outcomes(&reports[0]).last().copied();
    assert_eq!(last, Some((Health::FAILURES + 1, Outcome::Quarantined)));
    assert_eq!(outcomes(&reports[1]), [(1, Outcome::Completed)]);
}

#[test]
fn request_events_get_the_share_of_one_plugin_and_system_events_an_invocation() {
    let bench = Bench::new(&hello(&module("handler")), FakeSandbox::default());
    bench.run(vec![trial(
        "budgets",
        vec![
            step(EventName::RequestReceived, Expectation::default()),
            step(EventName::SystemStarted, Expectation::default()),
        ],
    )]);
    let limits = InvocationLimits::STANDARD;
    let budgets: Vec<_> = bench
        .sandbox
        .calls()
        .iter()
        .map(|call| {
            (
                call.event
                    .as_ref()
                    .map(application::extensions::Occurrence::during),
                call.work,
                call.time,
            )
        })
        .collect();
    let (work, time) = RequestBudget::STANDARD.share(1, &limits);
    assert_eq!(
        budgets,
        [
            (None, limits.work, limits.time),
            (Some(EventName::RequestReceived.into()), work, time),
            (
                Some(EventName::SystemStarted.into()),
                limits.work,
                limits.time
            ),
        ]
    );
    let sent = bench.sandbox.calls()[1].event.clone();
    assert_eq!(
        sent,
        Some(application::extensions::Occurrence::Host(
            Inputs::defaults(EventName::RequestReceived).event()
        ))
    );
}

#[test]
fn what_an_invocation_gave_is_compared_with_what_the_step_expects() {
    let line = |level, text: &str| LogLine {
        level,
        text: text.to_owned(),
    };
    let gave = Invocation {
        ending: Ending::OutOfTime,
        work: 9,
        lines: vec![
            line(LineLevel::Debug, "d"),
            line(LineLevel::Info, "i"),
            line(LineLevel::Warning, "w"),
            line(LineLevel::Error, "e"),
        ],
        lines_left_out: 2,
        denied: [(Capability::ObserveRequests, 1)].into(),
        not_emitted: BTreeMap::new(),
        refused: [].into(),
        out_of_phase: [(HostCall::EventsRead, 1)].into(),
        answer: None,
        ..Invocation::ended(Ending::Completed)
    };
    // The start, which a server runs first, comes to its end.
    let started = Invocation::ended(Ending::Completed);
    let sandbox = FakeSandbox::default().running(&module("handler"), [started, gave]);
    let bench = Bench::new(&hello(&module("handler")), sandbox);
    let lines = |levels: &[(Level, &str)]| {
        levels
            .iter()
            .map(|(level, text)| Line {
                level: *level,
                text: (*text).to_owned(),
            })
            .collect::<Vec<_>>()
    };
    let found = lines(&[
        (Level::Debug, "d"),
        (Level::Info, "i"),
        (Level::Warning, "w"),
        (Level::Error, "e"),
    ]);
    let expect = Expectation {
        outcome: Some(Outcome::OverBudget),
        lines: Some(found.clone()),
        lines_left_out: Some(2),
        denied: Some([(Capability::ObserveRequests, 1)].into()),
        out_of_phase: Some([(HostCall::EventsRead, 2)].into()),
        ..Expectation::default()
    };
    let reports = bench.run(vec![trial(
        "observed",
        vec![step(EventName::RequestReceived, expect)],
    )]);
    let report = &reports[0].steps[0];
    assert_eq!(
        report.result,
        StepResult {
            outcome: Outcome::OutOfTime,
            fault: None,
            lines: found,
            lines_left_out: 2,
            denied: [(Capability::ObserveRequests, 1)].into(),
            out_of_phase: [(HostCall::EventsRead, 1)].into(),
            robots: None,
            proposals: Vec::new(),
            refused: BTreeMap::new(),
            emitted: Vec::new(),
            not_emitted: BTreeMap::new(),
            refused_calls: BTreeMap::new(),
            calls: Vec::new(),
            decisions: Vec::new(),
            work: 9,
            answer: None,
            reply: None,
            sitemap: None,
        }
    );
    assert_eq!(
        report.differences,
        [Difference {
            field: "out-of-phase.events.read".to_owned(),
            expected: "2".to_owned(),
            found: "1".to_owned(),
        }]
    );
    assert!(!reports[0].passed());
}

#[test]
fn an_optional_capability_that_is_not_granted_is_denied() {
    let wrote = Invocation {
        lines: vec![LogLine {
            level: LineLevel::Info,
            text: "/".to_owned(),
        }],
        ..Invocation::ended(Ending::Completed)
    };
    let sandbox = FakeSandbox::default().running(&module("handler"), [wrote]);
    let bench = Bench::new(&hello(&module("handler")), sandbox);
    let expect = Expectation {
        denied: Some([(Capability::Log, 1)].into()),
        lines: Some(Vec::new()),
        ..Expectation::default()
    };
    let not_granted = Trial {
        grants: Some(BTreeSet::from([Capability::ObserveRequests])),
        ..trial(
            "quiet",
            vec![step(EventName::RequestReceived, expect.clone())],
        )
    };
    let granted = trial("loud", vec![step(EventName::RequestReceived, expect)]);
    let reports = bench.run(vec![not_granted, granted]);
    assert!(reports[0].passed(), "{reports:?}");
    assert!(!reports[1].passed());
}

#[test]
fn a_start_is_expected_only_of_a_module_that_has_one() {
    let bench = Bench::new(&hello(&module("handler")), FakeSandbox::default());
    let expecting = Trial {
        start: Some(Expectation::default()),
        ..trial("start", Vec::new())
    };
    let reports = bench.run(vec![expecting, trial("none", Vec::new())]);
    assert_eq!(
        reports[0].steps[0].differences,
        [Difference {
            field: "start".to_owned(),
            expected: "a module that exports `whispercms_start`".to_owned(),
            found: "a module without it".to_owned(),
        }]
    );
    assert_eq!(reports[1].steps, []);
    let starter = Bench::new(&hello(&module("starter")), FakeSandbox::default());
    let reports = starter.run(vec![trial("plain", Vec::new())]);
    assert_eq!(outcomes(&reports[0]), [(0, Outcome::Completed)]);
    assert!(reports[0].passed());
}

/// The plugin `acme/adds`, which may propose all that there is, and wants scripts from `/js/`.
fn adds() -> Package {
    Package::plugin("acme/adds", "1.0.0")
        .subscribing(&["request.received", "content.resolved", "response.answering"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Required)
        .requesting(Capability::ProposeResponses, Need::Required)
        .requesting(Capability::AddScripts, Need::Required)
        .manifest_with(
            "[capabilities.add-scripts]\n",
            "[capabilities.add-scripts]\nfrom = [\"https://stats.example/js/\"]\n",
        )
        .with("module.wasm", &module("handler"))
}

/// The proposal `json` of a test.
fn proposal(json: &str) -> Proposal {
    written_proposal(json, "/x/").unwrap()
}

const SCRIPT: &str = r#"{"insert":"body-end","script":"https://stats.example/js/s.js"}"#;

/// What a run of `adds` that makes `made` of `event` gives, where the test grants `scripts`.
fn proposed(
    made: &[(HostCall, &str)],
    event: EventName,
    scripts: Option<ScriptSources>,
) -> StepResult {
    let sandbox = FakeSandbox::default().proposing(&module("handler"), made);
    let bench = Bench::new(&adds(), sandbox);
    let trial = Trial {
        scripts,
        ..trial("proposes", vec![step(event, Expectation::default())])
    };
    let mut reports = bench.run(vec![trial]);
    reports.remove(0).steps.remove(0).result
}

/// specs/026-plugin-response-proposals/contracts/test-file.md.
#[test]
fn what_a_plugin_proposes_is_taken_as_a_server_takes_it() {
    let propose = HostCall::ResponsePropose;
    let made = [
        (propose, r#"{"status":410}"#),
        // The path of the request is `/`.
        (propose, r#"{"redirect":"/"}"#),
        (propose, r#"{"insert":"body-end","html":"<p>open"}"#),
        (HostCall::ScriptPropose, SCRIPT),
        (propose, "{}"),
    ];
    let result = proposed(&made, EventName::RequestReceived, None);
    assert_eq!(
        result.proposals,
        [
            proposal(r#"{"status":410}"#),
            proposal(r#"{"insert":"body-end","html":"<p>open</p>"}"#),
            proposal(SCRIPT),
        ]
    );
    let refused = [
        (ProposalRefusal::Address, 1),
        (ProposalRefusal::Malformed, 1),
    ];
    assert_eq!(result.refused, refused.into());

    let late = proposed(&made[..1], EventName::ResponseAnswering, None);
    assert_eq!(late.proposals, []);
    assert_eq!(late.refused, [(ProposalRefusal::TooLate, 1)].into());
}

#[test]
fn a_test_grants_the_addresses_of_scripts() {
    let run = |addresses: &[&str]| {
        let sources = ScriptSources::new(addresses).unwrap();
        let made = [(HostCall::ScriptPropose, SCRIPT)];
        proposed(&made, EventName::ContentResolved, Some(sources))
    };
    let whole = run(&["https://stats.example/js/s.js"]);
    assert_eq!(whole.proposals, [proposal(SCRIPT)]);
    let other = run(&["https://other.example/"]);
    assert_eq!(other.proposals, []);
    assert_eq!(other.refused, [(ProposalRefusal::Source, 1)].into());
}

#[test]
fn a_handler_that_fails_proposes_nothing() {
    let fault = Invocation::ended(Ending::Fault {
        reason: "boom".to_owned(),
    });
    let started = Invocation::ended(Ending::Completed);
    let sandbox = FakeSandbox::default()
        .running(&module("handler"), [started, fault])
        .proposing(
            &module("handler"),
            &[(HostCall::ResponsePropose, r#"{"status":410}"#)],
        );
    let bench = Bench::new(&adds(), sandbox);
    let steps = vec![step(EventName::RequestReceived, Expectation::default())];
    let reports = bench.run(vec![trial("fails", steps)]);
    assert_eq!(bench.sandbox.answers(), [Ok(())]);
    let result = &reports[0].steps[0].result;
    assert_eq!(result.outcome, Outcome::Fault);
    assert_eq!(result.proposals, []);
}

/// The plugin `acme/cart`, which emits `cart.filled` and listens to `acme/shop:sold`.
fn cart() -> Package {
    Package::plugin("acme/cart", "1.0.0")
        .subscribing(&["request.received"])
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::EmitEvents, Need::Required)
        .requesting(Capability::Log, Need::Optional)
        .stating("[emits.\"cart.filled\"]\nvalues = { product = \"text\" }\n[listens.\"acme/shop:sold\"]\nvalues = { product = \"text\" }\n")
        .with("module.wasm", &module("handler"))
}

/// What the runs of `cart` with `sandbox` give that are sent `sent`, where the test grants `grants`.
fn carted(sandbox: FakeSandbox, grants: &[Capability], sent: Sent) -> (Bench, StepResult) {
    let bench = Bench::new(&cart(), sandbox);
    let expect = Expectation::default();
    let trial = Trial {
        grants: Some(grants.iter().copied().collect()),
        ..trial(
            "events",
            vec![Step {
                shows: None,
                sent,
                services: Vec::new(),
                expect,
            }],
        )
    };
    let mut reports = bench.run(vec![trial]);
    let result = reports.remove(0).steps.remove(0).result;
    (bench, result)
}

/// The event `event` of `acme/shop`, with the values that `cart` uses.
pub fn sold(event: &str, during: EventName) -> Sent {
    let package = Package::plugin("acme/shop", "1.0.0")
        .subscribing(&["system.started"])
        .requesting(Capability::EmitEvents, Need::Required)
        .requesting(Capability::Log, Need::Optional)
        .stating(&format!(
            "[emits.\"{event}\"]\nvalues = {{ product = \"text\" }}\n"
        ))
        .with("module.wasm", &module("handler"));
    let bench = Bench::new(&package, FakeSandbox::default());
    let manifest = bench.load().unwrap().manifest().clone();
    let json = format!(r#"{{"event":"{event}","data":{{"product":"A-17"}}}}"#);
    let emission = Emission::parse(json.as_bytes(), &manifest.emits).unwrap();
    let shape = &manifest.emits.values().next().unwrap().shape;
    Sent::PluginEvent {
        event: emission.for_subscriber(manifest.id(), shape),
        during,
    }
}

const BOTH: [Capability; 2] = [Capability::EmitEvents, Capability::ObserveRequests];

/// specs/081-plugin-events/contracts/test-file.md.
#[test]
fn an_event_of_another_plugin_comes_with_the_part_of_an_only_subscriber() {
    let limits = InvocationLimits::STANDARD;
    for (during, whole) in [
        (
            EventName::ContentResolved,
            RequestBudget::STANDARD.share(1, &limits),
        ),
        (EventName::SystemStarted, (limits.work, limits.time)),
    ] {
        let (bench, result) = carted(FakeSandbox::default(), &BOTH, sold("sold", during));
        assert_eq!(result.outcome, Outcome::Completed);
        let calls = bench.sandbox.calls();
        let call = &calls[1];
        let part = RequestBudget::parts(whole, 1, &limits).unwrap();
        assert_eq!((call.work, call.time), part);
        let Some(application::extensions::Occurrence::Plugin {
            event,
            during: then,
        }) = &call.event
        else {
            panic!("{call:?}");
        };
        let name = PluginEventName::parse("acme/shop:sold").unwrap();
        assert_eq!((event.name(), *then), (&name, during.into()));
    }
}

#[test]
fn an_event_of_another_plugin_needs_a_subscription_and_the_grant_for_requests() {
    let run = |grants: &[Capability], sent| {
        let (bench, result) = carted(FakeSandbox::default(), grants, sent);
        (result.outcome, bench.sandbox.runs().len() - 1)
    };
    let emit = &BOTH[..1];
    let request = || sold("sold", EventName::ResponseSent);
    assert_eq!(run(emit, request()), (Outcome::NotSubscribed, 0));
    assert_eq!(run(&BOTH, request()), (Outcome::Completed, 1));
    let system = sold("sold", EventName::SystemStopping);
    assert_eq!(run(emit, system), (Outcome::Completed, 1));
    let other = sold("lost", EventName::SystemStopping);
    assert_eq!(run(&BOTH, other), (Outcome::NotSubscribed, 0));
}

#[test]
fn a_part_that_is_used_up_has_its_own_outcome() {
    let started = Invocation::ended(Ending::Completed);
    let sandbox = FakeSandbox::default().running(
        &module("handler"),
        [started, Invocation::ended(Ending::OutOfWork)],
    );
    let (_, result) = carted(sandbox, &BOTH, sold("sold", EventName::ContentResolved));
    assert_eq!(result.outcome, Outcome::UsedUp);
    assert!(Outcome::OverBudget.admits(result.outcome));
}

#[test]
fn what_a_plugin_emits_is_taken_as_a_server_takes_it_and_goes_nowhere() {
    let events = [
        r#"{"event":"cart.filled","data":{"product":"A"}}"#,
        r#"{"event":"cart.filled","data":{}}"#,
        r#"{"event":"cart.lost","data":{}}"#,
    ];
    let emitting = || FakeSandbox::default().emitting(&module("handler"), &events);
    let received = || Sent::Event(Inputs::defaults(EventName::RequestReceived));
    let (bench, result) = carted(emitting(), &BOTH, received());
    let emitted: Vec<_> = result
        .emitted
        .iter()
        .map(|one| one.to_json().to_string())
        .collect();
    assert_eq!(
        emitted,
        [r#"{"event":"cart.filled","values":{"product":"A"}}"#]
    );
    let refused = [(EmitRefusal::NotDeclared, 1), (EmitRefusal::Values, 1)];
    assert_eq!(result.not_emitted, refused.into());
    // The start and the handler.
    assert_eq!(bench.sandbox.runs().len(), 2);

    // The handler of such an event may emit none.
    let sent = sold("sold", EventName::ContentResolved);
    let (_, result) = carted(emitting(), &BOTH, sent);
    assert_eq!(result.emitted, []);
    assert_eq!(result.out_of_phase, [(HostCall::EventsEmit, 3)].into());

    let started = Invocation::ended(Ending::Completed);
    let fault = Invocation::ended(Ending::Fault {
        reason: "boom".to_owned(),
    });
    let failing = emitting().running(&module("handler"), [started, fault]);
    let (_, result) = carted(failing, &BOTH, received());
    assert_eq!(result.outcome, Outcome::Fault);
    assert_eq!(result.emitted, []);
}

/// The plugin `acme/shop`, with an endpoint that needs a proof and one that anybody may read.
fn shop() -> Package {
    Package::plugin("acme/shop", "1.0.0")
        .requesting(Capability::ServeEndpoints, Need::Optional)
        .requesting(Capability::EmitEvents, Need::Optional)
        .requesting(Capability::Log, Need::Optional)
        .stating(
            "[emits.\"cart.filled\"]\nvalues = { product = \"text\" }\n\
             [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\
             [endpoints.open]\nmethod = \"POST\"\npath = \"open\"\n\
             [endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{order}/paid\"\n\
             headers = [\"X-Kind\"]\nlargest_message = 8\n\
             proof = { signature = \"standard-webhooks\", secret = \"signing\" }\n",
        )
        .with("module.wasm", &module("asked"))
}

/// A secret of the form that Standard Webhooks wants.
const SECRET: &str = "whsec_bWFkZSB1cCBmb3IgdGhpcyB0ZXN0IGFuZCBmb3Igbm8gb3RoZXI=";

fn calling(method: &str, address: &str) -> EndpointSent {
    EndpointSent {
        address: address.to_owned(),
        method: method.to_owned(),
        headers: BTreeMap::new(),
        message: b"paid".to_vec(),
        signed: None,
    }
}

/// `sent`, signed with the plugin's secret at a moment.
fn signed_at(sent: EndpointSent, moment: Option<&str>) -> EndpointSent {
    EndpointSent {
        signed: Some(SignedBy {
            secret: SecretLabel::new("signing").unwrap(),
            at: moment.map(|moment| moment.parse().unwrap()),
        }),
        ..sent
    }
}

/// A test in which the plugin has `secret`.
fn with_secret(secret: Option<&str>, steps: Vec<EndpointSent>) -> Trial {
    let label = SecretLabel::new("signing").unwrap();
    let secret = secret.map(|secret| (label, MadeUpSecret::new(secret).unwrap()));
    let steps = steps.into_iter().map(|sent| Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Endpoint(sent),
        expect: Expectation::default(),
    });
    Trial {
        moment: "2026-12-23T10:00:00Z".parse().ok(),
        secrets: secret.into_iter().collect(),
        ..trial("calls", steps.collect())
    }
}

/// What the runs of `trial` give, after a start, where the handler gives `invocation`.
fn called(trial: Trial, invocation: Invocation) -> (Bench, Vec<StepResult>) {
    let started = Invocation::ended(Ending::Completed);
    let sandbox = FakeSandbox::default().running(&module("asked"), [started, invocation]);
    let bench = Bench::new(&shop(), sandbox);
    let report = bench.run(vec![trial]).remove(0);
    let results = report.steps.into_iter().map(|step| step.result).collect();
    (bench, results)
}

fn status(result: &StepResult) -> (Outcome, u16) {
    let reply = result.reply.as_ref();
    (result.outcome, reply.map_or(0, |reply| reply.status))
}

/// specs/027-plugin-endpoints US7 scenario 3: the statuses are those of contracts/http.md.
#[test]
fn a_request_that_a_server_refuses_gets_the_same_status() {
    let paid = || calling("POST", "/orders/17/paid");
    let long = |sent| EndpointSent {
        message: b"123456789".to_vec(),
        ..sent
    };
    let wrong = || EndpointSent {
        headers: BTreeMap::from([("webhook-signature".to_owned(), "v1,AAAA".to_owned())]),
        ..signed_at(paid(), None)
    };
    let old = "2026-12-23T09:00:00Z";
    let secret = Some(SECRET);
    let cases = [
        (
            secret,
            calling("GET", "/nothing"),
            (Outcome::NotCalled, 404),
        ),
        (
            secret,
            calling("POST", "/events.ics"),
            (Outcome::NotCalled, 405),
        ),
        (None, long(paid()), (Outcome::NoSecret, 503)),
        (Some("unfit"), paid(), (Outcome::NoSecret, 503)),
        // A length that is too large is refused before a proof is looked at.
        (secret, long(paid()), (Outcome::TooLarge, 413)),
        (
            secret,
            calling("GET", "/events.ics"),
            (Outcome::TooLarge, 413),
        ),
        (secret, paid(), (Outcome::Unproven, 401)),
        (
            secret,
            signed_at(paid(), Some(old)),
            (Outcome::Unproven, 401),
        ),
        (secret, wrong(), (Outcome::Unproven, 401)),
    ];
    for (secret, sent, expected) in cases {
        let shown = format!("{sent:?}");
        let answer = replied("{}", b"");
        let (bench, results) = called(with_secret(secret, vec![sent]), answer);
        assert_eq!(status(&results[0]), expected, "{shown}");
        assert_eq!(bench.sandbox.runs().len(), 1, "{shown}");
        // Why is said, but for an address where nothing is, and never with the secret.
        let reason = results[0].fault.clone().unwrap_or_default();
        assert_eq!(reason.is_empty(), expected.0 == Outcome::NotCalled);
        assert!(!reason.contains(secret.unwrap_or("unfit")), "{reason}");
    }
}

#[test]
fn an_endpoint_that_is_not_granted_is_not_there() {
    for grants in [BTreeSet::from([Capability::Log]), BTreeSet::new()] {
        let trial = Trial {
            grants: Some(grants),
            ..with_secret(None, vec![calling("POST", "/open")])
        };
        let (_, results) = called(trial, replied("{}", b""));
        assert_eq!(status(&results[0]), (Outcome::NotCalled, 404));
    }
    // Neither is one of a plugin that is not loaded.
    let started = Invocation::ended(Ending::OutOfWork);
    let bench = Bench::new(
        &shop(),
        FakeSandbox::default().running(&module("asked"), [started]),
    );
    let report = bench.run(vec![with_secret(None, vec![calling("POST", "/open")])]);
    assert_eq!(
        status(&report[0].steps[0].result),
        (Outcome::NotLoaded, 404)
    );
}

#[test]
fn a_handler_is_asked_what_a_server_asks_it() {
    let sent = EndpointSent {
        headers: BTreeMap::from([
            ("x-kind".to_owned(), "card".to_owned()),
            ("x-other".to_owned(), "no".to_owned()),
        ]),
        ..signed_at(calling("POST", "/orders/17/paid?source=shop"), None)
    };
    let answer = replied(
        r#"{"status":201,"type":"application/json","headers":[["vary","X-Kind"],["cache-control","public, max-age=9"]]}"#,
        b"{}",
    );
    let trial = with_secret(Some(SECRET), vec![sent]);
    let (bench, results) = called(trial, answer);
    let result = &results[0];
    assert_eq!(result.outcome, Outcome::Completed);
    let reply = result.reply.as_ref().unwrap();
    assert_eq!((reply.status, &*reply.content), (201, &b"{}"[..]));
    assert_eq!(reply.of(), Some("application/json"));
    assert_eq!(reply.headers["vary"], "X-Kind");
    // What was proven is kept by nobody.
    assert_eq!(reply.headers["cache-control"], "no-store");
    assert_eq!(bench.sandbox.messages(), [b"paid"]);
    let calls = bench.sandbox.calls();
    let asked = calls[1].endpoint.as_ref().unwrap();
    assert_eq!(asked.number, 2);
    let expected = [
        r#""path":"/_whisper/plugins/acme/shop/orders/17/paid""#,
        r#""query":{"source":["shop"]}"#,
        r#""moment":"2026-12-23T10:00:00Z""#,
        r#""order":"17""#,
        r#""x-kind":"card""#,
    ];
    for part in expected {
        assert!(asked.request.contains(part), "{}", asked.request);
    }
    assert!(!asked.request.contains("x-other"), "{}", asked.request);
}

#[test]
fn an_answer_is_judged_as_a_server_judges_it() {
    let open = |method: &str, address: &str| {
        with_secret(
            None,
            vec![EndpointSent {
                message: Vec::new(),
                ..calling(method, address)
            }],
        )
    };
    let text = r#"{"type":"text/plain"}"#;
    let (_, results) = called(open("GET", "/events.ics"), replied(text, b"a"));
    assert_eq!(results[0].reply.as_ref().unwrap().content, b"a");
    let (_, results) = called(open("HEAD", "/events.ics"), replied(text, b"a"));
    let reply = results[0].reply.as_ref().unwrap();
    assert_eq!(
        (reply.of(), &*reply.content),
        (Some("text/plain"), &b""[..])
    );
    let (_, results) = called(open("POST", "/open"), replied(r#"{"redirect":"/a/"}"#, b""));
    assert_eq!(results[0].reply.as_ref().unwrap().redirect(), Some("/a/"));

    let away = replied(r#"{"redirect":"https://example.org/"}"#, b"");
    let (_, results) = called(open("POST", "/open"), away);
    assert_eq!(status(&results[0]), (Outcome::BadAnswer, 500));
    assert!(results[0].fault.is_some());
    let failed = || Invocation::ended(Ending::OutOfWork);
    let (_, results) = called(open("POST", "/open"), failed());
    assert_eq!(status(&results[0]), (Outcome::OutOfWork, 500));
    let (_, results) = called(open("POST", "/open"), Invocation::ended(Ending::Busy));
    assert_eq!(status(&results[0]), (Outcome::Busy, 503));

    // Failures in a row bring the plugin into quarantine, as on a server.
    let many = with_secret(None, vec![calling("POST", "/open"); Health::FAILURES + 1]);
    let (_, results) = called(many, failed());
    let last = results.last().unwrap();
    assert_eq!(status(last), (Outcome::Quarantined, 503));
    assert_eq!(
        last.reply,
        Some(Replied {
            status: 503,
            ..Replied::default()
        })
    );
}

#[test]
fn what_an_endpoint_emits_is_reported_unless_it_failed() {
    let event = r#"{"event":"cart.filled","data":{"product":"A"}}"#;
    let emitted = |head: &str| {
        let started = Invocation::ended(Ending::Completed);
        let sandbox = FakeSandbox::default()
            .emitting(&module("asked"), &[event])
            .running(&module("asked"), [started, replied(head, b"")]);
        let bench = Bench::new(&shop(), sandbox);
        let open = with_secret(None, vec![calling("POST", "/open")]);
        let report = bench.run(vec![open]).remove(0);
        report.steps[0].result.emitted.len()
    };
    assert_eq!(emitted(r#"{"status":202}"#), 1);
    assert_eq!(emitted(r#"{"status":999}"#), 0);
}

/// The plugin `acme/adapts`, which needs the setting `currency` and may read settings.
fn adapts() -> Package {
    Package::plugin("acme/adapts", "1.0.0")
        .subscribing(&["system.started"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ReadSettings, Need::Optional)
        .stating("[settings.currency]\ntype = \"text\"\nrequired = true\n[settings.days]\ntype = \"integer\"\ndefault = 14\n")
        .with("module.wasm", &module("handler"))
}

/// specs/029-extension-configuration/contracts/test-file.md.
#[test]
fn a_test_gives_an_extension_its_settings_as_a_server_does() {
    let names = ["currency", "days"];
    let sandbox = FakeSandbox::default().reading(&module("handler"), &names);
    let bench = Bench::new(&adapts(), sandbox);
    let package = bench.load().unwrap();
    let declared = &package.manifest().settings;
    let (values, wrong) = declared.read(&[("currency", Written::Text("EUR"))]);
    assert!(wrong.is_empty(), "{wrong:?}");
    let settings = GivenSettings {
        values,
        refused: Vec::new(),
    };
    let steps = || vec![step(EventName::SystemStarted, Expectation::default())];
    let given = Trial {
        settings: settings.clone(),
        ..trial("given", steps())
    };
    let denied = Trial {
        grants: Some(BTreeSet::new()),
        settings,
        ..trial("denied", steps())
    };
    let expected = Trial {
        refused_settings: ["currency".to_owned()].into(),
        ..trial("expected", Vec::new())
    };
    let reports = bench.run(vec![given, denied, expected, trial("missing", steps())]);
    let passed: Vec<_> = reports.iter().map(TrialReport::passed).collect();
    assert_eq!(passed, [true, true, true, false]);
    let read = names.map(str::to_owned).into_iter();
    let values = [r#""EUR""#, "14"].map(|value| Some(value.to_owned()));
    // At the start and in the step.
    let read: Vec<_> = read.zip(values).collect();
    assert_eq!(bench.sandbox.read(), [&read[..], &read].concat());
    let result = &reports[1].steps[0].result;
    assert_eq!(result.denied, [(Capability::ReadSettings, 2)].into());
    // A server would not load it, so nothing was sent.
    let refused = RefusedSetting {
        setting: "currency".to_owned(),
        message: "`currency` needs a value, and has none".to_owned(),
    };
    for (report, differences) in [(&reports[2], 0), (&reports[3], 1)] {
        assert_eq!(report.steps, []);
        assert_eq!(report.refused_settings, std::slice::from_ref(&refused));
        assert_eq!(report.differences.len(), differences);
    }
}

/// specs/036-content-components contracts/sdk.md: a component is shown as on a site, and no code runs.
#[test]
fn a_component_is_shown_without_running_anything() {
    let package = Package::plugin("acme/shop", "1.0.0");
    let package = package
        .manifest_with("\"^0.3\"", "\"^0.3.13\"")
        .stating(&testkit::components::declared());
    let bench = Bench::new(&package, FakeSandbox::default());
    let using = |body: &str, html: Option<&str>, problems: &[&str]| Trial {
        name: body.to_owned(),
        component: Some(ComponentUse {
            body: body.to_owned(),
            library: None,
            html: html.map(str::to_owned),
            problems: problems.iter().map(|one| (*one).to_owned()).collect(),
        }),
        ..Trial::default()
    };
    let notice = "<div>\n  <p><strong>Warning</strong></p>\n  <p>Tin</p>\n</div>";
    let button = "<acme-shop-button to=\"../pages/a/about.md#team\" label=\"x\" />";
    let link = "<a href=\"/about/#team\" title=\"x\">x</a>";
    let picture = "<acme-shop-picture file=\"../../media/a/b.png?x\" alt=\"B\" />";
    let shown = "<figure><img src=\"/media/a/b.png?x\" alt=\"B\"></figure>";
    let there = "<acme-shop-button to=\"https://example.org/a\" label=\"x\" />";
    let elsewhere = "<a href=\"https://example.org/a\" title=\"x\">x</a>";
    let wrong = "<acme-shop-notice kind=\"odd\">Tin</acme-shop-notice>\n<acme-shop-button to=\"javascript:x\" label=\"x\" />\n\
                 <use-pattern name=\"a\" />";
    let codes = [
        "invalid-component-value",
        "invalid-component-value",
        "unknown-pattern",
    ];
    let reports = bench.run(vec![
        using(
            "<acme-shop-notice kind=\"warning\">Tin</acme-shop-notice>",
            Some(notice),
            &[],
        ),
        using(button, Some(link), &[]),
        using(picture, Some(shown), &[]),
        using(there, Some(elsewhere), &[]),
        using(wrong, Some("<p>Tin</p>"), &codes),
        using(wrong, None, &codes),
        using("a", Some("<p>b</p>"), &["unknown-value"]),
        using("<acme-shop-facts />", None, &[]),
        using(&format!("{} x", ">".repeat(101)), Some("x"), &[]),
    ]);
    assert!(reports.iter().all(|report| report.steps.is_empty()));
    assert_eq!(bench.sandbox.runs(), []);
    let differences: Vec<_> = reports
        .iter()
        .map(|report| {
            report
                .differences
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(differences.get(..6).unwrap(), vec![Vec::<String>::new(); 6]);
    assert_eq!(
        differences.get(6..).unwrap(),
        [
            vec![
                "problems: expected unknown-value, found none".to_owned(),
                "html: expected <p>b</p>, found <p>a</p>".to_owned(),
            ],
            vec![
                "problems: expected none, found missing-value (`time` of `<acme-shop-facts>` is required)".to_owned(),
            ],
            vec![
                "component: expected Markdown that a site takes, found a body that has more than 100 elements inside \
                 each other"
                    .to_owned(),
            ],
        ]
    );
}

/// specs/037-media-references contracts/sdk.md: a test shows media of the library that it has, and nothing without one.
#[test]
fn a_library_is_shown_as_on_a_site() {
    let media = "[media]\ndescription = \"x\"\naddress = \"https://{account}.example/{name}\"\n\
        [media.variants]\nwidths = [320]\naddress = \"https://{account}.example/{width}/{name}\"\n\
        [media.local]\naddress = \"https://{account}.example/{width}/of/{address}\"\n\
        [media.values.account]\ndescription = \"x\"\n";
    let package = Package::plugin("acme/photocloud", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .requesting(Capability::ServeMedia, Need::Required)
        .stating(media);
    let bench = Bench::new(&package, FakeSandbox::default());
    let about = |text: &str| ShownText::new(text, ShownText::DESCRIPTION).unwrap();
    let account = SettingName::new("account").unwrap();
    let variants = WrittenVariants {
        widths: Widths::new(&[320]).unwrap(),
        address: "https://{account}.example/{width}/{name}",
        local: Some("https://{account}.example/{width}/of/{address}"),
    };
    let provider = MediaProvider::new(
        about("x"),
        ProviderValues::new(BTreeMap::from([(account.clone(), about("x"))])).unwrap(),
        "https://{account}.example/{name}",
        Some(variants),
    )
    .unwrap();
    let source = LibrarySource {
        plugin: ExtensionId::parse("acme/photocloud").unwrap(),
        values: BTreeMap::from([(account, SourceValue::new("regatta").unwrap())]),
    };
    let library = Library::granted(LibraryName::new("test").unwrap(), &source, &provider).unwrap();
    let using = |body: &str, library: Option<&Library>, html: &str| Trial {
        name: body.to_owned(),
        component: Some(ComponentUse {
            body: body.to_owned(),
            library: library.cloned(),
            html: Some(html.to_owned()),
            problems: Vec::new(),
        }),
        ..Trial::default()
    };
    let start = "![Start](library:test/2026/start.jpg)";
    let shown = "<img src=\"https://regatta.example/2026/start.jpg\" alt=\"Start\" \
        srcset=\"https://regatta.example/320/2026/start.jpg 320w\">";
    let own = "<img src=\"/media/a.jpg\" alt=\"A\" \
        srcset=\"https://regatta.example/320/of/https%3A%2F%2Fexample.com%2Fmedia%2Fa.jpg 320w\">";
    let sheet = "<a href=\"https://regatta.example/a.pdf\">Sheet</a>";
    let with = Some(&library);
    let reports = bench.run(vec![
        using(start, with, shown),
        using("![A](../../media/a.jpg)", with, own),
        using("[Sheet](library:test/a.pdf)", with, sheet),
        // No address in a `srcset` can end with a comma, so that such a picture has none.
        using(
            "![A](library:test/a.jpg#x,)",
            with,
            "<img src=\"https://regatta.example/a.jpg#x,\" alt=\"A\">",
        ),
        using(
            "![A](../../media/a.svg#top)",
            with,
            "<img src=\"/media/a.svg#top\" alt=\"A\">",
        ),
        using(
            "![A](https://example.org/a.jpg)",
            with,
            "<img src=\"https://example.org/a.jpg\" alt=\"A\">",
        ),
        using("[Sheet](library:other/a.pdf)", with, "<p>Sheet</p>"),
        using(start, None, "<p>Start</p>"),
    ]);
    let differences: Vec<_> = { reports.iter() }
        .flat_map(|report| report.differences.iter().map(ToString::to_string))
        .collect();
    assert_eq!(differences, Vec::<String>::new());
}
