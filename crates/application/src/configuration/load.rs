//! Loading the configuration once, all or nothing (data-model.md "Load states"; FR-011 to
//! FR-016; research R14).

use std::path::{Path, PathBuf};
use std::time::Instant;

use domain::configuration::{
    Fingerprint, InstanceSettings, SITE_CONFIGURATION_FILE, SiteConfiguration,
};
use domain::repository::{CommitId, EntryKind, RepositoryPath};

use super::{
    ConfigurationFiles, Invalid, Links, Problem, ProblemCode, ReadError, SourceFile,
    validate_settings, validate_site,
};
use crate::repository::{GitError, READ_LIMIT, SiteRepository, TreeReadError};
use crate::telemetry::catalogue::CONFIGURATION_LOAD_DURATION;
use crate::telemetry::{Label, Metrics};

/// Local settings given as command-line options or environment variables, which take precedence
/// over the settings file (FR-011).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overrides {
    /// The directory relative paths in these overrides are resolved against: the current
    /// directory of the command.
    pub base: PathBuf,
    /// The site directory, from `--site-dir` or `WHISPER_SITE_DIR`.
    pub site_directory: Option<PathBuf>,
    /// The repository source, from `--repository` or `WHISPER_REPOSITORY`.
    pub repository: Option<String>,
    /// The address to listen on, from `--listen` or `WHISPER_LISTEN`: only for `whisper serve`.
    pub listen: Option<String>,
    /// The environment to serve, from `--environment` or `WHISPER_ENVIRONMENT`: only for
    /// `whisper serve`.
    pub environment: Option<String>,
}

/// Where the settings file path came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `--settings`.
    Option,
    /// `WHISPER_SETTINGS`.
    Environment,
    /// The platform's default location.
    Default,
}

/// The settings file to read, and where its path came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsLocation {
    /// The file's path.
    pub path: PathBuf,
    /// Where the path came from.
    pub origin: Origin,
}

/// A successfully loaded configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedConfiguration {
    /// The local instance settings.
    pub settings: InstanceSettings,
    /// The site configuration.
    pub site: SiteConfiguration,
    /// The site configuration's fingerprint.
    pub fingerprint: Fingerprint,
    /// The files read, in order.
    pub files: Vec<PathBuf>,
}

/// Loads the local instance settings from `location` and `overrides`, then the site
/// configuration they point to. The settings file may be missing only when it is the default
/// location and `overrides` gives the site directory.
///
/// Opens span `whisper.configuration.load` and records `whisper.configuration.load.duration`.
///
/// # Errors
///
/// [`Invalid`] with every problem found; nothing is returned unless every file read is valid.
pub fn load(
    files: &impl ConfigurationFiles,
    metrics: &impl Metrics,
    location: &SettingsLocation,
    overrides: &Overrides,
) -> Result<LoadedConfiguration, Invalid> {
    let span = load_span("instance");
    let _entered = span.enter();
    let started = Instant::now();
    let result = read_settings(files, location, overrides).and_then(|(file, settings)| {
        let path = settings.site_directory().site_configuration();
        read_site(files, &path).map(|(site, fingerprint)| LoadedConfiguration {
            files: file.map(|f| f.path).into_iter().chain([path]).collect(),
            settings,
            site,
            fingerprint,
        })
    });
    finish(metrics, &span, started, result.is_ok());
    result
}

/// Loads only the local instance settings from `location` and `overrides`, with the same rules,
/// span, and metric as [`load`], for a site directory that holds no repository yet, so has no
/// site configuration to read (specs/007-git-repository-access/data-model.md `load_settings`).
///
/// # Errors
///
/// [`Invalid`] with every problem in the settings.
pub fn load_settings(
    files: &impl ConfigurationFiles,
    metrics: &impl Metrics,
    location: &SettingsLocation,
    overrides: &Overrides,
) -> Result<InstanceSettings, Invalid> {
    let span = load_span("instance");
    let _entered = span.enter();
    let started = Instant::now();
    let result = read_settings(files, location, overrides).map(|(_, settings)| settings);
    finish(metrics, &span, started, result.is_ok());
    result
}

/// Reads and validates the local instance settings.
fn read_settings(
    files: &impl ConfigurationFiles,
    location: &SettingsLocation,
    overrides: &Overrides,
) -> Result<(Option<SourceFile>, InstanceSettings), Invalid> {
    tracing::debug!(path = %location.path.display(), "reading local instance settings");
    settings_file(
        files.read(&location.path, Links::Allowed),
        location,
        overrides,
    )
    .and_then(|file| validate_settings(file.as_ref(), overrides).map(|s| (file, s)))
}

/// The span of loading the settings or the configuration of `layer`.
fn load_span(layer: &'static str) -> tracing::Span {
    tracing::info_span!(
        "whisper.configuration.load",
        layer,
        outcome = tracing::field::Empty
    )
}

/// Loads only the site configuration of the repository at `repository`, for checking a site in
/// its own CI.
///
/// # Errors
///
/// [`Invalid`] with every problem in `site.toml`.
pub fn load_site(
    files: &impl ConfigurationFiles,
    metrics: &impl Metrics,
    repository: &Path,
) -> Result<(SiteConfiguration, Fingerprint), Invalid> {
    let span = load_span("site");
    let _entered = span.enter();
    let started = Instant::now();
    let result = read_site(files, &repository.join(SITE_CONFIGURATION_FILE));
    finish(metrics, &span, started, result.is_ok());
    result
}

