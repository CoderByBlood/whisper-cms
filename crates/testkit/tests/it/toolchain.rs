//! The fake `Toolchain` against its conformance suite (specs/024-extension-sdk).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::extension::EventName;
use domain::extension::project::{Built, Language};
use testkit::conformance::toolchain::{Projects, check};
use testkit::fakes::{FakeProject, FakeToolchain};

fn settings() -> RawSettings {
    RawSettings {
        id: Some("acme/hello".to_owned()),
        version: Some("0.1.0".to_owned()),
        ..RawSettings::default()
    }
}

fn projects<'a>(settings: &'a RawSettings, handled: &'a BTreeSet<EventName>) -> Projects<'a> {
    Projects {
        missing: Path::new("/missing"),
        both: Path::new("/both"),
        neither: Path::new("/neither"),
        good: Path::new("/good"),
        language: Language::Rust,
        settings,
        handled,
        emits: None,
        listens: None,
        endpoints: None,
        services: None,
        configured: None,
        routes: None,
    }
}

#[test]
fn the_fake_toolchain_conforms() -> Result<(), String> {
    let handled = BTreeSet::from([EventName::RequestReceived]);
    let good = FakeProject::plugin(
        Language::Rust,
        settings(),
        "(module (memory (export \"memory\") 1))",
        &[EventName::RequestReceived],
    )?;
    let fake = FakeToolchain::default()
        .with(Path::new("/both"), FakeProject::refused("both"))
        .with(Path::new("/neither"), FakeProject::refused("neither"))
        .with(Path::new("/good"), good);
    check(&fake, &projects(&settings(), &handled))?;
    assert_eq!(fake.compiled(), [PathBuf::from("/good")]);
    let refused = ToolchainError::Refused {
        reason: "both".to_owned(),
    };
    let both = Path::new("/both");
    assert_eq!(fake.settings(both, Language::Rust), Err(refused.clone()));
    assert_eq!(
        fake.compile(both, Language::AssemblyScript).err(),
        Some(refused)
    );
    Ok(())
}

#[test]
fn a_plugin_of_the_fake_must_be_a_module() {
    let made = FakeProject::plugin(Language::Rust, settings(), "(module", &[]);
    assert_eq!(made.err(), Some("no module: (module".to_owned()));
}

/// Builds nothing, and tells nothing apart.
struct Broken;

impl Toolchain for Broken {
    fn language(&self, _: &Path) -> Result<Language, ToolchainError> {
        Ok(Language::AssemblyScript)
    }

    fn settings(&self, _: &Path, _: Language) -> Result<RawSettings, ToolchainError> {
        Ok(RawSettings::default())
    }

    fn compile(&self, _: &Path, _: Language) -> Result<Built, ToolchainError> {
        Err(ToolchainError::Failed {
            output: "error[E0560]".to_owned(),
        })
    }
}

#[test]
fn the_suite_names_every_rule_that_does_not_hold() {
    let handled = BTreeSet::new();
    let error = check(&Broken, &projects(&settings(), &handled)).err();
    let rules = error
        .as_deref()
        .map_or(0, |text| text.matches("must").count());
    assert_eq!(rules, 13, "{error:?}");
}
