//! Contract tests for the scheduled jobs and their tracking issues (contracts/xtask-lib.md
//! "Scheduled jobs and tracking issues", data-model.md "Tracking issue").

#[path = "support/temp.rs"]
mod temp;

use std::cell::RefCell;
use std::path::Path;

use xtask::{
    Finding, IssueAction, OpenIssue, ScheduledJob, ToolError, ToolOutput, ToolRunner,
    describe_action, issue_action, mutant_findings, run_scheduled, scheduled_command, sync_issue,
};

use temp::temp_workspace;

const URL: &str = "https://github.com/o/r/actions/runs/1";

type Answer = fn(&str, &[&str]) -> Result<ToolOutput, ToolError>;

/// Answers with a function of the program and its arguments, and records every call.
struct Fake {
    answer: Answer,
    calls: RefCell<Vec<Vec<String>>>,
}

impl Fake {
    fn new(answer: Answer) -> Self {
        Self {
            answer,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }
}

impl ToolRunner for Fake {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        self.calls.borrow_mut().push(
            std::iter::once(program)
                .chain(args.iter().copied())
                .map(str::to_owned)
                .collect(),
        );
        (self.answer)(program, args)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "fake runners return this directly as their answer"
)]
fn out(status: i32, stdout: &str) -> Result<ToolOutput, ToolError> {
    Ok(ToolOutput {
        status,
        stdout: stdout.into(),
        stderr: if status == 0 {
            String::new()
        } else {
            "boom".into()
        },
    })
}

/// Healthy tools, an advisory in `cargo audit`, and `issues` as the open tracking issues.
fn gh_with(issues: &'static str) -> impl Fn(&str, &[&str]) -> Result<ToolOutput, ToolError> {
    move |program, args| match (program, args) {
        ("gh", ["issue", "list", ..]) => out(0, issues),
        _ => out(0, ""),
    }
}

fn finding(location: &str) -> Finding {
    Finding::new("mutants: missed", location, "replace f -> bool with true")
}

#[test]
fn jobs_have_stable_labels_and_titles() {
    assert_eq!(ScheduledJob::Audit.label(), "scheduled-audit");
    assert_eq!(ScheduledJob::Mutants.label(), "scheduled-mutants");
    assert!(ScheduledJob::Audit.title().contains("audit"));
    assert!(ScheduledJob::Mutants.title().contains("mutants"));
}

#[test]
fn mutant_lines_become_findings_with_their_location() {
    let findings = mutant_findings(
        "crates/x/src/lib.rs:3:5: replace f -> bool with true\n\n",
        "crates/x/src/lib.rs:9:1: replace g with ()\nodd line\n",
    );
    assert_eq!(
        findings,
        vec![
            Finding::new(
                "mutants: missed",
                "crates/x/src/lib.rs:3:5",
                "replace f -> bool with true"
            ),
            Finding::new(
                "mutants: timeout",
                "crates/x/src/lib.rs:9:1",
                "replace g with ()"
            ),
            Finding::new("mutants: timeout", "odd line", ""),
        ]
    );
}

#[test]
fn issue_actions_follow_the_state_table() {
    let job = ScheduledJob::Mutants;
    let found = [finding("crates/x/src/lib.rs:3:5")];
    assert_eq!(issue_action(job, &[], &[], URL), IssueAction::Nothing);
    let IssueAction::Open { title, body } = issue_action(job, &[], &found, URL) else {
        panic!("expected an issue to be opened");
    };
    assert_eq!(title, job.title());
    assert!(
        body.contains(URL) && body.contains("crates/x/src/lib.rs:3:5"),
        "{body}"
    );
    assert!(body.contains("replace f -> bool with true"), "{body}");
    let open = [OpenIssue { number: 12 }];
    assert!(matches!(
        issue_action(job, &open, &found, URL),
        IssueAction::Update { number: 12, ref comment, .. } if comment.contains(URL) && !comment.contains("duplicate")
    ));
    assert!(matches!(
        issue_action(job, &open, &[], URL),
        IssueAction::Close { number: 12, ref comment } if comment.contains(URL)
    ));
}

