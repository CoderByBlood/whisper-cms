//! The toolchain adapter: builds plugin projects with `cargo`, or with Node.js and the
//! `AssemblyScript` compiler, and writes package folders (specs/024-extension-sdk research R2, R5,
//! R6, R11).
//!
//! [`Compilers`] runs programs only in a project's folder, with their output in the project's
//! target directory. [`Folders`] writes each file through a temporary file in the same folder.

mod assemblyscript;
mod assemblyscript_endpoints;
mod assemblyscript_events;
mod assemblyscript_services;
mod assemblyscript_settings;
mod cargo;
mod declared;
mod folder;
mod module;
mod run;
mod settings;

use std::path::{Path, PathBuf};

use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::extension::project::{Built, Language};

pub use folder::Folders;

/// Builds plugin projects with the compilers of their language: `cargo` for Rust, and Node.js
/// with the project's own `AssemblyScript` compiler and Binaryen for `AssemblyScript`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compilers {
    cargo: PathBuf,
    node: PathBuf,
}

impl Compilers {
    /// Compilers that run `cargo` and `node` as the system finds them.
    #[must_use]
    pub fn new() -> Self {
        Self::with_programs("cargo", "node")
    }

    /// Compilers that run `cargo` and `node` from where they are given, such as a path that has
    /// none, to see what a machine without them is told.
    #[must_use]
    pub fn with_programs(cargo: impl Into<PathBuf>, node: impl Into<PathBuf>) -> Self {
        Self {
            cargo: cargo.into(),
            node: node.into(),
        }
    }
}

impl Default for Compilers {
    fn default() -> Self {
        Self::new()
    }
}

impl Toolchain for Compilers {
    fn language(&self, project: &Path) -> Result<Language, ToolchainError> {
        if !project.is_dir() {
            return Err(ToolchainError::NoProject {
                project: project.to_path_buf(),
            });
        }
        let has = |language: Language| project.join(language.settings_file()).is_file();
        let found: Vec<Language> = Language::ALL.into_iter().filter(|one| has(*one)).collect();
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(ToolchainError::Refused {
                reason: format!(
                    "`{}` has neither a `Cargo.toml` nor a `package.json`; make a plugin with \
                     `whisper extension new`",
                    project.display()
                ),
            }),
            _ => Err(ToolchainError::Refused {
                reason: format!(
                    "`{}` has both a `Cargo.toml` and a `package.json`, so its language cannot be \
                     told; keep the one of its language",
                    project.display()
                ),
            }),
        }
    }

    fn settings(&self, project: &Path, language: Language) -> Result<RawSettings, ToolchainError> {
        let project = absolute(project);
        match language {
            Language::Rust => cargo::settings(&self.cargo, &project),
            Language::AssemblyScript => assemblyscript::settings(&project),
        }
    }

    fn compile(&self, project: &Path, language: Language) -> Result<Built, ToolchainError> {
        let project = absolute(project);
        match language {
            Language::Rust => cargo::compile(&self.cargo, &project),
            Language::AssemblyScript => assemblyscript::compile(&self.node, &project),
        }
    }
}

/// `path` from the root, without asking the file system, so that it has no prefix of its own.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or(path.to_path_buf())
}
