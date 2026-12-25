//! The ports the configuration use cases need (contracts/library-api.md). Their conformance
//! suites are in `testkit::conformance`.

use std::path::{Path, PathBuf};

use domain::configuration::{InstanceSettings, SiteConfiguration};
use domain::policy::{ExtensionId, Role, SignerRule};

use super::{Position, SourceFile};
use crate::policy::Identities;

/// Whether a file may be reached through a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Links {
    /// A link is followed. Local settings may be links: container platforms mount them so.
    Allowed,
    /// A link is refused. The site configuration must be a regular file in the repository.
    Refused,
}

/// Why a configuration file could not be read and parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// Nothing exists at the path.
    NotFound,
    /// It exists but cannot be read, for the reason given.
    Unreadable {
        /// The operating system's explanation.
        reason: String,
    },
    /// It is larger than `limit` bytes.
    TooLarge {
        /// The most bytes allowed.
        limit: u64,
    },
    /// It is not UTF-8; `position` is where the first invalid byte is.
    NotUtf8 {
        /// Where decoding failed.
        position: Position,
    },
    /// It starts with a byte-order mark.
    ByteOrderMark,
    /// It is a link, and links are refused.
    IsLink,
    /// It is not valid in the file format; every error found, with its position.
    Syntax(Vec<(Position, String)>),
}

/// The outcome of preparing the directory for a new site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prepared {
    /// The directory did not exist and was created.
    Created,
    /// The directory already existed and was empty.
    ExistedEmpty,
}

/// Why a file or directory could not be written or removed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("could not write `{}`: {kind}", path.display())]
pub struct WriteError {
    /// The path written to.
    pub path: PathBuf,
    /// What went wrong.
    pub kind: WriteErrorKind,
}

/// What went wrong when writing.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WriteErrorKind {
    /// A file already exists there, and files are never replaced.
    #[error("it already exists")]
    AlreadyExists,
    /// The directory is not empty.
    #[error("the directory is not empty")]
    NotEmpty,
    /// The path, or its parent, is not a directory or does not exist.
    #[error("it is not a directory, or its parent does not exist")]
    NotADirectory,
    /// Another input or output error.
    #[error("{reason}")]
    Io {
        /// The operating system's explanation.
        reason: String,
    },
}

/// Reads, writes, and removes configuration files and site directories.
pub trait ConfigurationFiles {
    /// Reads and parses the file at `path`, refusing it if it is a link and `links` is
    /// [`Links::Refused`]. A file may have at most 1 MiB, and `site.toml` 4 MiB.
    ///
    /// # Errors
    ///
    /// A [`ReadError`] naming why the file cannot be used.
    fn read(&self, path: &Path, links: Links) -> Result<SourceFile, ReadError>;

    /// Reads the file at `path` as text, under the rules of [`ConfigurationFiles::read`]: size,
    /// UTF-8 without a byte-order mark, and links.
    ///
    /// # Errors
    ///
    /// A [`ReadError`] other than [`ReadError::Syntax`].
    fn read_text(&self, path: &Path, links: Links) -> Result<String, ReadError>;

    /// Parses `bytes`, read from somewhere other than the file system, such as a commit, as
    /// [`ConfigurationFiles::read`] parses a file: the same limits, encoding, and syntax.
    /// Problems and the result name `path`.
    ///
    /// # Errors
    ///
    /// [`ReadError::TooLarge`], [`ReadError::ByteOrderMark`], [`ReadError::NotUtf8`], and
    /// [`ReadError::Syntax`].
    fn parse(&self, path: &Path, bytes: &[u8]) -> Result<SourceFile, ReadError>;

    /// Checks `bytes` as [`ConfigurationFiles::read_text`] checks a file, and gives them as text.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::parse`], other than [`ReadError::Syntax`].
    fn parse_text(&self, bytes: &[u8]) -> Result<String, ReadError>;

    /// The paths of the entries of the directory `directory`, in byte order of their names. It
    /// does not look inside them.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`] when nothing is there, or [`ReadError::Unreadable`].
    fn list(&self, directory: &Path) -> Result<Vec<PathBuf>, ReadError>;

    /// Whether anything exists at `path`.
    fn exists(&self, path: &Path) -> bool;

