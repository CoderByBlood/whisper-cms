//! A site's Git repository as the rest of the system sees it (Principle X;
//! specs/007-git-repository-access/data-model.md "Domain"): object ids, paths inside commits, tree
//! entries, what a pull did to each environment branch, and what an integrity check found.

mod id;
mod path;
mod pull;
mod report;

pub use id::{CommitId, ObjectId, ObjectKind};
pub use path::RepositoryPath;
pub use pull::{BranchUpdate, PullOutcome, UpdateStatus, WorkingCopyUpdate};
pub use report::{CheckedOut, EnvironmentHead, IntegrityProblem, IntegrityReport};

use std::fmt;

/// What a tree entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// A regular file.
    File,
    /// A file with the executable bit.
    ExecutableFile,
    /// A directory (a tree).
    Directory,
    /// A symbolic link; never followed.
    Link,
    /// A submodule commit; never followed.
    Submodule,
}

impl EntryKind {
    /// The kind's name, such as `executable file`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::ExecutableFile => "executable file",
            Self::Directory => "directory",
            Self::Link => "link",
            Self::Submodule => "submodule",
        }
    }
}

impl fmt::Display for EntryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One entry of a directory in a commit's tree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TreeEntry {
    /// The entry's name: one path component.
    pub name: String,
    /// What it is.
    pub kind: EntryKind,
}
