//! The ports extension packages are read, checked, sealed, and placed through
//! (specs/020-extension-packages/contracts/library-api.md).

use std::path::{Path, PathBuf};

use domain::extension::{FileList, InvocationLimits, ModuleShape, PackagePath};
use domain::repository::RepositoryPath;

use super::CheckError;
use crate::configuration::{ReadError, WriteError};
use crate::content::ContentEntry;

/// What is below a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entries {
    /// Every entry that is not a folder, at any depth, in order of path, compared component by
    /// component. Links are listed and never followed; folders that cannot be read are listed as
    /// [`crate::content::EntryKind::Unreadable`] and not entered.
    pub found: Vec<ContentEntry>,
    /// Whether these are all; else there are more entries or more folders than were asked for, and
    /// `found` has some of them.
    pub complete: bool,
}

/// Reads packages, from folders or a commit, without changing anything.
pub trait PackageFiles {
    /// What is below `root`. Stops after `most` entries and after `most` folders, `root` not
    /// counted, so that its time and memory are bounded whatever is there.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`] when nothing is at `root`, [`ReadError::IsLink`] when `root` is a
    /// link, and [`ReadError::Unreadable`] when it is not a folder or cannot be read.
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError>;

    /// The bytes of the regular file at `path`, refusing links. Reads at most one byte more than
    /// `limit`.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`], [`ReadError::IsLink`], [`ReadError::TooLarge`] when it has more
    /// than `limit` bytes, or [`ReadError::Unreadable`].
    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError>;
}

/// Why a module is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModuleError {
    /// A WebAssembly component, of which a module is one part.
    #[error("it is a WebAssembly component, not a module")]
    Component,
    /// Not a valid module of WebAssembly 2.0 without vector instructions.
    #[error(
        "it is not valid WebAssembly 2.0 without vector instructions at byte {offset}: {reason}"
    )]
    Invalid {
        /// Where, counted from 0.
        offset: usize,
        /// Why.
        reason: String,
    },
    /// More than [`domain::extension::ModuleLimits`] allows.
    #[error("it would take too much to check: {reason}")]
    TooComplex {
        /// What there is too much of, and how much there may be.
        reason: String,
    },
    /// It has a start section, so that loading it would run code.
    #[error("it runs code by being loaded, in a start section")]
    StartSection,
    /// Its memory is larger at the beginning than an extension may have.
    #[error(
        "its memory begins with {pages} pages of 64 KiB, and at most {} are allowed",
        InvocationLimits::STANDARD.memory >> 16
    )]
    MemoryTooLarge {
        /// How many pages it begins with.
        pages: u64,
    },
}

/// Checks WebAssembly modules without running them.
pub trait ModuleReader {
    /// What each of `modules` imports and exports, if it is a valid module of WebAssembly 2.0 without
    /// vector instructions, without a start section, with no more memory at the beginning than
    /// [`InvocationLimits::memory`], no more imports than [`ModuleShape::IMPORTS`], and otherwise
    /// within [`domain::extension::ModuleLimits`]: one result for each, in their order, the same for
    /// the same bytes on every machine. At most [`domain::extension::ModuleLimits::AT_ONCE`] are
    /// checked at the same moment. Callers give at most
    /// [`domain::extension::ModuleLimits::TOGETHER`] bytes, or one larger module.
    fn check(&self, modules: &[&[u8]]) -> Vec<Result<ModuleShape, ModuleError>>;
}

/// Writes what sealing adds to a package folder.
pub trait PackageSeal {
    /// Removes the signature in `folder`, if there is one, and only then writes `list` as the list
    /// of files. No other file is touched. Wherever it stops, the folder never has a
    /// signature beside a list it was not made for.
    ///
    /// # Errors
    ///
    /// [`WriteError`].
    fn seal(&self, folder: &Path, list: &FileList) -> Result<(), WriteError>;
}

/// Why a package folder was not written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FolderError {
    /// The folder has files that a build does not write, which are not to be lost.
    #[error(
        "`{}` has files that a build does not write: {}",
        folder.display(),
        files.join(", ")
    )]
    Occupied {
        /// The folder.
        folder: PathBuf,
        /// Those files, by their paths in the folder.
        files: Vec<String>,
    },
    /// The file system refused.
    #[error("could not write `{}`: {reason}", path.display())]
    Io {
        /// Where.
        path: PathBuf,
        /// The operating system's explanation.
        reason: String,
    },
}

/// Writes the package folder that a build makes (specs/024-extension-sdk research R11).
pub trait PackageFolder {
    /// Makes `folder` hold `files`, each at its path in the package, creating it if it is not
    /// there. A list of files and a signature that it has are removed, as they no longer match, and
    /// so are a module that `files` does not have, and everything else in the `templates/` and `assets/` of a
    /// package. Each file is wholly the
    /// old or the new one, wherever it stops.
    ///
    /// # Errors
    ///
    /// [`FolderError::Occupied`], and nothing is written, when `folder` has any other file or
    /// folder, or `templates/` or `assets/` without a manifest beside them, which are then no
    /// package's; [`FolderError::Io`].
    fn replace(&self, folder: &Path, files: &[(PackagePath, Vec<u8>)]) -> Result<(), FolderError>;
}

/// Why a package was not placed. The working copy is as it was.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlaceError {
    /// Something is there already, and it was not to be replaced.
    #[error("there is something already")]
    Occupied,
    /// Another install is at work in this repository.
    #[error("another install is running; try again when it has ended")]
    Busy,
    /// A file could not be had, or was no longer what was checked.
    #[error(transparent)]
    Source(CheckError),
    /// The file system refused.
    #[error("could not write `{}`: {reason}", path.display())]
    Io {
        /// Where.
        path: PathBuf,
        /// The operating system's explanation.
        reason: String,
    },
}

/// Places packages in the working copy of a site repository. Nothing is committed, and Git's index
/// and branches are left alone.
pub trait PackagePlace {
    /// Writes exactly `files` to a new folder at `at`, wholly or not at all, each with its path
    /// within the package. With `replace`, what is there gives way. Also makes sure that Git keeps
    /// every file of every package unchanged and leaves none out, with `extensions/.gitattributes`
    /// and `extensions/.gitignore` (research R12). An interrupted replacement is first put right,
    /// as by [`PackagePlace::recover`].
    ///
    /// `files` gives each file when it is about to be written; its first error ends the install.
    ///
    /// # Errors
    ///
    /// [`PlaceError`].
    fn place(
        &self,
        at: &RepositoryPath,
        files: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>,
        replace: bool,
    ) -> Result<(), PlaceError>;

    /// Puts back the package that an interrupted replacement had taken away, if its place is still
    /// empty, and clears away what was left. Says whether it put one back.
    ///
    /// # Errors
    ///
    /// [`PlaceError::Busy`] and [`PlaceError::Io`].
    fn recover(&self) -> Result<bool, PlaceError>;

    /// Where a package waits to be put back by [`PackagePlace::recover`], if one does. Changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// [`PlaceError::Io`].
    fn unfinished(&self) -> Result<Option<RepositoryPath>, PlaceError>;
}