    /// Makes `path` an empty directory: creates it if it is missing and its parent exists, or
    /// accepts it if it exists and is empty.
    ///
    /// # Errors
    ///
    /// [`WriteErrorKind::NotEmpty`] when it has any entry, [`WriteErrorKind::NotADirectory`] when
    /// it is not a directory or its parent does not exist, and [`WriteErrorKind::Io`] otherwise.
    /// Nothing is created on error.
    fn prepare_directory(&self, path: &Path) -> Result<Prepared, WriteError>;

    /// Creates the directory `path`, whose parent exists.
    ///
    /// # Errors
    ///
    /// [`WriteErrorKind::AlreadyExists`] when something is there, or another [`WriteErrorKind`].
    fn create_directory(&self, path: &Path) -> Result<(), WriteError>;

    /// Writes `site` as a new site configuration file at `path`, with explanatory comments.
    ///
    /// # Errors
    ///
    /// [`WriteErrorKind::AlreadyExists`] when a file is there (it is never replaced), or another
    /// [`WriteErrorKind`]; a file whose writing failed is removed.
    fn write_site_configuration(
        &self,
        path: &Path,
        site: &SiteConfiguration,
    ) -> Result<(), WriteError>;

    /// Writes `settings` as a new local settings file at `path`, creating missing parent
    /// directories.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::write_site_configuration`].
    fn write_settings(&self, path: &Path, settings: &InstanceSettings) -> Result<(), WriteError>;

    /// Writes `roles` as a new policy file of `kind = "roles"` at `path`, with a comment
    /// explaining each role, creating a missing parent directory.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::write_site_configuration`].
    fn write_roles(&self, path: &Path, roles: &[Role]) -> Result<(), WriteError>;

    /// Writes `identities` as a new policy file of `kind = "identities"` at `path`, creating a
    /// missing parent directory.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::write_site_configuration`].
    fn write_identities(&self, path: &Path, identities: &Identities) -> Result<(), WriteError>;

    /// Writes `rules` as a new policy file of `kind = "signers"` at `path`, creating a missing
    /// parent directory.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::write_site_configuration`].
    fn write_signers(&self, path: &Path, rules: &[SignerRule]) -> Result<(), WriteError>;

    /// Writes `text` as a new file at `path`, creating a missing parent directory.
    ///
    /// # Errors
    ///
    /// As [`ConfigurationFiles::write_site_configuration`].
    fn write_text(&self, path: &Path, text: &str) -> Result<(), WriteError>;

    /// Puts `text` in the place of what the file at `path` has, all at once: whoever reads it gets the
    /// old text or the new one.
    ///
    /// # Errors
    ///
    /// A [`WriteError`] when it cannot be written; the file then has its old text.
    fn replace_text(&self, path: &Path, text: &str) -> Result<(), WriteError>;

    /// Removes the file at `path`.
    ///
    /// # Errors
    ///
    /// A [`WriteError`] when it cannot be removed.
    fn remove_file(&self, path: &Path) -> Result<(), WriteError>;

    /// Removes the directory at `path` and everything in it.
    ///
    /// # Errors
    ///
    /// A [`WriteError`] when it cannot be removed.
    fn remove_directory(&self, path: &Path) -> Result<(), WriteError>;
}

/// Why the setting `theme` was not added to a site configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotAdded {
    /// The site names a theme already.
    #[error("it names a theme already")]
    Named,
    /// There is no line `[site]` after which the setting could be written.
    #[error("it has no line `[site]`")]
    NoTable,
}

/// Adds the setting `theme` to the text of a site configuration (specs/032-default-theme research R13).
pub trait ThemeSettingFile {
    /// `text`, a valid site configuration, with one more line, that names the theme `id`. Every other byte
    /// is as it was, comments and line ends too; and all other settings have the values that they had.
    ///
    /// # Errors
    ///
    /// [`NotAdded`].
    fn with_theme(&self, text: &str, id: &ExtensionId) -> Result<String, NotAdded>;
}

/// Why a repository could not be created.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("could not create a Git repository at `{}`: {reason}", path.display())]
pub struct InitializeError {
    /// Where the repository was to be created.
    pub path: PathBuf,
    /// The Git library's explanation.
    pub reason: String,
}

/// Creates site repositories.
pub trait RepositoryInitializer {
    /// Creates an empty repository with a work tree at `path`, whose `HEAD` is
    /// `refs/heads/main`, with no commits, independent of any user or system Git configuration.
    ///
    /// # Errors
    ///
    /// An [`InitializeError`] when `path` is already a repository or cannot be written.
    fn initialize(&self, path: &Path) -> Result<(), InitializeError>;
}
