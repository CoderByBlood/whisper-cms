//! The use cases of the site repository.

use std::time::Instant;

use domain::configuration::{
    BranchName, EnvironmentName, Environments, InstanceSettings, RepositorySource,
};
use domain::repository::{
    BranchUpdate, CommitId, EnvironmentHead, IntegrityReport, PullOutcome, RepositoryPath,
    TreeEntry,
};
use tracing::Span;

use super::{
    BranchMove, GitError, RemoteCredentials, SiteRepositories, SiteRepository, TreeReadError,
    decide,
};
use crate::telemetry::catalogue::{GIT_DURATION, GIT_OPERATIONS};
use crate::telemetry::{Label, Metrics};

/// The largest file [`read_environment`] returns: 16 MiB (FR-014).
pub const READ_LIMIT: u64 = 16 * 1024 * 1024;

/// Opens the site repository of `settings`, or clones it from their `repository` when the site
/// directory holds none (FR-001 to FR-003, FR-016a). Returns the repository and whether it was
/// cloned. Records operation `open`, and `clone` when it clones.
///
/// # Errors
///
/// [`GitError::NoSource`] when there is no repository and nothing to clone it from,
/// [`GitError::UnsupportedRemote`] for an SSH address, before anything is contacted or created,
/// and the errors of [`SiteRepositories::open`] and [`SiteRepositories::clone_from`].
pub fn open_or_clone<R: SiteRepositories>(
    repositories: &R,
    settings: &InstanceSettings,
    credentials: &impl RemoteCredentials,
    metrics: &impl Metrics,
) -> Result<(R::Repository, bool), GitError> {
    let path = settings.site_directory().repository();
    let opened = observe(metrics, "open", None, None, || repositories.open(&path));
    opened.and_then(|existing| match existing {
        Some(repository) => Ok((repository, false)),
        None => observe(metrics, "clone", None, Some(Instant::now()), || {
            settings
                .repository()
                .ok_or(GitError::NoSource)
                .and_then(supported)
                .and_then(|source| repositories.clone_from(source, &path, credentials))
                .map(|repository| (repository, true))
        }),
    })
}

/// Pulls every environment branch of `environments` from `source`: fetches them, moves each
/// whose remote history contains its local commit, in one transaction, refuses the others, and
/// then updates the working copy (FR-004 to FR-007). An interrupted working-copy update is
/// finished. Records operation `pull` and its duration.
///
/// # Errors
///
/// [`GitError::NoSource`] when `source` is `None`, [`GitError::UnsupportedRemote`] for an SSH
/// address, and the errors of the [`SiteRepository`] operations it uses. A refused branch is not
/// an error: it is in the outcome.
pub fn pull(
    repository: &impl SiteRepository,
    source: Option<&RepositorySource>,
    environments: &Environments,
    credentials: &impl RemoteCredentials,
    metrics: &impl Metrics,
) -> Result<PullOutcome, GitError> {
    observe(metrics, "pull", None, Some(Instant::now()), || {
        let source = source.ok_or(GitError::NoSource).and_then(supported)?;
        let mapped: Vec<(EnvironmentName, BranchName)> = environments
            .iter()
            .map(|(environment, branch)| (environment.clone(), branch.clone()))
            .collect();
        let branches: Vec<BranchName> = mapped.iter().map(|(_, branch)| branch.clone()).collect();
        let fetched = repository.fetch(source, &branches, credentials)?;
        let updates = mapped
            .into_iter()
            .map(|(environment, branch)| {
                let remote = remote_commit(&fetched, &branch);
                let local = repository.head(&branch)?;
                let contains = match (&local, &remote) {
                    (Some(local), Some(remote)) if local != remote => {
                        repository.contains(remote, local)?
                    }
                    _ => false,
                };
                Ok(BranchUpdate {
                    environment,
                    branch,
                    status: decide(local, remote, contains),
                })
            })
            .collect::<Result<Vec<_>, GitError>>()?;
        repository.move_branches(&moves(&updates))?;
        let working_copy = repository.update_working_copy()?;
        Ok(PullOutcome {
            updates,
            working_copy,
        })
    })
}

