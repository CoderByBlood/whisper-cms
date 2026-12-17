//! A source repository built with the `git` program, and a scratch directory for clones.

#![expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]

use std::fs;
use std::path::{Path, PathBuf};

use adapter_git::GixRepositories;
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::CommitId;
use tempfile::TempDir;
use testkit::conformance::repository::RepositoryFixture;
use testkit::git::Git;

/// A source repository at `<scratch>/source`, whose first branch is `main`, and the adapter.
pub struct GitFixture {
    pub scratch: TempDir,
    pub git: Git,
    pub repositories: GixRepositories,
}

impl Default for GitFixture {
    fn default() -> Self {
        Self::with(GixRepositories::default())
    }
}

impl GitFixture {
    pub fn with(repositories: GixRepositories) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let git = Git::new(scratch.path()).unwrap();
        git.init(&scratch.path().join("source"), "main").unwrap();
        Self {
            scratch,
            git,
            repositories,
        }
    }

    pub fn source_path(&self) -> PathBuf {
        self.scratch.path().join("source")
    }
}

impl RepositoryFixture for GitFixture {
    type Repositories = GixRepositories;

    fn repositories(&self) -> &GixRepositories {
        &self.repositories
    }

    fn source(&self) -> RepositorySource {
        RepositorySource::Local(self.source_path())
    }

    fn commit(&self, branch: &BranchName, files: &[(&str, &[u8])]) -> Result<CommitId, String> {
        self.git
            .commit(&self.source_path(), branch.as_str(), files, "change")
    }

    fn rewrite(&self, branch: &BranchName) -> Result<CommitId, String> {
        self.git.rewrite(&self.source_path(), branch.as_str())
    }

    fn destination(&self, name: &str) -> PathBuf {
        self.scratch.path().join(name)
    }

    fn occupy(&self, name: &str) -> Result<PathBuf, String> {
        let path = self.destination(name);
        fs::create_dir_all(&path)
            .and_then(|()| fs::write(path.join("notes.txt"), "mine"))
            .map(|()| path)
            .map_err(|error| error.to_string())
    }

    fn edit(&self, clone: &Path, path: &str, content: &[u8]) -> Result<(), String> {
        fs::write(clone.join(path), content).map_err(|error| error.to_string())
    }
}
