//! The conformance suite of the `Toolchain` port.

use std::collections::{BTreeMap, BTreeSet};
use std::mem::discriminant;
use std::path::Path;

use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::endpoint::Endpoints;
use domain::extension::project::Language;
use domain::extension::{EventName, HostInterface};
use domain::plugin_event::{Declaration, EventShape, LocalEventName, PluginEventName};
use domain::service::Services;
use domain::setting::SettingDeclarations;
use domain::theme::Routes;

use super::verdict;

/// The projects that the suite looks at.
#[derive(Clone, Copy, Debug)]
pub struct Projects<'a> {
    /// A folder where nothing is.
    pub missing: &'a Path,
    /// A project with both a `Cargo.toml` and a `package.json`.
    pub both: &'a Path,
    /// A folder with neither.
    pub neither: &'a Path,
    /// A plugin or a theme of the SDK that compiles.
    pub good: &'a Path,
    /// Its language.
    pub language: Language,
    /// Its settings.
    pub settings: &'a RawSettings,
    /// The events that it handles.
    pub handled: &'a BTreeSet<EventName>,
    /// The events that it declares for other plugins, if any.
    pub emits: Option<&'a BTreeMap<LocalEventName, Declaration>>,
    /// The events of other plugins that it listens to, if any.
    pub listens: Option<&'a BTreeMap<PluginEventName, EventShape>>,
    /// The addresses at which it answers, if any.
    pub endpoints: Option<&'a Endpoints>,
    /// The services that it calls, if any.
    pub services: Option<&'a Services>,
    /// The settings that it declares, if any.
    pub configured: Option<&'a SettingDeclarations>,
    /// The routes that it answers, when it is a theme.
    pub routes: Option<&'a Routes>,
}

/// Checks that `toolchain` tells no project from one of the wrong shape, and the language,
/// settings, and module of a good one; the module handles `projects.handled`, emits, listens to, and
/// answers at what the project says, and works with this version of the host interface.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(toolchain: &impl Toolchain, projects: &Projects<'_>) -> Result<(), String> {
    // Compared without a `match`, so that every implementation runs the same code here.
    let refusal = discriminant(&ToolchainError::Refused {
        reason: String::new(),
    });
    let refused = |path| {
        toolchain
            .language(path)
            .err()
            .map(|error| discriminant(&error))
            == Some(refusal)
    };
    let missing = toolchain.language(projects.missing)
        == Err(ToolchainError::NoProject {
            project: projects.missing.to_path_buf(),
        });
    let language = toolchain.language(projects.good) == Ok(projects.language);
    let settings = toolchain
        .settings(projects.good, projects.language)
        .as_ref()
        == Ok(projects.settings);
    let built = toolchain.compile(projects.good, projects.language);
    let module = built
        .as_ref()
        .is_ok_and(|built| built.module.starts_with(b"\0asm"));
    let handled = built
        .as_ref()
        .is_ok_and(|built| &built.handled == projects.handled);
    let told = built.as_ref().is_ok_and(|built| {
        let emits = (!built.emits.is_empty()).then_some(&built.emits);
        let listens = (!built.listens.is_empty()).then_some(&built.listens);
        (emits, listens) == (projects.emits, projects.listens)
    });
    let endpoints = built.as_ref().is_ok_and(|built| {
        let endpoints = (!built.endpoints.is_empty()).then_some(&built.endpoints);
        endpoints == projects.endpoints
    });
    let services = built.as_ref().is_ok_and(|built| {
        let services = (!built.services.is_empty()).then_some(&built.services);
        services == projects.services
    });
    let configured = built.as_ref().is_ok_and(|built| {
        let settings = (!built.settings.is_empty()).then_some(&built.settings);
        settings == projects.configured
    });
    let routes = built
        .as_ref()
        .is_ok_and(|built| built.routes.as_ref() == projects.routes);
    let host = built
        .as_ref()
        .is_ok_and(|built| built.host_interface.check(&HostInterface::CURRENT).is_ok());
    verdict(
        "Toolchain",
        [
            (missing, "a folder without a project must give `NoProject`"),
            (
                refused(projects.both),
                "a project with both manifests must be refused",
            ),
            (
                refused(projects.neither),
                "a folder with neither manifest must be refused",
            ),
            (
                language,
                "the language of a project must be told by its manifest",
            ),
            (
                settings,
                "the settings must be read as the project has them",
            ),
            (module, "compiling must give a module"),
            (
                handled,
                "the module must handle the events that the project handles",
            ),
            (
                told,
                "the module must emit and listen to the events of plugins that the project declares",
            ),
            (
                endpoints,
                "the module must answer at the endpoints that the project declares",
            ),
            (
                services,
                "the module must call the services that the project declares",
            ),
            (
                configured,
                "the build must give the settings that the project declares, in their order",
            ),
            (
                routes,
                "the module must answer the routes of a theme, in their order",
            ),
            (
                host,
                "the module must work with this version of the host interface",
            ),
        ],
    )
}
