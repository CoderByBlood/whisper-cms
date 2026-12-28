//! `whisper pull`: open or clone the site repository, pull every environment branch, and update
//! the working copy to verified commits (specs/007-git-repository-access/contracts/whisper-cli.md
//! and specs/008-commit-signer-verification/contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::io::{self, Write};

use adapter_config::TomlFiles;
use adapter_git::{GixRepositories, GixRepository};
use adapter_policy::CedarEngine;
use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_signing::SshSignatures;
use application::configuration::{Invalid, load_settings, load_site};
use application::policy::load_policy_at;
use application::repository::{
    GitError, SecretCredentials, SiteRepositories, SiteRepository, Verification, WorkingFiles,
    check_integrity, open_or_clone, pull,
};
use application::telemetry::Metrics;
use domain::configuration::{EnvironmentName, Environments, InstanceSettings, RepositorySource};
use domain::policy::{KeyFingerprint, RuleId};
use domain::repository::{
    BranchUpdate, CommitId, IntegrityProblem, IntegrityReport, PullOutcome, Refusal, RefusalReason,
    UpdateStatus, WorkingCopyUpdate,
};

use crate::cli::{IntegrityArgs, PullArgs, ReportFormat};
use crate::instance::{current_directory, overrides, settings_location};
use crate::report::ExitStatus;
use crate::secret::{key_source, secrets_status};
use crate::validate::report_invalid;

/// The exit status for `error` (research R10).
pub const fn git_status(error: &GitError) -> ExitStatus {
    match error {
        GitError::NoRepository { .. } => ExitStatus::NoInput,
        GitError::NoSource
        | GitError::NoTrustedCommit
        | GitError::UnsupportedRemote { .. }
        | GitError::InvalidCertificate { .. } => ExitStatus::InvalidConfiguration,
        GitError::DestinationNotEmpty { .. } => ExitStatus::CannotCreate,
        GitError::Unreachable { .. } | GitError::TooSlow { .. } => ExitStatus::Unavailable,
        GitError::CredentialsRefused { .. } => ExitStatus::NoPermission,
        GitError::Credentials(error) => secrets_status(error),
        GitError::EnvironmentRequired { .. }
        | GitError::UnknownEnvironment { .. }
        | GitError::RefusedPath { .. } => ExitStatus::Usage,
        GitError::WorkingCopyChanged { .. }
        | GitError::Damaged { .. }
        | GitError::TrustedCommitMissing { .. }
        | GitError::MissingBranch { .. }
        | GitError::NotFound { .. }
        | GitError::NotAFile { .. }
        | GitError::NotADirectory { .. }
        | GitError::TooLarge { .. } => ExitStatus::InvalidInput,
        GitError::Io { .. } => ExitStatus::Failure,
    }
}

/// Reports `error` and returns its exit status.
#[expect(
    clippy::needless_pass_by_value,
    reason = "taken by value so `map_err` can name it"
)]
fn failed(error: GitError) -> ExitStatus {
    crate::fail(&error, git_status(&error))
}

/// Writes `text` to standard output, ignoring write failures.
fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

/// The environments `environments` defines, none when unknown.
fn defined(environments: Option<&Environments>) -> Vec<EnvironmentName> {
    environments
        .map_or_default(|environments| environments.iter().map(|(name, _)| name.clone()).collect())
}

/// The environment whose token is used: `--environment`, else the site's only one.
pub fn token_environment(
    option: Option<&EnvironmentName>,
    environments: Option<&Environments>,
) -> Result<EnvironmentName, GitError> {
    let defined = defined(environments);
    match (option, defined.as_slice()) {
        (Some(name), _) => Ok(name.clone()),
        (None, [only]) => Ok(only.clone()),
        (None, _) => Err(GitError::EnvironmentRequired { defined }),
    }
}

/// `--environment` `name`, which must be a valid name and, once the site's environments are
/// `known`, one of them (FR-016b).
fn chosen(name: &str, known: Option<&Environments>) -> Result<EnvironmentName, GitError> {
    EnvironmentName::new(name)
        .ok()
        .filter(|valid| known.is_none_or(|known| known.branch(valid.as_str()).is_some()))
        .ok_or_else(|| GitError::UnknownEnvironment {
            environment: name.to_owned(),
            defined: defined(known),
        })
}

