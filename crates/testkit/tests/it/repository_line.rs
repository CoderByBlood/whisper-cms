//! The conformance suite of a branch's own line names each rule that a repository breaks
//! (specs/015-redirects/contracts/library-api.md).

use std::path::{Path, PathBuf};

use application::repository::{
    Beginning, BranchMove, ChangedPath, CommitRecord, GitError, RemoteCredentials,
    SiteRepositories, SiteRepository, TreeReadError, WorkingFiles,
};
use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::repository::{
    BlobId, CheckedOut, CommitId, FileChange, IntegrityReport, LineCommit, ObjectId,
    RepositoryPath, TreeEntry, UncommittedChange, VerifiedRecord, WorkingCopyUpdate,
};
use testkit::conformance::repository::{Names, RepositoryFixture, TreeChange, check_line};
use testkit::fakes::{FakeRepositories, FakeRepository};

use crate::repository_conformance::Fake;

/// The rule a repository breaks.
#[derive(Clone, Copy, Debug)]
enum Fault {
    NewestFirst,
    Unsorted,
    NothingWithoutEarlier,
    LinksAsFiles,
    NoLimit,
    MissingIsEmpty,
    WholeLine,
    AbsentIsSomething,
}

/// Repositories that break one rule.
struct Broken {
    inner: FakeRepositories,
    fault: Fault,
}

/// A repository that breaks one rule.
struct BrokenRepository {
    inner: FakeRepository,
    fault: Fault,
}

impl SiteRepositories for Broken {
    type Repository = BrokenRepository;

    fn open(&self, path: &Path) -> Result<Option<BrokenRepository>, GitError> {
        self.inner.open(path).map(|found| {
            found.map(|inner| BrokenRepository {
                inner,
                fault: self.fault,
            })
        })
    }

    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        start: &CommitId,
        credentials: &impl RemoteCredentials,
    ) -> Result<BrokenRepository, GitError> {
        self.inner
            .clone_from(source, path, start, credentials)
            .map(|inner| BrokenRepository {
                inner,
                fault: self.fault,
            })
    }
}

impl SiteRepository for BrokenRepository {
    fn head(&self, branch: &BranchName) -> Result<Option<CommitId>, GitError> {
        self.inner.head(branch)
    }
    fn checked_out(&self) -> Result<Option<CheckedOut>, GitError> {
        self.inner.checked_out()
    }
    fn fetch(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        self.inner.fetch(source, branches, credentials)
    }
    fn remote_heads(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        self.inner.remote_heads(source, branches, credentials)
    }
    fn unfinished(&self) -> bool {
        self.inner.unfinished()
    }
    fn finish(&self) -> Result<(), GitError> {
        self.inner.finish()
    }
    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError> {
        self.inner.contains(descendant, ancestor)
    }
    fn holds(&self, commit: &CommitId) -> Result<bool, GitError> {
        self.inner.holds(commit)
    }
    fn first_parents(&self, tip: &CommitId, until: &CommitId) -> Result<Vec<CommitId>, GitError> {
        self.inner.first_parents(tip, until)
    }
    fn commits(&self, hidden: &[CommitId], tip: &CommitId) -> Result<Vec<CommitRecord>, GitError> {
        self.inner.commits(hidden, tip)
    }
    fn changed_paths(&self, commit: &CommitId) -> Result<Vec<ChangedPath>, GitError> {
        self.inner.changed_paths(commit)
    }
    fn verified(&self) -> Result<VerifiedRecord, GitError> {
        self.inner.verified()
    }
    fn record_verified(&self, record: &VerifiedRecord) -> Result<(), GitError> {
        self.inner.record_verified(record)
    }
    fn move_branches(&self, moves: &[BranchMove]) -> Result<(), GitError> {
        self.inner.move_branches(moves)
    }
    fn update_working_copy(&self) -> Result<WorkingCopyUpdate, GitError> {
        self.inner.update_working_copy()
    }
    fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>, GitError> {
        self.inner.uncommitted(under)
    }
    fn unfinished_update(&self) -> Result<Option<CommitId>, GitError> {
        self.inner.unfinished_update()
    }
    fn verify(
        &self,
        environments: &Environments,
        trusted: Option<&CommitId>,
        files: WorkingFiles,
    ) -> Result<IntegrityReport, GitError> {
        self.inner.verify(environments, trusted, files)
    }
    fn list(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
    ) -> Result<Vec<TreeEntry>, TreeReadError> {
        self.inner.list(commit, path)
    }
    fn read(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        limit: u64,
    ) -> Result<Vec<u8>, TreeReadError> {
        self.inner.read(commit, path, limit)
    }
    fn beginning(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        most: usize,
    ) -> Result<Beginning, TreeReadError> {
        self.inner.beginning(commit, path, most)
    }

