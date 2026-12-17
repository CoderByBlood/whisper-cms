//! Loading the policy set once, all or nothing (data-model.md "Load states"; research R10).

use std::path::{Path, PathBuf};
use std::time::Instant;

use domain::policy::{PolicyFingerprint, PolicySet};

use super::{CedarSource, POLICY_DIRECTORY, PolicyEngine, validate_policy_files};
use crate::configuration::load::read_problems;
use crate::configuration::{
    ConfigurationFiles, Invalid, Links, Problem, ProblemCode, ReadError, SourceFile,
};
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
        .and_then(|(paths, toml, cedar)| {
            validate_policy_files(&directory, &toml).map(|set| (paths, set, cedar))
        })
        .and_then(|(paths, set, cedar)| {
            engine.compile(&set, &cedar).map(|compiled| {
                let fingerprint = set.fingerprint(&engine.canonical(&compiled));
                LoadedPolicy {
                    set,
                    compiled,
                    fingerprint,
                    files: paths,
                }
            })
        });
    finish(metrics, &span, started, result.is_ok());
    result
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