/// The site's environments from `site.toml` in the repository at `settings`' site directory.
/// Reports problems and returns 78 when it is missing or invalid.
fn site_environments(
    settings: &InstanceSettings,
    metrics: &impl Metrics,
) -> Result<Environments, ExitStatus> {
    load_site(&TomlFiles, metrics, &settings.site_directory().repository())
        .map(|(site, _)| site.environments().clone())
        .map_err(|invalid| {
            report_invalid(&invalid, "configuration");
            ExitStatus::InvalidConfiguration
        })
}

/// What `pull` works with before it opens the repository.
struct Instance {
    settings: InstanceSettings,
    repositories: GixRepositories,
    store: FileSecretsStore,
    keys: AnyKeySource,
    /// The site's environments, when the site directory already holds a repository.
    known: Option<Environments>,
    /// The environment `--environment` names.
    environment: Option<EnvironmentName>,
}

/// Loads the settings, and the site's environments when a repository exists. Reports a failure
/// and returns its status.
fn instance(args: &PullArgs, metrics: &impl Metrics) -> Result<Instance, ExitStatus> {
    let base = current_directory();
    let location = settings_location(args.instance.settings.as_deref(), &base)
        .map_err(|error| crate::fail(&error, ExitStatus::Usage))?;
    let settings = load_settings(
        &TomlFiles,
        metrics,
        &location,
        &overrides(&args.instance, base),
    )
    .map_err(|invalid| {
        report_invalid(&invalid, "configuration");
        ExitStatus::InvalidConfiguration
    })?;
    let repositories = repositories(&settings).map_err(failed)?;
    let existing = matches!(
        repositories.open(&settings.site_directory().repository()),
        Ok(Some(_))
    );
    let known = if existing {
        Some(site_environments(&settings, metrics)?)
    } else {
        None
    };
    let environment = args
        .environment
        .as_deref()
        .map(|name| chosen(name, known.as_ref()))
        .transpose()
        .map_err(failed)?;
    Ok(Instance {
        repositories,
        store: FileSecretsStore::new(settings.site_directory().path()),
        keys: key_source(&settings),
        settings,
        known,
        environment,
    })
}

/// The repositories adapter, also trusting the certificate authority in the settings'
/// `repository_certificate`, if any.
pub fn repositories(settings: &InstanceSettings) -> Result<GixRepositories, GitError> {
    settings
        .repository_certificate()
        .map_or(Ok(GixRepositories::default()), |path| {
            std::fs::read_to_string(path)
                .map_err(|error| GitError::InvalidCertificate {
                    reason: format!("{} cannot be read: {error}", path.display()),
                })
                .and_then(|pem| GixRepositories::default().with_trusted_certificate(&pem))
        })
}

/// `whisper pull`.
pub fn run(args: &PullArgs, metrics: &impl Metrics) -> ExitStatus {
    instance(args, metrics).map_or_else(|status| status, |site| pull_site(args, &site, metrics))
}

/// Opens or clones the site's repository, then pulls it.
fn pull_site(args: &PullArgs, site: &Instance, metrics: &impl Metrics) -> ExitStatus {
    let option = site.environment.as_ref();
    let Some(trusted) = site.settings.trusted_commit() else {
        return failed(GitError::NoTrustedCommit);
    };
    let credentials = |environments: Option<&Environments>| {
        SecretCredentials::new(
            &site.store,
            &site.keys,
            metrics,
            token_environment(option, environments),
        )
    };
    let opened = open_or_clone(
        &site.repositories,
        &site.settings,
        &credentials(site.known.as_ref()),
        metrics,
    );
    let (repository, cloned) = match opened {
        Ok(opened) => opened,
        Err(error) => return failed(error),
    };
    let mut text = String::new();
    if cloned {
        let source = site
            .settings
            .repository()
            .map_or_else(String::new, source_text);
        let path = site.settings.site_directory().repository();
        let _ = writeln!(text, "cloned {source} into {}", path.display());
    }
    let environments = match site
        .known
        .clone()
        .map_or_else(|| site_environments(&site.settings, metrics), Ok)
    {
        Ok(environments) => environments,
        Err(status) => {
            print_text(args.format, &text);
            return status;
        }
    };
    if let Some(name) = option.filter(|name| environments.branch(name.as_str()).is_none()) {
        let _ = io::stderr().write_all(
            format!(
                "warning: the site does not define environment {name}; its git.remote.token \
                 stays stored until removed\n"
            )
            .as_bytes(),
        );
    }
    let pulled = pull(
        &repository,
        site.settings.repository(),
        &environments,
        &credentials(Some(&environments)),
        &Verification {
            verifier: &SshSignatures,
            files: &TomlFiles,
            engine: &CedarEngine,
            trusted,
            metrics,
        },
    );
    match pulled {
        Ok(outcome) => {
            report(args.format, &mut text, cloned, &outcome, &repository);
            for invalid in outcome
                .updates
                .iter()
                .filter_map(|update| update.refusal.as_ref())
                .filter_map(|refusal| policy_problems(&repository, refusal, trusted))
            {
                report_invalid(&invalid, "policy");
            }
            if outcome.is_clean() {
                ExitStatus::Success
            } else {
                ExitStatus::InvalidInput
            }
        }
        Err(error) => {
            print_text(args.format, &text);
            failed(error)
        }
    }
}

