//! What testing a plugin records: the span `whisper.extension.test` with the plugin, how many tests
//! ran, and how many failed (specs/024-extension-sdk/contracts/library-api.md).

use std::path::Path;

use application::extensions::{TrialLoadPorts, TrialPorts, load_trial, run_trial};
use domain::extension::trial::{Expectation, Inputs, Outcome, Sent, Step, TestFile, Trial};
use domain::extension::{Capability, EventName, Need};
use testkit::fakes::{
    FakeConfigurationFiles, FakeExtensionStates, FakeMarkup, FakeMetrics, FakeModuleReader,
    FakePackageFiles, FakeSandbox, FakeTemplates, proposing,
};
use testkit::packages::{Package, modules};
use testkit::telemetry::capture;

#[test]
fn a_run_records_the_plugin_and_its_tests() {
    let folder = Path::new("/p");
    let package = Package::plugin("acme/hello", "1.0.0")
        .subscribing(&["request.received"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Required)
        .with("module.wasm", &modules::echoing(1));
    let files = package.add_to(FakePackageFiles::default(), folder);
    let documents = FakeConfigurationFiles::default().with_flat_documents();
    let modules =
        FakeModuleReader::default().shaping(&modules::echoing(1), modules::echoing_shape());
    let sandbox = FakeSandbox::default();
    let load = TrialLoadPorts {
        files: &files,
        documents: &documents,
        modules: &modules,
        sandbox: &sandbox,
        templates: &FakeTemplates::default(),
    };
    let Ok(loaded) = load_trial(&load, folder) else {
        panic!("the package is refused");
    };
    let metrics = FakeMetrics::default();
    let Ok(proposing) = proposing(TestFile::BASE, None) else {
        panic!("the address is refused");
    };
    let ports = TrialPorts {
        sandbox: &sandbox,
        states: FakeExtensionStates::default,
        metrics: &metrics,
        proposing: &proposing,
    };
    let trial = |name: &str, outcome| Trial {
        name: name.to_owned(),
        steps: vec![Step {
            shows: None,
            services: Vec::new(),
            sent: Sent::Event(Inputs::defaults(EventName::RequestReceived)),
            expect: Expectation {
                outcome: Some(outcome),
                ..Expectation::default()
            },
        }],
        ..Trial::default()
    };
    let file = TestFile {
        site: None,
        tests: vec![
            trial("passes", Outcome::Completed),
            trial("passes too", Outcome::Completed),
            trial("fails", Outcome::Fault),
        ],
    };
    let (_, captured) = capture(|_| run_trial(&ports, &FakeMarkup, &loaded, &file));
    let spans: Vec<[String; 3]> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.test")
        .map(|span| {
            ["extension", "tests", "failed"]
                .map(|name| span.fields.get(name).cloned().unwrap_or_default())
        })
        .collect();
    assert_eq!(spans, [["acme/hello", "3", "1"].map(str::to_owned)]);
    let invoked = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.invoke")
        .count();
    assert_eq!(invoked, 3);
}