    fn line(&self, tip: &CommitId, known: Option<&CommitId>) -> Result<Vec<LineCommit>, GitError> {
        let known = known.filter(|_| !matches!(self.fault, Fault::WholeLine));
        match (self.inner.line(tip, known), self.fault) {
            (Ok(mut line), Fault::NewestFirst) => {
                line.reverse();
                Ok(line)
            }
            (Err(_), Fault::MissingIsEmpty) => Ok(Vec::new()),
            (line, _) => line,
        }
    }

    fn changed_files(
        &self,
        commit: &CommitId,
        before: Option<&CommitId>,
        under: &[RepositoryPath],
    ) -> Result<Vec<FileChange>, GitError> {
        let mut changes = self.inner.changed_files(commit, before, under)?;
        match self.fault {
            Fault::Unsorted => changes.reverse(),
            Fault::NothingWithoutEarlier if before.is_none() => changes.clear(),
            Fault::LinksAsFiles => changes.iter_mut().for_each(|change| {
                // A file that became a link stays, as if the link were one.
                change.is = change.is.take().or_else(|| change.was.clone());
            }),
            _ => {}
        }
        Ok(changes)
    }

    fn objects(
        &self,
        commit: &CommitId,
        paths: &[RepositoryPath],
    ) -> Result<Vec<Option<ObjectId>>, GitError> {
        let ids = self.inner.objects(commit, paths);
        ids.map(|mut ids| {
            if matches!(self.fault, Fault::AbsentIsSomething) {
                let nothing = ObjectId::from_bytes([0; 20]);
                for id in &mut ids {
                    id.get_or_insert_with(|| nothing.clone());
                }
            }
            ids
        })
    }

    fn read_blob(&self, blob: &BlobId, limit: u64) -> Result<Vec<u8>, TreeReadError> {
        let limit = if matches!(self.fault, Fault::NoLimit) {
            u64::MAX
        } else {
            limit
        };
        self.inner.read_blob(blob, limit)
    }
}

/// The fixture over [`Broken`].
struct Fixture {
    fake: Fake,
    broken: Broken,
}

impl RepositoryFixture for Fixture {
    type Repositories = Broken;

    fn repositories(&self) -> &Broken {
        &self.broken
    }
    fn source(&self) -> RepositorySource {
        self.fake.source()
    }
    fn commit(&self, branch: &BranchName, files: &[(&str, &[u8])]) -> Result<CommitId, String> {
        self.fake.commit(branch, files)
    }
    fn change(
        &self,
        branch: &BranchName,
        seconds: i64,
        changes: &[(&str, TreeChange<'_>)],
    ) -> Result<CommitId, String> {
        self.fake.change(branch, seconds, changes)
    }
    fn rewrite(&self, branch: &BranchName) -> Result<CommitId, String> {
        self.fake.rewrite(branch)
    }
    fn merge(&self, branch: &BranchName, other: &BranchName) -> Result<CommitId, String> {
        self.fake.merge(branch, other)
    }
    fn destination(&self, name: &str) -> PathBuf {
        self.fake.destination(name)
    }
    fn occupy(&self, name: &str) -> Result<PathBuf, String> {
        self.fake.occupy(name)
    }
    fn edit(&self, clone: &Path, path: &str, content: &[u8]) -> Result<(), String> {
        self.fake.edit(clone, path, content)
    }
}

#[test]
fn each_broken_rule_of_a_line_is_named() {
    let names = Names::new().unwrap();
    for (fault, rule) in [
        (Fault::NewestFirst, "oldest first"),
        (Fault::WholeLine, "from a known one on"),
        (Fault::Unsorted, "sorted by path"),
        (
            Fault::NothingWithoutEarlier,
            "when there is no earlier commit",
        ),
        (Fault::LinksAsFiles, "count links as absent"),
        (Fault::NoLimit, "refuse one larger than the limit"),
        (Fault::MissingIsEmpty, "report a missing object as damage"),
        (Fault::AbsentIsSomething, "none for what is absent"),
    ] {
        let fake = Fake::new();
        let broken = Broken {
            inner: fake.repositories.clone(),
            fault,
        };
        let error = check_line(&Fixture { fake, broken }, &names).unwrap_err();
        assert!(error.contains(rule), "{fault:?}: {error}");
    }
}