/// The problems of the policy that made `refusal`: the refused commit's own, or its parent's.
fn policy_problems(
    repository: &GixRepository,
    refusal: &Refusal,
    trusted: &CommitId,
) -> Option<Invalid> {
    let line = match refusal.reason {
        RefusalReason::InvalidPolicy => vec![refusal.commit.clone()],
        RefusalReason::InvalidParentPolicy => repository
            .first_parents(&refusal.commit, trusted)
            .unwrap_or_default()
            .into_iter()
            .skip(1)
            .collect(),
        _ => Vec::new(),
    };
    line.first()
        .and_then(|commit| load_policy_at(repository, &TomlFiles, &CedarEngine, commit).ok())
        .and_then(Result::err)
}

/// Prints `text` in the text format; the JSON format prints only a complete outcome.
fn print_text(format: ReportFormat, text: &str) {
    if format == ReportFormat::Human {
        print(text);
    }
}

/// A repository source as the operator wrote it.
fn source_text(source: &RepositorySource) -> String {
    match source {
        RepositorySource::Local(path) => path.display().to_string(),
        RepositorySource::Remote(address) => address.as_str().to_owned(),
    }
}

/// Prints the outcome of a pull, after `text`.
fn report(
    format: ReportFormat,
    text: &mut String,
    cloned: bool,
    outcome: &PullOutcome,
    repository: &GixRepository,
) {
    match format {
        ReportFormat::Human => {
            text.push_str(&lines(outcome, repository));
            print(text);
        }
        ReportFormat::Json => print(&format!("{}\n", json(cloned, outcome))),
    }
}

/// One line per environment, then the working copy's line.
fn lines(outcome: &PullOutcome, repository: &GixRepository) -> String {
    let width = |column: fn(&BranchUpdate) -> &str| {
        outcome
            .updates
            .iter()
            .map(|update| column(update).len())
            .max()
            .unwrap_or_default()
    };
    let environments = width(|update| update.environment.as_str());
    let branches = width(|update| update.branch.as_str());
    let commits: Vec<String> = outcome
        .updates
        .iter()
        .map(|update| commits(&update.status))
        .collect();
    let commit_width = commits
        .iter()
        .map(|c| c.chars().count())
        .max()
        .unwrap_or_default();
    let mut text = String::new();
    for (update, commit) in outcome.updates.iter().zip(&commits) {
        let padding = commit_width - commit.chars().count();
        let _ = writeln!(
            text,
            "{:environments$}  {:branches$}  {commit}{:padding$}  {}",
            update.environment.as_str(),
            update.branch.as_str(),
            "",
            status_text(update),
        );
        if let Some(refusal) = &update.refusal {
            let _ = writeln!(
                text,
                "{:environments$}  refused {}: {refusal}",
                "",
                refusal.commit.short()
            );
        }
    }
    let branch = repository
        .checked_out()
        .ok()
        .flatten()
        .map_or_else(String::new, |checked| format!("{} ", checked.branch));
    let _ = writeln!(
        text,
        "{}",
        match &outcome.working_copy {
            WorkingCopyUpdate::Unchanged => "working copy unchanged".to_owned(),
            WorkingCopyUpdate::Updated { to, .. } =>
                format!("working copy updated to {branch}{}", to.short()),
            WorkingCopyUpdate::Finished { to } => format!(
                "working copy updated to {branch}{}, finishing an interrupted update",
                to.short()
            ),
        }
    );
    text
}