/// Checks the site repository: every environment's branch, every object in their histories, and
/// the working copy (FR-008, FR-009). Writes nothing. Records operation `verify` and its
/// duration.
///
/// # Errors
///
/// The errors of [`SiteRepository::verify`]; problems found are in the report, not errors.
pub fn check_integrity(
    repository: &impl SiteRepository,
    environments: &Environments,
    metrics: &impl Metrics,
) -> Result<IntegrityReport, GitError> {
    observe(metrics, "verify", None, Some(Instant::now()), || {
        repository.verify(environments)
    })
}

/// The environment named `name`, its branch, and the branch's head commit (FR-012).
///
/// # Errors
///
/// [`GitError::UnknownEnvironment`] for an environment `environments` does not define, and the
/// errors of [`SiteRepository::head`].
pub fn environment_head(
    repository: &impl SiteRepository,
    environments: &Environments,
    name: &str,
) -> Result<EnvironmentHead, GitError> {
    let (environment, branch) = environments
        .iter()
        .find(|(environment, _)| environment.as_str() == name)
        .map(|(environment, branch)| (environment.clone(), branch.clone()))
        .ok_or_else(|| GitError::UnknownEnvironment {
            environment: name.to_owned(),
            defined: environments.iter().map(|(e, _)| e.clone()).collect(),
        })?;
    repository.head(&branch).map(|commit| EnvironmentHead {
        environment,
        branch,
        commit,
    })
}

/// The entries of the directory `path` in the head commit of the environment named `name`,
/// sorted by name; an empty `path` lists the top of the tree (FR-013). Reads only Git objects,
/// never the working copy. Records operation `list`.
///
/// # Errors
///
/// [`GitError::UnknownEnvironment`], [`GitError::MissingBranch`], [`GitError::RefusedPath`],
/// [`GitError::NotFound`], [`GitError::NotADirectory`], and [`GitError::Damaged`] (FR-015).
pub fn list_environment(
    repository: &impl SiteRepository,
    environments: &Environments,
    name: &str,
    path: &str,
    metrics: &impl Metrics,
) -> Result<Vec<TreeEntry>, GitError> {
    observe(metrics, "list", Some(name), None, || {
        let (environment, commit, checked) = locate(repository, environments, name, path)?;
        repository
            .list(&commit, &checked)
            .map_err(|error| tree_error(error, environment, path))
    })
}

/// The bytes of the file `path` in the head commit of the environment named `name`, refusing
/// links and files over [`READ_LIMIT`] (FR-013, FR-014). Reads only Git objects, never the
/// working copy. Records operation `read`.
///
/// # Errors
///
/// [`GitError::UnknownEnvironment`], [`GitError::MissingBranch`], [`GitError::RefusedPath`],
/// [`GitError::NotFound`], [`GitError::NotAFile`], [`GitError::TooLarge`], and
/// [`GitError::Damaged`] (FR-015).
pub fn read_environment(
    repository: &impl SiteRepository,
    environments: &Environments,
    name: &str,
    path: &str,
    metrics: &impl Metrics,
) -> Result<Vec<u8>, GitError> {
    observe(metrics, "read", Some(name), None, || {
        let (environment, commit, checked) = locate(repository, environments, name, path)?;
        repository
            .read(&commit, &checked, READ_LIMIT)
            .map_err(|error| tree_error(error, environment, path))
    })
}

/// The environment, its head commit, and `path` checked as a [`RepositoryPath`].
fn locate(
    repository: &impl SiteRepository,
    environments: &Environments,
    name: &str,
    path: &str,
) -> Result<(EnvironmentName, CommitId, RepositoryPath), GitError> {
    let head = environment_head(repository, environments, name)?;
    let checked = checked_path(&head.environment, path)?;
    match head.commit {
        Some(commit) => Ok((head.environment, commit, checked)),
        None => Err(GitError::MissingBranch {
            environment: head.environment,
            branch: head.branch,
        }),
    }
}

