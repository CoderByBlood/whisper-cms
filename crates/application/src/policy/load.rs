//! Loading the policy set once, all or nothing (data-model.md "Load states"; research R10).

use std::path::{Path, PathBuf};
use std::time::Instant;

use domain::policy::{PolicyFingerprint, PolicySet};
use domain::repository::{CommitId, EntryKind, RepositoryPath};

use super::{CedarSource, POLICY_DIRECTORY, PolicyEngine, validate_policy_files};
use crate::configuration::load::read_problems;
use crate::configuration::{
    ConfigurationFiles, Invalid, Links, Problem, ProblemCode, ReadError, SourceFile,
};
use crate::repository::{GitError, READ_LIMIT, SiteRepository, TreeReadError};
use crate::telemetry::catalogue::POLICY_LOAD_DURATION;
use crate::telemetry::{Label, Metrics};

/// A successfully loaded policy set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedPolicy<C> {
    /// The validated policy set.
    pub set: PolicySet,
    /// The policies, ready for the engine that compiled them.
    pub compiled: C,
    /// The set's fingerprint, including the Cedar files.
    pub fingerprint: PolicyFingerprint,
    /// The files read, in name order.
    pub files: Vec<PathBuf>,
}

/// What a file of the policy directory is, by its extension.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Toml,
    Cedar,
}

/// The paths read, the TOML files, and the Cedar files.
type Sources = (Vec<PathBuf>, Vec<SourceFile>, Vec<CedarSource>);

/// A file of the policy directory, as read.
enum Read {
    Toml(SourceFile),
    Cedar(CedarSource),
}

/// Loads the policy files in `<repository>/policy/`: every `*.toml` file, validated together,
/// then every `*.cedar` file, checked and compiled with them by `engine`.
///
/// Opens span `whisper.policy.load` and records `whisper.policy.load.duration`.
///
/// # Errors
///
/// [`Invalid`] with every problem found: a missing or unreadable directory, entries that are not
/// policy files, files that cannot be read (links are refused), and invalid files. Nothing is
/// returned unless every file is valid.
pub fn load_policy<E: PolicyEngine>(
    files: &impl ConfigurationFiles,
    engine: &E,
    metrics: &impl Metrics,
    repository: &Path,
) -> Result<LoadedPolicy<E::Compiled>, Invalid> {
    let span = tracing::info_span!("whisper.policy.load", outcome = tracing::field::Empty);
    let _entered = span.enter();
    let started = Instant::now();
    let directory = repository.join(POLICY_DIRECTORY);
    tracing::debug!(path = %directory.display(), "reading policy");
    let result = entries(&directory, files.list(&directory))
        .and_then(|entries| {
            let read = entries.into_iter().map(|(path, format)| {
                let read = match format {
                    Format::Toml => files.read(&path, Links::Refused).map(Read::Toml),
                    Format::Cedar => files.read_text(&path, Links::Refused).map(|text| {
                        Read::Cedar(CedarSource {
                            path: path.clone(),
                            text,
                        })
                    }),
                };
                (path, read)
            });
            sources(read.collect())
        })
        .and_then(|sources| build(engine, &directory, sources));
    finish(metrics, &span, started, result.is_ok());
    result
}

/// Loads the policy files of `commit`'s tree, checked exactly as [`load_policy`] checks files, so
/// a commit's policy is valid exactly when `whisper policy validate` would accept it. Problems
/// name files relative to the repository, such as `policy/roles.toml`. Reads only Git objects,
/// never the working copy.
///
/// # Errors
///
/// A [`GitError`] when the repository cannot be read. A policy that is missing or invalid is the
/// inner error, with every problem found.
pub fn load_policy_at<E: PolicyEngine>(
    repository: &impl SiteRepository,
    files: &impl ConfigurationFiles,
    engine: &E,
    commit: &CommitId,
) -> Result<Result<LoadedPolicy<E::Compiled>, Invalid>, GitError> {
    let directory = Path::new(POLICY_DIRECTORY);
    let entries = match entries(directory, listing(repository, commit)?) {
        Ok(entries) => entries,
        Err(invalid) => return Ok(Err(invalid)),
    };
    let mut read = Vec::new();
    for (path, format) in entries {
        let content = content(repository, commit, &path)?.and_then(|bytes| match format {
            Format::Toml => files.parse(&path, &bytes).map(Read::Toml),
            Format::Cedar => files.parse_text(&bytes).map(|text| {
                Read::Cedar(CedarSource {
                    path: path.clone(),
                    text,
                })
            }),
        });
        read.push((path, content));
    }
    Ok(sources(read).and_then(|sources| build(engine, directory, sources)))
}

