//! The scheduled jobs on `main`, and what is reported after each merge, and their tracking issues (research R7, data-model.md "Tracking
//! issue").

use std::num::NonZeroU16;
use std::path::Path;

use serde::Deserialize;

use crate::check;
use crate::mutants::{Quarter, quarter_findings};
use crate::reference::reference_findings;
use crate::report::{Finding, GuardrailName, Outcome};
use crate::runner::{ToolError, ToolOutput, ToolRunner};
use crate::tools::failure_message;

/// A job that runs on a schedule against `main`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledJob {
    /// The dependency audit: the `deny` and `audit` guardrails.
    Audit,
    /// Mutation testing: what the parts of a quarter's run found (`cargo xtask mutants`).
    Mutants {
        /// The quarter that was tested, which has a tracking issue of its own.
        quarter: Quarter,
        /// How many parts it was tested in.
        parts: NonZeroU16,
    },
    /// The reference tests: what the last run found (`cargo xtask reference`). They run after every merge.
    Reference,
}

impl ScheduledJob {
    /// The label that identifies the job's tracking issue.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Audit => "scheduled-audit".to_owned(),
            Self::Mutants { quarter, .. } => format!("scheduled-mutants-{quarter}"),
            Self::Reference => "scheduled-reference".to_owned(),
        }
    }

    /// The title of the job's tracking issue.
    #[must_use]
    pub fn title(self) -> String {
        match self {
            Self::Audit => "Scheduled audit found advisories".to_owned(),
            Self::Mutants { quarter, .. } => {
                format!("Mutation testing found surviving mutants (quarter {quarter} of 4)")
            }
            Self::Reference => {
                "Reference tests failed, and nothing is released until they pass".to_owned()
            }
        }
    }
}

/// Runs the job in `root` and returns its findings, empty when clean. Mutation testing takes hours on several
/// machines, and the reference tests run where no issue may be written, so their jobs read what was found.
///
/// # Errors
///
/// A message when the results of a part of the mutation testing are missing.
pub fn run_scheduled<R: ToolRunner>(
    job: ScheduledJob,
    root: &Path,
    runner: &R,
) -> Result<Vec<Finding>, String> {
    match job {
        ScheduledJob::Audit => Ok(audit_findings(
            check(root, &[GuardrailName::Deny, GuardrailName::Audit], runner).results(),
        )),
        ScheduledJob::Mutants { quarter, parts } => quarter_findings(root, quarter, parts),
        ScheduledJob::Reference => Ok(reference_findings(root)),
    }
}

fn audit_findings(results: &[crate::GuardrailResult]) -> Vec<Finding> {
    results
        .iter()
        .flat_map(|result| match &result.outcome {
            Outcome::Failed(findings) => findings.iter().cloned().collect(),
            Outcome::Passed | Outcome::PassedWith(_) | Outcome::NotApplicable(_) => Vec::new(),
        })
        .collect()
}

/// An open tracking issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct OpenIssue {
    /// The issue number; lower numbers are older.
    pub number: u64,
}

/// What to do with the tracking issue after a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueAction {
    /// Open a new issue with the job's label.
    Open {
        /// The issue title.
        title: String,
        /// The issue body.
        body: String,
    },
    /// Replace an open issue's body and comment on it.
    Update {
        /// The issue to update.
        number: u64,
        /// The new body.
        body: String,
        /// The comment to add.
        comment: String,
    },
    /// Comment on an open issue and close it.
    Close {
        /// The issue to close.
        number: u64,
        /// The closing comment.
        comment: String,
    },
    /// Nothing to do.
    Nothing,
}

/// Decides the action from the open issues with the job's label and the run's findings
/// (data-model.md state table). With several open issues, the oldest is updated or closed.
#[must_use]
pub fn issue_action(
    job: ScheduledJob,
    open: &[OpenIssue],
    findings: &[Finding],
    run_url: &str,
) -> IssueAction {
    let oldest = open.iter().map(|issue| issue.number).min();
    let others: Vec<String> = open
        .iter()
        .map(|issue| issue.number)
        .filter(|number| Some(*number) != oldest)
        .map(|number| format!("#{number}"))
        .collect();
    let duplicates = if others.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nOther open issues labelled `{}` duplicate this one: {}.",
            job.label(),
            others.join(", ")
        )
    };
    match (oldest, findings.is_empty()) {
        (None, true) => IssueAction::Nothing,
        (None, false) => IssueAction::Open {
            title: job.title(),
            body: issue_body(job, findings, run_url),
        },
        (Some(number), false) => IssueAction::Update {
            number,
            body: issue_body(job, findings, run_url),
            comment: format!("Still found by {run_url}.{duplicates}"),
        },
        (Some(number), true) => IssueAction::Close {
            number,
            comment: format!("Resolved: {run_url} found nothing.{duplicates}"),
        },
    }
}

/// How long the list of findings in an issue may be: GitHub takes 65,536 characters in all.
const LONGEST_LIST: usize = 60_000;

fn issue_body(job: ScheduledJob, findings: &[Finding], run_url: &str) -> String {
    let items = match job {
        ScheduledJob::Audit | ScheduledJob::Reference => findings.iter().map(section).collect(),
        ScheduledJob::Mutants { .. } => mutant_lines(findings),
    };
    let fitting: Vec<&str> = items
        .iter()
        .scan(0, |length, item| {
            *length += item.chars().count();
            (*length <= LONGEST_LIST).then_some(item.as_str())
        })
        .collect();
    let rest = match items.len() - fitting.len() {
        0 => String::new(),
        more => format!("\nThis list is full. The run's log lists {more} more.\n"),
    };
    format!(
        "{}.\n\nFound by the scheduled run {run_url}. This issue is updated by each run and \
         closed when a run finds nothing (label `{}`).\n{}{rest}",
        job.title(),
        job.label(),
        fitting.concat()
    )
}