/// `path` as a [`RepositoryPath`]; empty is the top of the tree.
fn checked_path(environment: &EnvironmentName, path: &str) -> Result<RepositoryPath, GitError> {
    if path.is_empty() {
        Ok(RepositoryPath::root())
    } else {
        RepositoryPath::new(path).map_err(|reason| GitError::RefusedPath {
            environment: environment.clone(),
            path: path.to_owned(),
            reason,
        })
    }
}

/// A [`TreeReadError`] as a [`GitError`] naming `environment` and `path`.
fn tree_error(error: TreeReadError, environment: EnvironmentName, path: &str) -> GitError {
    let path = path.to_owned();
    match error {
        TreeReadError::NotFound => GitError::NotFound { environment, path },
        TreeReadError::NotAFile(kind) => GitError::NotAFile {
            environment,
            path,
            kind,
        },
        TreeReadError::NotADirectory(kind) => GitError::NotADirectory {
            environment,
            path,
            kind,
        },
        TreeReadError::TooLarge { size } => GitError::TooLarge {
            environment,
            path,
            size,
            limit: READ_LIMIT,
        },
        TreeReadError::Git(error) => error,
    }
}

/// `source`, if this release can fetch from it: a local path or an `https://` address
/// (FR-016a).
fn supported(source: &RepositorySource) -> Result<&RepositorySource, GitError> {
    match source {
        RepositorySource::Remote(address) if !address.as_str().starts_with("https://") => {
            Err(GitError::UnsupportedRemote {
                address: address.as_str().to_owned(),
            })
        }
        _ => Ok(source),
    }
}

/// The remote's commit for `branch` among `fetched`.
fn remote_commit(
    fetched: &[(BranchName, Option<CommitId>)],
    branch: &BranchName,
) -> Option<CommitId> {
    fetched
        .iter()
        .find(|(name, _)| name == branch)
        .and_then(|(_, commit)| commit.clone())
}

/// The branch moves of `updates`: the created and fast-forwarded branches.
fn moves(updates: &[BranchUpdate]) -> Vec<BranchMove> {
    updates
        .iter()
        .filter(|update| update.status.moves())
        .filter_map(|update| {
            update.status.after().map(|to| BranchMove {
                branch: update.branch.clone(),
                from: update.status.before().cloned(),
                to: to.clone(),
            })
        })
        .collect()
}

/// Runs `run` as `operation` in span `whisper.git.operation`, and records its outcome in
/// `whisper.git.operations` and, when `started` is given, its duration in
/// `whisper.git.duration`.
fn observe<T>(
    metrics: &impl Metrics,
    operation: &'static str,
    environment: Option<&str>,
    started: Option<Instant>,
    run: impl FnOnce() -> Result<T, GitError>,
) -> Result<T, GitError> {
    let span = operation_span(operation, environment);
    let result = span.in_scope(run);
    finish(metrics, &span, operation, started, result.as_ref().err());
    result
}

/// The span of one operation.
fn operation_span(operation: &'static str, environment: Option<&str>) -> Span {
    tracing::info_span!(
        "whisper.git.operation",
        operation,
        environment,
        outcome = tracing::field::Empty,
    )
}

/// Records the outcome of `operation` on `span` and in the metrics.
fn finish(
    metrics: &impl Metrics,
    span: &Span,
    operation: &'static str,
    started: Option<Instant>,
    error: Option<&GitError>,
) {
    let outcome = error.map_or("success", GitError::kind);
    span.record("outcome", outcome);
    metrics.add(
        &GIT_OPERATIONS,
        1,
        &[
            Label::new("operation", operation),
            Label::new("outcome", outcome),
        ],
    );
    if let Some(started) = started {
        metrics.record(
            &GIT_DURATION,
            started.elapsed().as_secs_f64(),
            &[Label::new("operation", operation)],
        );
    }
}