/// The commit column of a branch's line.
fn commits(status: &UpdateStatus) -> String {
    match status {
        UpdateStatus::Current(commit) | UpdateStatus::Created(commit) => commit.short().to_owned(),
        UpdateStatus::FastForward { from, to } | UpdateStatus::Restored { from, to } => {
            format!("{} → {}", from.short(), to.short())
        }
        UpdateStatus::Refused { local, .. } => local.short().to_owned(),
        UpdateStatus::Missing { local } => local
            .as_ref()
            .map_or_else(|| "—".to_owned(), |local| local.short().to_owned()),
    }
}

/// The status column of a branch's line, with the number of commits verified, if any.
fn status_text(update: &BranchUpdate) -> String {
    let status = match &update.status {
        UpdateStatus::Current(_) => "current".to_owned(),
        UpdateStatus::Created(_) => "created".to_owned(),
        UpdateStatus::FastForward { .. } => "fast-forward".to_owned(),
        UpdateStatus::Restored { .. } => "restored".to_owned(),
        UpdateStatus::Refused { local, .. } => format!(
            "refused: the remote's history no longer contains {}",
            local.short()
        ),
        UpdateStatus::Missing { .. } if update.remote.is_some() => "not created".to_owned(),
        UpdateStatus::Missing { .. } => "missing on the remote".to_owned(),
    };
    match update.verified {
        0 => status,
        count => format!("{status}, {count} verified"),
    }
}

/// A refusal as JSON.
fn refusal_json(refusal: &Refusal) -> serde_json::Value {
    let (path, rule) = match &refusal.reason {
        RefusalReason::RefusedPath { path } => (Some(path), None),
        RefusalReason::NotAuthorized { path, rule } => (Some(path), rule.as_ref()),
        _ => (None, None),
    };
    serde_json::json!({
        "commit": refusal.commit.as_str(),
        "signer": refusal.signer.as_ref().map(|name| format!("admin:{name}")),
        "key": refusal.key.as_ref().map(KeyFingerprint::as_str),
        "reason": refusal.reason.kind(),
        "path": path,
        "rule": rule.map(RuleId::as_str),
    })
}

/// The outcome as the JSON document, format 1.
fn json(cloned: bool, outcome: &PullOutcome) -> serde_json::Value {
    let id = |commit: Option<&domain::repository::CommitId>| commit.map(|c| c.as_str().to_owned());
    let (from, to) = match &outcome.working_copy {
        WorkingCopyUpdate::Unchanged => (None, None),
        WorkingCopyUpdate::Updated { from, to } => (from.as_ref(), Some(to)),
        WorkingCopyUpdate::Finished { to } => (None, Some(to)),
    };
    serde_json::json!({
        "format": 1,
        "cloned": cloned,
        "branches": outcome
            .updates
            .iter()
            .map(|update| serde_json::json!({
                "environment": update.environment.as_str(),
                "branch": update.branch.as_str(),
                "before": id(update.status.before()),
                "after": id(update.status.after()),
                "remote": id(update.remote.as_ref()),
                "status": update.status.as_str(),
                "verified": update.verified,
                "refusal": update.refusal.as_ref().map(refusal_json),
            }))
            .collect::<Vec<_>>(),
        "working_copy": {
            "status": outcome.working_copy.as_str(),
            "from": id(from),
            "to": id(to),
        },
    })
}

