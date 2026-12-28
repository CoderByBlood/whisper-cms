//! The use cases of the site repository.

use std::time::Instant;

use domain::configuration::{EnvironmentName, Environments, InstanceSettings, RepositorySource};
use domain::repository::{CommitId, EnvironmentHead, IntegrityReport, RepositoryPath, TreeEntry};
use tracing::Span;

use super::{
    GitError, RemoteCredentials, SiteRepositories, SiteRepository, TreeReadError, WorkingFiles,
};
use crate::telemetry::catalogue::{GIT_DURATION, GIT_OPERATIONS};
use crate::telemetry::{Label, Metrics};

/// The largest file [`read_environment`] returns: 16 MiB (FR-014).
pub const READ_LIMIT: u64 = 16 * 1024 * 1024;

/// Opens the site repository of `settings`, or clones it from their `repository` when the site
/// directory holds none (FR-001 to FR-003, FR-016a). A clone checks out the settings'
/// `trusted_commit`, where trust in the site starts. Returns the repository and whether it was
/// cloned. Records operation `open`, and `clone` when it clones.
///
/// # Errors
///
/// [`GitError::NoTrustedCommit`] when the settings name none, before anything is opened;
/// [`GitError::NoSource`] when there is no repository and nothing to clone it from,
/// [`GitError::UnsupportedRemote`] for an SSH address, before anything is contacted or created,
/// and the errors of [`SiteRepositories::open`] and [`SiteRepositories::clone_from`].
pub fn open_or_clone<R: SiteRepositories>(
    repositories: &R,
    settings: &InstanceSettings,
    credentials: &impl RemoteCredentials,
    metrics: &impl Metrics,
) -> Result<(R::Repository, bool), GitError> {
    let trusted = settings.trusted_commit().ok_or(GitError::NoTrustedCommit)?;
    let path = settings.site_directory().repository();
    let opened = observe(metrics, "open", None, None, || repositories.open(&path));
    opened.and_then(|existing| match existing {
        Some(repository) => Ok((repository, false)),
        None => observe(metrics, "clone", None, Some(Instant::now()), || {
            settings
                .repository()
                .ok_or(GitError::NoSource)
                .and_then(supported)
                .and_then(|source| repositories.clone_from(source, &path, trusted, credentials))
                .map(|repository| (repository, true))
        }),
    })
}

/// Checks the site repository: every environment's branch, every object in their histories, and
/// the working copy, whose `files` are looked at so closely (FR-008, FR-009), and that every branch is at a commit verified on this
/// instance or in the history of `trusted`. Writes nothing. Records operation `verify` and its
/// duration.
///
/// # Errors
///
/// The errors of [`SiteRepository::verify`]; problems found are in the report, not errors.
pub fn check_integrity(
    repository: &impl SiteRepository,
    environments: &Environments,
    trusted: Option<&CommitId>,
    files: WorkingFiles,
    metrics: &impl Metrics,
) -> Result<IntegrityReport, GitError> {
    observe(metrics, "verify", None, Some(Instant::now()), || {
        repository.verify(environments, trusted, files)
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
pub(super) fn supported(source: &RepositorySource) -> Result<&RepositorySource, GitError> {
    match source {
        RepositorySource::Remote(address) if !address.as_str().starts_with("https://") => {
            Err(GitError::UnsupportedRemote {
                address: address.as_str().to_owned(),
            })
        }
        _ => Ok(source),
    }
}

/// Runs `run` as `operation` in span `whisper.git.operation`, and records its outcome in
/// `whisper.git.operations` and, when `started` is given, its duration in
/// `whisper.git.duration`.
pub(super) fn observe<T>(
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
