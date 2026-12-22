//! The port that builds the projects of plugins and themes: it tells their language, reads their settings, and
//! compiles them (specs/024-extension-sdk/contracts/library-api.md).

use std::path::{Path, PathBuf};

use domain::extension::project::{Built, Language};

pub use domain::extension::project::RawSettings;

/// Why a project could not be read or compiled.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ToolchainError {
    /// Nothing is at the project's folder.
    #[error("there is no project at `{}`", project.display())]
    NoProject {
        /// Where it was looked for.
        project: PathBuf,
    },
    /// A program that the build needs is not installed.
    #[error("`{tool}` is needed, and is not installed; {install}")]
    Missing {
        /// The program, or the part of a toolchain, such as a target of Rust.
        tool: String,
        /// How to install it.
        install: String,
    },
    /// The compiler stopped, and said why.
    #[error("the compiler stopped:\n{output}")]
    Failed {
        /// What it wrote, unchanged.
        output: String,
    },
    /// The project is not one that can be built, such as one with neither or both manifests.
    #[error("{reason}")]
    Refused {
        /// Why, and what to do.
        reason: String,
    },
}

/// Builds projects of plugins and themes with their own language's tools. Runs programs only in the project's
/// folder and the folder where it builds.
pub trait Toolchain {
    /// The language of the project at `project`: Rust when it has a `Cargo.toml`, `AssemblyScript` when
    /// it has a `package.json`.
    ///
    /// # Errors
    ///
    /// [`ToolchainError::NoProject`] when there is nothing at `project`, and
    /// [`ToolchainError::Refused`] when it has both manifests or neither.
    fn language(&self, project: &Path) -> Result<Language, ToolchainError>;

    /// The settings of the project at `project`, in `language`, as its files have them.
    ///
    /// # Errors
    ///
    /// [`ToolchainError::Missing`] when a program that reads them is not installed,
    /// [`ToolchainError::Failed`] when it fails, and [`ToolchainError::Refused`] when they cannot
    /// be read.
    fn settings(&self, project: &Path, language: Language) -> Result<RawSettings, ToolchainError>;

    /// Compiles the project at `project`, in `language`, into a module, with the events that it
    /// handles, or the routes that it answers, and the range of the host interface that its SDK works
    /// with.
    ///
    /// # Errors
    ///
    /// [`ToolchainError::Missing`] when a program is not installed, [`ToolchainError::Failed`] with
    /// the compiler's own output when it fails, and [`ToolchainError::Refused`] when the project
    /// is not one of the SDK, such as an export that is no event, or a route that is none or
    /// conflicts with another.
    fn compile(&self, project: &Path, language: Language) -> Result<Built, ToolchainError>;
}