#[test]
fn with_several_open_issues_the_oldest_is_kept_and_the_others_named() {
    let open = [
        OpenIssue { number: 20 },
        OpenIssue { number: 7 },
        OpenIssue { number: 9 },
    ];
    let action = issue_action(ScheduledJob::Audit, &open, &[finding("a")], URL);
    assert!(
        matches!(&action, IssueAction::Update { number: 7, comment, .. } if comment.contains("#20, #9")),
        "{action:?}"
    );
    let action = issue_action(ScheduledJob::Audit, &open, &[], URL);
    assert!(
        matches!(&action, IssueAction::Close { number: 7, comment } if comment.contains("#20"))
    );
}

#[test]
fn actions_are_described_in_one_line() {
    let job = ScheduledJob::Audit;
    assert!(describe_action(job, &IssueAction::Nothing).contains("nothing"));
    let open = IssueAction::Open {
        title: String::new(),
        body: String::new(),
    };
    assert!(describe_action(job, &open).contains("scheduled-audit"));
    let update = IssueAction::Update {
        number: 4,
        body: String::new(),
        comment: String::new(),
    };
    assert!(describe_action(job, &update).contains("update #4"));
    let close = IssueAction::Close {
        number: 4,
        comment: String::new(),
    };
    assert!(describe_action(job, &close).contains("close #4"));
}

#[test]
fn the_audit_job_reports_the_deny_and_audit_findings() -> Result<(), String> {
    let root = temp_workspace("scheduled-audit", &[])?;
    let runner = Fake::new(|_, args| match args {
        ["audit", "--version"] => out(0, "cargo-audit 0.23.0\n"),
        ["deny", "--version"] => out(0, "cargo-deny 0.22.3\n"),
        ["audit"] => out(1, "RUSTSEC-2026-0001: bad crate"),
        _ => out(0, ""),
    });
    let findings = run_scheduled(ScheduledJob::Audit, &root, &runner)?;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|f| f.message.contains("RUSTSEC-2026-0001"))
    );
    Ok(())
}

#[test]
fn the_mutants_job_reads_its_results_for_statuses_0_2_and_3() -> Result<(), String> {
    let root = temp_workspace(
        "scheduled-mutants",
        &[
            (
                "mutants.out/missed.txt",
                b"crates/x/src/lib.rs:3:5: replace f with ()\n",
            ),
            ("mutants.out/timeout.txt", b""),
        ],
    )?;
    for answer in [
        (|_: &str, _: &[&str]| out(0, "")) as Answer,
        |_, _| out(2, ""),
        |_, _| out(3, ""),
    ] {
        let runner = Fake::new(answer);
        let findings = run_scheduled(ScheduledJob::Mutants, &root, &runner)?;
        assert_eq!(findings.len(), 1);
        assert_eq!(
            runner.calls(),
            vec![vec!["cargo", "mutants", "--workspace", "--no-shuffle"]]
        );
    }
    let empty = temp_workspace("scheduled-mutants-clean", &[])?;
    assert_eq!(
        run_scheduled(ScheduledJob::Mutants, &empty, &Fake::new(|_, _| out(0, "")))?,
        Vec::new()
    );
    Ok(())
}

#[test]
fn the_mutants_job_fails_when_cargo_mutants_does() -> Result<(), String> {
    let root = temp_workspace("scheduled-mutants-fail", &[])?;
    let error = run_scheduled(ScheduledJob::Mutants, &root, &Fake::new(|_, _| out(4, "")))
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("cargo mutants") && error.contains("boom"),
        "{error}"
    );
    let missing = Fake::new(|program, _| {
        Err(ToolError::NotFound {
            program: program.into(),
        })
    });
    assert!(run_scheduled(ScheduledJob::Mutants, &root, &missing).is_err());
    Ok(())
}

#[test]
fn syncing_opens_a_labelled_issue_when_none_is_open() -> Result<(), String> {
    let root = temp_workspace("scheduled-sync-open", &[])?;
    let runner = Fake::new(gh_with_none);
    let action = sync_issue(ScheduledJob::Mutants, &[finding("a")], URL, &root, &runner)?;
    assert!(matches!(action, IssueAction::Open { .. }));
    let calls = runner.calls();
    let subcommands: Vec<String> = calls.iter().map(|c| c[..3].join(" ")).collect();
    assert_eq!(
        subcommands,
        vec!["gh issue list", "gh label create", "gh issue create"]
    );
    assert!(calls[0].contains(&"scheduled-mutants".to_owned()));
    assert!(
        calls[2].contains(&"--label".to_owned())
            && calls[2].contains(&"scheduled-mutants".to_owned())
    );
    Ok(())
}

