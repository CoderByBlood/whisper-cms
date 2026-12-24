//! The fake of the `Toolchain` port.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::endpoint::Endpoints;
use domain::extension::EventName;
use domain::extension::HostRequirement;
use domain::extension::project::{Built, Language};
use domain::service::Services;
use domain::setting::SettingDeclarations;

/// What the fake gives for one project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeProject {
    /// What [`Toolchain::language`] gives.
    pub language: Result<Language, ToolchainError>,
    /// What [`Toolchain::settings`] gives.
    pub settings: Result<RawSettings, ToolchainError>,
    /// What [`Toolchain::compile`] gives.
    pub compiled: Result<Built, ToolchainError>,
}

impl FakeProject {
    /// A project in `language` with `settings`, which compiles to the module of `wat`, handling
    /// `handled`, for the host interface `^0.3`.
    ///
    /// # Errors
    ///
    /// A message when `wat` is no module.
    pub fn plugin(
        language: Language,
        settings: RawSettings,
        wat: &str,
        handled: &[EventName],
    ) -> Result<Self, String> {
        let parts = wat::parse_str(wat)
            .ok()
            .zip(HostRequirement::parse("^0.3").ok());
        let (module, host_interface) = parts.ok_or_else(|| format!("no module: {wat}"))?;
        Ok(Self {
            language: Ok(language),
            settings: Ok(settings),
            compiled: Ok(Built {
                module,
                handled: handled.iter().copied().collect::<BTreeSet<_>>(),
                emits: BTreeMap::new(),
                listens: BTreeMap::new(),
                endpoints: Endpoints::default(),
                services: Services::default(),
                settings: SettingDeclarations::default(),
                routes: None,
                host_interface,
            }),
        })
    }

    /// A project whose language cannot be told, for `reason`.
    #[must_use]
    pub fn refused(reason: &str) -> Self {
        let error = ToolchainError::Refused {
            reason: reason.to_owned(),
        };
        Self {
            language: Err(error.clone()),
            settings: Err(error.clone()),
            compiled: Err(error),
        }
    }
}

/// Plugin projects in memory, each with what it gives, and the projects it compiled.
#[derive(Debug, Default)]
pub struct FakeToolchain {
    projects: BTreeMap<PathBuf, FakeProject>,
    // Interior mutability: the port compiles through `&self`, and tests inspect the calls
    // afterwards. A `Mutex` keeps the fake `Sync`.
    compiled: Mutex<Vec<PathBuf>>,
}

impl FakeToolchain {
    /// A fake with `project` at `path`.
    #[must_use]
    pub fn with(mut self, path: &Path, project: FakeProject) -> Self {
        self.projects.insert(path.to_path_buf(), project);
        self
    }

    /// The projects that were compiled, in order.
    #[must_use]
    pub fn compiled(&self) -> Vec<PathBuf> {
        self.compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The project at `path`.
    fn project(&self, path: &Path) -> Result<&FakeProject, ToolchainError> {
        self.projects
            .get(path)
            .ok_or_else(|| ToolchainError::NoProject {
                project: path.to_path_buf(),
            })
    }
}

impl Toolchain for FakeToolchain {
    fn language(&self, project: &Path) -> Result<Language, ToolchainError> {
        self.project(project)
            .and_then(|found| found.language.clone())
    }

    fn settings(&self, project: &Path, _: Language) -> Result<RawSettings, ToolchainError> {
        self.project(project)
            .and_then(|found| found.settings.clone())
    }

    fn compile(&self, project: &Path, _: Language) -> Result<Built, ToolchainError> {
        self.compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(project.to_path_buf());
        self.project(project)
            .and_then(|found| found.compiled.clone())
    }
}
