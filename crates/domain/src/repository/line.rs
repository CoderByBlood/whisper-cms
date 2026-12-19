//! A branch's own history: its commits in order, and the files that differ between them
//! (specs/015-redirects/data-model.md "Repository").

use std::fmt;

use jiff::Timestamp;

use super::{CommitId, ObjectId, RepositoryPath};

/// The id of a file's bytes: equal bytes have equal ids.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlobId(ObjectId);

impl BlobId {
    /// The blob id with these bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        Self(ObjectId::from_bytes(bytes))
    }

    /// The id's bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 20] {
        self.0.as_bytes()
    }
}

impl fmt::Display for BlobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One commit of a branch's own line: the branch's commit, its first parent, and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineCommit {
    /// The commit.
    pub id: CommitId,
    /// When it was committed, as the committer said.
    pub time: Timestamp,
}

impl LineCommit {
    /// The commit `id`, committed `seconds` after the start of 1970 in UTC. A time that no
    /// calendar date has becomes the nearest that one has, because whoever makes a commit
    /// chooses its time.
    ///
    /// ```
    /// use domain::repository::{CommitId, LineCommit};
    ///
    /// let commit = LineCommit::new(CommitId::from_bytes([1; 20]), 1_767_225_600);
    /// assert_eq!(commit.time.to_string(), "2026-01-01T00:00:00Z");
    /// ```
    #[must_use]
    pub fn new(id: CommitId, seconds: i64) -> Self {
        let nearest = if seconds < 0 {
            Timestamp::MIN
        } else {
            Timestamp::MAX
        };
        Self {
            id,
            time: Timestamp::from_second(seconds).unwrap_or(nearest),
        }
    }
}

/// A file that differs between two commits. A link, a submodule, and a folder are not files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// The file.
    pub path: RepositoryPath,
    /// Its bytes in the earlier commit; `None` when it was not there.
    pub was: Option<BlobId>,
    /// Its bytes in the later commit; `None` when it is not there.
    pub is: Option<BlobId>,
}