/// The paths of the entries of the policy directory of `commit`, as
/// [`ConfigurationFiles::list`] gives them for a directory on disk.
fn listing(
    repository: &impl SiteRepository,
    commit: &CommitId,
) -> Result<Result<Vec<PathBuf>, ReadError>, GitError> {
    let listed = RepositoryPath::new(POLICY_DIRECTORY)
        .or(Err(TreeReadError::NotFound))
        .and_then(|directory| repository.list(commit, &directory));
    match listed {
        Ok(entries) => Ok(Ok(entries
            .iter()
            .map(|entry| Path::new(POLICY_DIRECTORY).join(&entry.name))
            .collect())),
        Err(error) => read_error(error).map(Err),
    }
}

/// The bytes of the policy file at `path` in `commit`.
fn content(
    repository: &impl SiteRepository,
    commit: &CommitId,
    path: &Path,
) -> Result<Result<Vec<u8>, ReadError>, GitError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let read = match RepositoryPath::new(format!("{POLICY_DIRECTORY}/{name}")) {
        Ok(path) => repository.read(commit, &path, READ_LIMIT),
        Err(reason) => {
            return Ok(Err(ReadError::Unreadable {
                reason: format!("its name {reason}"),
            }));
        }
    };
    match read {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(error) => read_error(error).map(Err),
    }
}

/// What a failed read of a commit's tree means for a policy file; a repository that cannot be
/// read stays an error.
fn read_error(error: TreeReadError) -> Result<ReadError, GitError> {
    match error {
        TreeReadError::NotFound => Ok(ReadError::NotFound),
        TreeReadError::NotAFile(EntryKind::Link) => Ok(ReadError::IsLink),
        TreeReadError::NotAFile(kind) | TreeReadError::NotADirectory(kind) => {
            Ok(ReadError::Unreadable {
                reason: format!("it is a {kind}"),
            })
        }
        TreeReadError::TooLarge { .. } => Ok(ReadError::TooLarge { limit: READ_LIMIT }),
        TreeReadError::Git(error) => Err(error),
    }
}

/// Validates and compiles the files read from `directory` together.
fn build<E: PolicyEngine>(
    engine: &E,
    directory: &Path,
    (paths, toml, cedar): Sources,
) -> Result<LoadedPolicy<E::Compiled>, Invalid> {
    validate_policy_files(directory, &toml).and_then(|set| {
        engine.compile(&set, &cedar).map(|compiled| {
            let fingerprint = set.fingerprint(&engine.canonical(&compiled));
            LoadedPolicy {
                set,
                compiled,
                fingerprint,
                files: paths,
            }
        })
    })
}

/// The policy files of the listing of `directory`, each with its format; anything else is a
/// problem.
fn entries(
    directory: &Path,
    listing: Result<Vec<PathBuf>, ReadError>,
) -> Result<Vec<(PathBuf, Format)>, Invalid> {
    let listing = listing.map_err(|error| match error {
        ReadError::NotFound => Invalid::one(
            Problem::new(
                ProblemCode::NotFound,
                directory,
                "the policy directory does not exist",
            )
            .help(Some(
                "create it with `policy/roles.toml` and `policy/identities.toml`; `whisper init` \
                 writes both for a new site"
                    .to_owned(),
            )),
        ),
        error => Invalid::new(read_problems(directory, error)),
    })?;
    let mut problems = Vec::new();
    let mut found = Vec::new();
    for path in listing {
        match path.extension().and_then(|e| e.to_str()) {
            Some("toml") => found.push((path, Format::Toml)),
            Some("cedar") => found.push((path, Format::Cedar)),
            _ => problems.push(
                Problem::new(
                    ProblemCode::UnexpectedFile,
                    &path,
                    "the policy directory may hold only `*.toml` and `*.cedar` policy files",
                )
                .help(Some("move or remove it".to_owned())),
            ),
        }
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(Invalid::new(problems))
    }
}

/// The paths read, the TOML files, and the Cedar files, or every file that could not be read.
fn sources(read: Vec<(PathBuf, Result<Read, ReadError>)>) -> Result<Sources, Invalid> {
    let mut problems = Vec::new();
    let mut paths = Vec::new();
    let mut toml = Vec::new();
    let mut cedar = Vec::new();
    for (path, result) in read {
        match result {
            Ok(Read::Toml(file)) => toml.push(file),
            Ok(Read::Cedar(source)) => cedar.push(source),
            Err(error) => problems.extend(read_problems(&path, error)),
        }
        paths.push(path);
    }
    if problems.is_empty() {
        Ok((paths, toml, cedar))
    } else {
        Err(Invalid::new(problems))
    }
}

/// Records the outcome on `span` and in the duration metric.
fn finish(metrics: &impl Metrics, span: &tracing::Span, started: Instant, valid: bool) {
    let outcome = if valid { "valid" } else { "invalid" };
    span.record("outcome", outcome);
    metrics.record(
        &POLICY_LOAD_DURATION,
        started.elapsed().as_secs_f64(),
        &[Label::new("outcome", outcome)],
    );
}
