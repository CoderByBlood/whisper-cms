//! A difference between the working copy and the checked-out commit
//! (specs/010-content-index/data-model.md `repository::UncommittedChange`).

use std::cmp::Ordering;
use std::fmt;

/// A file of the working copy that differs from the checked-out commit. `path` is relative to the
/// repository, with `/` separators. Changes sort by path, then as changed, missing, added.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum UncommittedChange {
    /// A tracked file whose bytes differ from the commit.
    Changed {
        /// The file.
        path: String,
    },
    /// A tracked file absent from the working copy.
    Missing {
        /// The file.
        path: String,
    },
    /// A file that is not tracked.
    Added {
        /// The file.
        path: String,
    },
}

impl UncommittedChange {
    /// The file's path in the repository.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            Self::Changed { path } | Self::Missing { path } | Self::Added { path } => path,
        }
    }

    /// The change's kind: `changed`, `missing`, or `added`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Changed { .. } => "changed",
            Self::Missing { .. } => "missing",
            Self::Added { .. } => "added",
        }
    }

    /// The position of the kind in the order of changes.
    const fn rank(&self) -> u8 {
        match self {
            Self::Changed { .. } => 0,
            Self::Missing { .. } => 1,
            Self::Added { .. } => 2,
        }
    }
}

impl Ord for UncommittedChange {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.path(), self.rank()).cmp(&(other.path(), other.rank()))
    }
}

impl PartialOrd for UncommittedChange {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for UncommittedChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind(), self.path())
    }
}