fn section(finding: &Finding) -> String {
    format!(
        "\n### {} — `{}`\n\n```text\n{}\n```\n",
        finding.rule, finding.location, finding.message
    )
}

/// A line for each mutant, the first of each file under the file's name.
fn mutant_lines(findings: &[Finding]) -> Vec<String> {
    let mut last = "";
    findings
        .iter()
        .map(|finding| {
            let (file, place) = finding
                .location
                .split_once(':')
                .unwrap_or((&finding.location, ""));
            let heading = if file == last {
                String::new()
            } else {
                format!("\n### `{file}`\n\n")
            };
            last = file;
            let rule = finding.rule.trim_start_matches("mutants: ");
            format!("{heading}- {place} {rule}: `{}`\n", finding.message)
        })
        .collect()
}

/// Lists the open issues with the job's label, decides the action, and applies it with `gh`.
///
/// # Errors
///
/// A message when a `gh` command fails or its output cannot be read.
pub fn sync_issue<R: ToolRunner>(
    job: ScheduledJob,
    findings: &[Finding],
    run_url: &str,
    root: &Path,
    runner: &R,
) -> Result<IssueAction, String> {
    let listed = runner.run(
        "gh",
        &[
            "issue",
            "list",
            "--label",
            &job.label(),
            "--state",
            "open",
            "--json",
            "number",
            "--limit",
            "100",
        ],
        root,
    );
    let action = issue_action(job, &open_issues(listed)?, findings, run_url);
    gh_commands(job, &action)
        .iter()
        .map(|args| {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            gh_result(&args, runner.run("gh", &args, root))
        })
        .collect::<Result<Vec<()>, String>>()
        .map(|_| action)
}

fn open_issues(listed: Result<ToolOutput, ToolError>) -> Result<Vec<OpenIssue>, String> {
    let output = listed.map_err(|error| error.to_string())?;
    gh_result(&["issue", "list"], Ok(output.clone()))?;
    serde_json::from_str(&output.stdout)
        .map_err(|error| format!("`gh issue list` printed something unexpected: {error}"))
}

fn gh_result(args: &[&str], result: Result<ToolOutput, ToolError>) -> Result<(), String> {
    let output = result.map_err(|error| error.to_string())?;
    if output.success() {
        Ok(())
    } else {
        Err(format!(
            "`gh {}` failed:\n{}",
            args.iter().take(2).copied().collect::<Vec<_>>().join(" "),
            failure_message(&output)
        ))
    }
}

/// The `gh` commands that apply `action`.
fn gh_commands(job: ScheduledJob, action: &IssueAction) -> Vec<Vec<String>> {
    let owned = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    match action {
        IssueAction::Nothing => Vec::new(),
        IssueAction::Open { title, body } => vec![
            owned(&[
                "label",
                "create",
                &job.label(),
                "--force",
                "--color",
                "B60205",
                "--description",
                "Tracking issue kept by a scheduled job",
            ]),
            owned(&[
                "issue",
                "create",
                "--title",
                title,
                "--body",
                body,
                "--label",
                &job.label(),
            ]),
        ],
        IssueAction::Update {
            number,
            body,
            comment,
        } => {
            let number = number.to_string();
            vec![
                owned(&["issue", "edit", &number, "--body", body]),
                owned(&["issue", "comment", &number, "--body", comment]),
            ]
        }
        IssueAction::Close { number, comment } => {
            vec![owned(&[
                "issue",
                "close",
                &number.to_string(),
                "--comment",
                comment,
            ])]
        }
    }
}

/// A one-line description of `action`.
#[must_use]
pub fn describe_action(job: ScheduledJob, action: &IssueAction) -> String {
    match action {
        IssueAction::Nothing => "tracking issue: nothing to do".to_owned(),
        IssueAction::Open { .. } => {
            format!(
                "tracking issue: open a new issue labelled `{}`",
                job.label()
            )
        }
        IssueAction::Update { number, .. } => format!("tracking issue: update #{number}"),
        IssueAction::Close { number, .. } => format!("tracking issue: close #{number}"),
    }
}

/// `cargo xtask scheduled <job>`: runs the job, then synchronizes its tracking issue, or with
/// `dry_run` only describes what it would do, as if no issue were open, without calling `gh`.
///
/// # Errors
///
/// The findings and the issue action when there are findings; the message when the job or `gh`
/// fails.
pub fn scheduled_command<R: ToolRunner>(
    job: ScheduledJob,
    root: &Path,
    run_url: &str,
    dry_run: bool,
    runner: &R,
) -> Result<String, String> {
    let findings = run_scheduled(job, root, runner)?;
    let action = if dry_run {
        Ok(issue_action(job, &[], &findings, run_url))
    } else {
        sync_issue(job, &findings, run_url, root, runner)
    }?;
    summary(job, &findings, &action)
}

fn summary(
    job: ScheduledJob,
    findings: &[Finding],
    action: &IssueAction,
) -> Result<String, String> {
    let lines = findings
        .iter()
        .map(|f| format!("{} {} {}\n", f.rule, f.location, f.message))
        .collect::<Vec<_>>()
        .concat();
    let text = format!("{lines}{}\n", describe_action(job, action));
    if findings.is_empty() {
        Ok(text)
    } else {
        Err(format!("{}{} finding(s)", text, findings.len()))
    }
}