/// Loads the site configuration of `commit`'s tree, checked exactly as [`load_site`] checks the
/// file, whatever the working copy holds. Problems name the file relative to the repository.
///
/// # Errors
///
/// A [`GitError`] when the repository cannot be read. A configuration that is missing or invalid is
/// the inner error, with every problem found.
pub fn load_site_at(
    repository: &impl SiteRepository,
    files: &impl ConfigurationFiles,
    metrics: &impl Metrics,
    commit: &CommitId,
) -> Result<Result<(SiteConfiguration, Fingerprint), Invalid>, GitError> {
    let span = load_span("site");
    let _entered = span.enter();
    let started = Instant::now();
    let path = Path::new(SITE_CONFIGURATION_FILE);
    let bytes = RepositoryPath::new(SITE_CONFIGURATION_FILE)
        .or(Err(TreeReadError::NotFound))
        .and_then(|path| repository.read(commit, &path, READ_LIMIT));
    let read = match bytes {
        Ok(bytes) => Ok(files.parse(path, &bytes)),
        Err(error) => read_error(error).map(Err),
    };
    let result = read.map(|read| validated(read, path));
    finish(metrics, &span, started, matches!(result, Ok(Ok(_))));
    result
}

/// What a failed read of a commit's tree means for a configuration or policy file; a repository
/// that cannot be read stays an error.
pub(crate) fn read_error(error: TreeReadError) -> Result<ReadError, GitError> {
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

/// Reads and validates the site configuration at `path`, refusing links.
fn read_site(
    files: &impl ConfigurationFiles,
    path: &Path,
) -> Result<(SiteConfiguration, Fingerprint), Invalid> {
    tracing::debug!(path = %path.display(), "reading site configuration");
    validated(files.read(path, Links::Refused), path)
}

/// The site configuration of what was `read` from `path`, if it is valid.
fn validated(
    read: Result<SourceFile, ReadError>,
    path: &Path,
) -> Result<(SiteConfiguration, Fingerprint), Invalid> {
    site_file(read, path)
        .and_then(|file| validate_site(&file))
        .map(|site| {
            let fingerprint = site.fingerprint();
            (site, fingerprint)
        })
}

/// Records the outcome on `span` and in the duration metric.
fn finish(metrics: &impl Metrics, span: &tracing::Span, started: Instant, valid: bool) {
    let outcome = outcome(valid);
    span.record("outcome", outcome);
    metrics.record(
        &CONFIGURATION_LOAD_DURATION,
        started.elapsed().as_secs_f64(),
        &[Label::new("outcome", outcome)],
    );
}

/// `valid` or `invalid`.
const fn outcome(valid: bool) -> &'static str {
    if valid { "valid" } else { "invalid" }
}

/// The settings file, if it may be used: `None` when the default file is missing and the site
/// directory is given another way.
fn settings_file(
    read: Result<SourceFile, ReadError>,
    location: &SettingsLocation,
    overrides: &Overrides,
) -> Result<Option<SourceFile>, Invalid> {
    match read {
        Ok(file) => Ok(Some(file)),
        Err(ReadError::NotFound)
            if location.origin == super::Origin::Default && overrides.site_directory.is_some() =>
        {
            Ok(None)
        }
        Err(ReadError::NotFound) => Err(Invalid::one(
            Problem::new(
                ProblemCode::NotFound,
                &location.path,
                "no local instance settings file was found here",
            )
            .help(Some(not_found_help(location.origin).to_owned())),
        )),
        Err(error) => Err(Invalid::new(read_problems(&location.path, error))),
    }
}

/// What to do when the settings file from `origin` is missing.
const fn not_found_help(origin: super::Origin) -> &'static str {
    match origin {
        super::Origin::Option => "check the path given by --settings",
        super::Origin::Environment => "check the path given by WHISPER_SETTINGS",
        super::Origin::Default => {
            "this is the default location; create a site with `whisper init`, name a settings file \
             with --settings or WHISPER_SETTINGS, or give the site directory with --site-dir or \
             WHISPER_SITE_DIR"
        }
    }
}

/// The site configuration file, if it could be read.
fn site_file(read: Result<SourceFile, ReadError>, path: &Path) -> Result<SourceFile, Invalid> {
    read.map_err(|error| {
        let problems = read_problems(path, error)
            .into_iter()
            .map(|problem| match problem.code {
                ProblemCode::NotFound => problem.help(Some(
                    "check the site directory, or create a new site with `whisper init`".to_owned(),
                )),
                _ => problem,
            })
            .collect();
        Invalid::new(problems)
    })
}

/// The problems a [`ReadError`] stands for.
pub(crate) fn read_problems(path: &Path, error: ReadError) -> Vec<Problem> {
    let one = |code, message: String| vec![Problem::new(code, path, message)];
    match error {
        ReadError::NotFound => one(ProblemCode::NotFound, "the file does not exist".to_owned()),
        ReadError::Unreadable { reason } => one(
            ProblemCode::Unreadable,
            format!("the file cannot be read: {reason}"),
        ),
        ReadError::TooLarge { limit } => one(
            ProblemCode::TooLarge,
            format!("the file is larger than {limit} bytes"),
        ),
        ReadError::NotUtf8 { position } => vec![
            Problem::new(ProblemCode::NotUtf8, path, "the file is not UTF-8 text").at(position),
        ],
        ReadError::ByteOrderMark => one(
            ProblemCode::ByteOrderMark,
            "the file starts with a byte-order mark; save it as UTF-8 without one".to_owned(),
        ),
        ReadError::IsLink => one(
            ProblemCode::IsLink,
            "the file is a link; the site configuration must be a regular file in the repository"
                .to_owned(),
        ),
        ReadError::Syntax(errors) => errors
            .into_iter()
            .map(|(position, message)| {
                Problem::new(ProblemCode::Syntax, path, message).at(position)
            })
            .collect(),
    }
}
