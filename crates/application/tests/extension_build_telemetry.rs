//! What a build records: the span `whisper.extension.build` with its language, outcome, and reason,
//! and never what the project's files say (specs/024-extension-sdk/contracts/library-api.md).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use application::extensions::{BuildPorts, RawSettings, build};
use domain::endpoint::Endpoints;
use domain::extension::EventName;
use domain::extension::HostRequirement;
use domain::extension::project::{Built, Language};
use domain::service::Services;
use domain::setting::SettingDeclarations;
use testkit::fakes::{
    FakeConfigurationFiles, FakeModuleReader, FakePackageFiles, FakeProject, FakeTemplates,
    FakeToolchain, MemoryFolder,
};
use testkit::packages::modules;
use testkit::telemetry::capture;

/// The fields `language`, `outcome`, and `reason` of each build that building `settings` recorded.
fn recorded(settings: RawSettings) -> Vec<[String; 3]> {
    let project = Path::new("/work/hello");
    let host_interface = HostRequirement::parse("^0.3").ok();
    let built = host_interface.map(|host_interface| Built {
        module: modules::echoing(1),
        handled: BTreeSet::from([EventName::RequestReceived]),
        emits: BTreeMap::new(),
        listens: BTreeMap::new(),
        endpoints: Endpoints::default(),
        services: Services::default(),
        settings: SettingDeclarations::default(),
        routes: None,
        host_interface,
    });
    let toolchain = FakeToolchain::default().with(
        project,
        FakeProject {
            language: Ok(Language::AssemblyScript),
            settings: Ok(settings),
            compiled: built.ok_or(application::extensions::ToolchainError::Refused {
                reason: "no host interface".to_owned(),
            }),
        },
    );
    let documents = FakeConfigurationFiles::default().with_flat_documents();
    let modules =
        FakeModuleReader::default().shaping(&modules::echoing(1), modules::echoing_shape());
    let folder = MemoryFolder::default();
    let ports = BuildPorts {
        toolchain: &toolchain,
        documents: &documents,
        modules: &modules,
        folder: &folder,
        files: &FakePackageFiles::default(),
        templates: &FakeTemplates::default(),
    };
    let (_, captured) = capture(|_| build(&ports, project, &project.join("package")));
    let text = format!("{:?}{:?}", captured.spans, captured.events);
    assert!(!text.contains("SECRET"), "{text}");
    captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.extension.build")
        .map(|span| {
            ["language", "outcome", "reason"]
                .map(|name| span.fields.get(name).cloned().unwrap_or_default())
        })
        .collect()
}

#[test]
fn a_build_records_its_language_outcome_and_reason() {
    let settings = RawSettings {
        id: Some("acme/hello".to_owned()),
        version: Some("0.1.0".to_owned()),
        name: Some("SECRET".to_owned()),
        description: Some("SECRET".to_owned()),
        ..RawSettings::default()
    };
    let row = |outcome: &str, reason: &str| ["assemblyscript", outcome, reason].map(str::to_owned);
    assert_eq!(recorded(settings.clone()), [row("built", "none")]);
    let refused = RawSettings {
        version: Some("SECRET".to_owned()),
        ..settings
    };
    assert_eq!(recorded(refused), [row("refused", "invalid-value")]);
}