fn gh_with_none(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    gh_with("[]")(program, args)
}

fn gh_with_one(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    gh_with(r#"[{"number":5}]"#)(program, args)
}

#[test]
fn syncing_updates_or_closes_the_open_issue() -> Result<(), String> {
    let root = temp_workspace("scheduled-sync-update", &[])?;
    let runner = Fake::new(gh_with_one);
    sync_issue(ScheduledJob::Audit, &[finding("a")], URL, &root, &runner)?;
    let subcommands: Vec<String> = runner.calls().iter().map(|c| c[..4].join(" ")).collect();
    assert_eq!(
        subcommands,
        vec![
            "gh issue list --label",
            "gh issue edit 5",
            "gh issue comment 5"
        ]
    );
    let runner = Fake::new(gh_with_one);
    sync_issue(ScheduledJob::Audit, &[], URL, &root, &runner)?;
    let subcommands: Vec<String> = runner.calls().iter().map(|c| c[..4].join(" ")).collect();
    assert_eq!(
        subcommands,
        vec!["gh issue list --label", "gh issue close 5"]
    );
    let runner = Fake::new(gh_with_none);
    assert_eq!(
        sync_issue(ScheduledJob::Audit, &[], URL, &root, &runner)?,
        IssueAction::Nothing
    );
    assert_eq!(runner.calls().len(), 1);
    Ok(())
}

#[test]
fn gh_failures_are_errors() -> Result<(), String> {
    let root = temp_workspace("scheduled-sync-fail", &[])?;
    let cases: [Answer; 5] = [
        |program, args| match args {
            ["issue", "list", ..] => out(0, "[]"),
            _ => Err(ToolError::NotFound {
                program: program.into(),
            }),
        },
        |program, _| {
            Err(ToolError::NotFound {
                program: program.into(),
            })
        },
        |_, _| out(1, ""),
        |_, _| out(0, "not json"),
        |_, args| match args {
            ["issue", "list", ..] => out(0, "[]"),
            _ => out(1, ""),
        },
    ];
    for answer in cases {
        let error = sync_issue(
            ScheduledJob::Audit,
            &[finding("a")],
            URL,
            &root,
            &Fake::new(answer),
        );
        assert!(error.is_err(), "{error:?}");
    }
    let error = sync_issue(
        ScheduledJob::Audit,
        &[finding("a")],
        URL,
        &root,
        &Fake::new(cases[2]),
    )
    .err()
    .unwrap_or_default();
    assert!(
        error.contains("gh issue list") && error.contains("boom"),
        "{error}"
    );
    Ok(())
}

#[test]
fn the_command_exits_with_findings_and_dry_runs_call_no_gh() -> Result<(), String> {
    let root = temp_workspace(
        "scheduled-command",
        &[(
            "mutants.out/missed.txt",
            b"crates/x/src/lib.rs:3:5: replace f with ()\n",
        )],
    )?;
    let runner = Fake::new(gh_with_none);
    let error = scheduled_command(ScheduledJob::Mutants, &root, URL, true, &runner)
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("crates/x/src/lib.rs:3:5") && error.contains("1 finding"),
        "{error}"
    );
    assert!(error.contains("open a new issue"), "{error}");
    assert!(runner.calls().iter().all(|call| call[0] != "gh"));
    let runner = Fake::new(gh_with_none);
    assert!(scheduled_command(ScheduledJob::Mutants, &root, URL, false, &runner).is_err());
    assert!(
        runner
            .calls()
            .iter()
            .any(|call| call[..3].join(" ") == "gh issue create")
    );
    let clean = temp_workspace("scheduled-command-clean", &[])?;
    let text = scheduled_command(
        ScheduledJob::Mutants,
        &clean,
        URL,
        true,
        &Fake::new(gh_with_none),
    )?;
    assert!(text.contains("nothing to do"), "{text}");
    let gh_down = Fake::new(|program, args| match (program, args) {
        ("gh", _) => out(1, ""),
        _ => out(0, ""),
    });
    assert!(scheduled_command(ScheduledJob::Mutants, &clean, URL, false, &gh_down).is_err());
    let failing = Fake::new(|_, _| out(4, ""));
    assert!(scheduled_command(ScheduledJob::Mutants, &clean, URL, true, &failing).is_err());
    Ok(())
}