/// `whisper integrity`: checks the site repository and never writes (FR-008, FR-009).
pub fn integrity(args: &IntegrityArgs, metrics: &impl Metrics) -> ExitStatus {
    let base = current_directory();
    let location = match settings_location(args.instance.settings.as_deref(), &base) {
        Ok(location) => location,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let checked = load_settings(
        &TomlFiles,
        metrics,
        &location,
        &overrides(&args.instance, base),
    )
    .map_err(|invalid| {
        report_invalid(&invalid, "configuration");
        ExitStatus::InvalidConfiguration
    })
    .and_then(|settings| {
        let path = settings.site_directory().repository();
        let repository = GixRepositories::default()
            .open(&path)
            .and_then(|opened| opened.ok_or(GitError::NoRepository { path }))
            .map_err(failed)?;
        let environments = site_environments(&settings, metrics)?;
        check_integrity(
            &repository,
            &environments,
            settings.trusted_commit(),
            WorkingFiles::Read,
            metrics,
        )
        .map_err(failed)
    });
    match checked {
        Ok(report) => {
            print(&match args.format {
                ReportFormat::Human => integrity_lines(&report),
                ReportFormat::Json => format!("{}\n", integrity_json(&report)),
            });
            if report.is_sound() {
                ExitStatus::Success
            } else {
                ExitStatus::InvalidInput
            }
        }
        Err(status) => status,
    }
}

/// The report as lines: each environment's head, the checked-out branch, then each problem and
/// the verdict.
fn integrity_lines(report: &IntegrityReport) -> String {
    let width = |column: fn(&domain::repository::EnvironmentHead) -> usize| {
        report.heads.iter().map(column).max().unwrap_or_default()
    };
    let environments = width(|head| head.environment.as_str().len());
    let branches = width(|head| head.branch.as_str().len());
    let mut text = String::new();
    for head in &report.heads {
        let _ = writeln!(
            text,
            "{:environments$}  {:branches$}  {}",
            head.environment.as_str(),
            head.branch.as_str(),
            head.commit.as_ref().map_or("—", |commit| commit.short()),
        );
    }
    if let Some(checked) = &report.checked_out {
        let _ = writeln!(
            text,
            "checked out: {} {}",
            checked.branch,
            checked.commit.short()
        );
    }
    text.push_str(&problem_lines(report));
    let _ = match report.problems.len() {
        0 => writeln!(text, "the repository is sound"),
        1 => writeln!(text, "1 problem: the repository is not sound"),
        count => writeln!(text, "{count} problems: the repository is not sound"),
    };
    text
}

/// The problems of `report`, one per line.
pub fn problem_lines(report: &IntegrityReport) -> String {
    report
        .problems
        .iter()
        .fold(String::new(), |mut text, problem| {
            let _ = writeln!(text, "{problem}");
            text
        })
}

/// The report as the JSON document, format 1.
fn integrity_json(report: &IntegrityReport) -> serde_json::Value {
    serde_json::json!({
        "format": 1,
        "sound": report.is_sound(),
        "heads": report
            .heads
            .iter()
            .map(|head| serde_json::json!({
                "environment": head.environment.as_str(),
                "branch": head.branch.as_str(),
                "commit": head.commit.as_ref().map(domain::repository::CommitId::as_str),
            }))
            .collect::<Vec<_>>(),
        "checked_out": report.checked_out.as_ref().map(|checked| serde_json::json!({
            "branch": checked.branch.as_str(),
            "commit": checked.commit.as_str(),
        })),
        "problems": report.problems.iter().map(problem_json).collect::<Vec<_>>(),
    })
}

/// One problem as JSON: its `kind` and its fields.
fn problem_json(problem: &IntegrityProblem) -> serde_json::Value {
    let name = problem.kind();
    match problem {
        IntegrityProblem::MissingBranch {
            environment,
            branch,
        } => serde_json::json!({
            "kind": name,
            "environment": environment.as_str(),
            "branch": branch.as_str(),
        }),
        IntegrityProblem::MissingObject {
            environment,
            object,
            kind,
        } => serde_json::json!({
            "kind": name,
            "environment": environment.as_str(),
            "object": object.as_str(),
            "object_kind": kind.as_str(),
        }),
        IntegrityProblem::DamagedObject { object, reason } => serde_json::json!({
            "kind": name,
            "object": object.as_str(),
            "reason": reason,
        }),
        IntegrityProblem::ChangedFile { path } | IntegrityProblem::MissingFile { path } => {
            serde_json::json!({ "kind": name, "path": path })
        }
        IntegrityProblem::UnverifiedBranch {
            environment,
            branch,
            commit,
        } => serde_json::json!({
            "kind": name,
            "environment": environment.as_str(),
            "branch": branch.as_str(),
            "commit": commit.as_str(),
        }),
        IntegrityProblem::UnfinishedUpdate { target } => {
            serde_json::json!({ "kind": name, "target": target.as_str() })
        }
    }
}
