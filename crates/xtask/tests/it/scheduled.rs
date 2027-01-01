//! Contract tests for the scheduled jobs and their tracking issues (contracts/xtask-lib.md
//! "Scheduled jobs and tracking issues", data-model.md "Tracking issue").

use crate::fake;
use crate::temp;

use std::num::NonZeroU16;

use xtask::{
    Finding, IssueAction, OpenIssue, ScheduledJob, ToolError, ToolOutput, describe_action,
    issue_action, mutant_findings, run_scheduled, scheduled_command, sync_issue,
};

use fake::{Answer, Fake, out};
use temp::temp_workspace;

const URL: &str = "https://github.com/o/r/actions/runs/1";

/// Healthy tools, an advisory in `cargo audit`, and `issues` as the open tracking issues.
fn gh_with(issues: &'static str) -> impl Fn(&str, &[&str]) -> Result<ToolOutput, ToolError> {
    move |program, args| match (program, args) {
        ("gh", ["issue", "list", ..]) => out(0, issues),
        _ => out(0, ""),
    }
}

/// The job that reports on `quarter`, tested in `parts` parts.
fn mutants(quarter: &str, parts: u16) -> Result<ScheduledJob, String> {
    Ok(ScheduledJob::Mutants {
        quarter: quarter.parse()?,
        parts: NonZeroU16::new(parts).ok_or("no parts")?,
    })
}

fn finding(location: &str) -> Finding {
    Finding::new("mutants: missed", location, "replace f -> bool with true")
}

#[test]
fn jobs_have_stable_labels_and_titles() -> Result<(), String> {
    assert_eq!(ScheduledJob::Audit.label(), "scheduled-audit");
    assert_eq!(mutants("4", 5)?.label(), "scheduled-mutants-4");
    assert_eq!(ScheduledJob::Reference.label(), "scheduled-reference");
    assert!(ScheduledJob::Reference.title().contains("released"));
    assert!(ScheduledJob::Audit.title().contains("audit"));
    assert!(mutants("4", 5)?.title().contains("mutants"));
    Ok(())
}

#[test]
fn issue_actions_follow_the_state_table() -> Result<(), String> {
    let job = mutants("1", 5)?;
    let found = [finding("crates/x/src/lib.rs:3:5")];
    assert_eq!(issue_action(job, &[], &[], URL), IssueAction::Nothing);
    let IssueAction::Open { title, body } = issue_action(job, &[], &found, URL) else {
        panic!("expected an issue to be opened");
    };
    assert_eq!(title, job.title());
    assert!(
        body.contains(URL) && body.contains("crates/x/src/lib.rs`\n\n- 3:5"),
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
    Ok(())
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
fn the_mutants_job_reads_what_every_part_found() -> Result<(), String> {
    let root = temp_workspace(
        "scheduled-mutants",
        &[
            (
                "mutants.out.parts/quarter-3/part-1-of-2/mutants.out/missed.txt",
                b"crates/y/src/lib.rs:3:5: replace g with ()\ncrates/x/src/lib.rs:10:5: replace f with ()\n",
            ),
            (
                "mutants.out.parts/quarter-3/part-1-of-2/mutants.out/timeout.txt",
                b"",
            ),
            (
                "mutants.out.parts/quarter-3/part-2-of-2/mutants.out/missed.txt",
                b"",
            ),
            (
                "mutants.out.parts/quarter-3/part-2-of-2/mutants.out/timeout.txt",
                b"crates/x/src/lib.rs:9:5: replace h with ()\n",
            ),
        ],
    )?;
    let runner = Fake::new(|_, _| out(0, ""));
    let findings = run_scheduled(mutants("3", 2)?, &root, &runner)?;
    let places: Vec<&str> = findings.iter().map(|f| f.location.as_str()).collect();
    assert_eq!(
        places,
        [
            "crates/x/src/lib.rs:9:5",
            "crates/x/src/lib.rs:10:5",
            "crates/y/src/lib.rs:3:5"
        ]
    );
    assert_eq!(findings[0].rule, "mutants: timeout");
    assert_eq!(runner.calls(), Vec::<Vec<String>>::new());
    Ok(())
}

#[test]
fn the_mutants_job_fails_without_the_results_of_a_part() -> Result<(), String> {
    let root = temp_workspace(
        "scheduled-mutants-missing",
        &[
            (
                "mutants.out.parts/quarter-1/part-1-of-3/mutants.out/missed.txt",
                b"",
            ),
            (
                "mutants.out.parts/quarter-1/part-1-of-3/mutants.out/timeout.txt",
                b"",
            ),
            (
                "mutants.out.parts/quarter-1/part-2-of-3/mutants.out/missed.txt",
                b"",
            ),
        ],
    )?;
    let runner = Fake::new(|_, _| out(0, ""));
    let error = |quarter, parts| -> Result<String, String> {
        Ok(run_scheduled(mutants(quarter, parts)?, &root, &runner)
            .err()
            .unwrap_or_default())
    };
    assert!(error("1", 3)?.contains("timeout.txt"));
    assert!(error("1", 1)?.contains("part-1-of-1"));
    assert!(error("2", 3)?.contains("quarter-2"));
    Ok(())
}

#[test]
fn each_quarter_has_an_issue_that_lists_its_mutants_by_file() -> Result<(), String> {
    let found = mutant_findings(
        "crates/x/src/a.rs:3:5: replace f -> bool with true\ncrates/x/src/a.rs:4:5: replace > with >=\n\
         crates/x/src/b.rs:1:1: replace g with ()\nodd\n",
        "",
    );
    let IssueAction::Open { title, body } = issue_action(mutants("2", 5)?, &[], &found, URL) else {
        return Err("expected an issue to be opened".to_owned());
    };
    assert!(title.contains("quarter 2 of 4"), "{title}");
    assert!(body.contains("`scheduled-mutants-2`"), "{body}");
    assert!(
        body.contains(
            "\n### `crates/x/src/a.rs`\n\n- 3:5 missed: `replace f -> bool with true`\n- 4:5 missed: `replace > with >=`\n\
             \n### `crates/x/src/b.rs`\n\n- 1:1 missed: `replace g with ()`\n\n### `odd`\n"
        ),
        "{body}"
    );
    assert!(!body.contains("list is full"), "{body}");
    Ok(())
}

#[test]
fn an_issue_holds_what_github_takes_and_says_how_many_are_left_out() -> Result<(), String> {
    let found: Vec<Finding> = (0..3_000)
        .map(|line| finding(&format!("crates/x/src/é.rs:{line}:5")))
        .collect();
    let IssueAction::Open { body, .. } = issue_action(mutants("1", 5)?, &[], &found, URL) else {
        return Err("expected an issue to be opened".to_owned());
    };
    let listed = body.matches("\n- ").count();
    assert!((60_000..65_536).contains(&body.chars().count()));
    assert!(
        body.ends_with(&format!("lists {} more.\n", found.len() - listed)),
        "{listed}"
    );
    Ok(())
}

#[test]
fn syncing_opens_a_labelled_issue_when_none_is_open() -> Result<(), String> {
    let root = temp_workspace("scheduled-sync-open", &[])?;
    let runner = Fake::new(gh_with_none);
    let action = sync_issue(mutants("1", 5)?, &[finding("a")], URL, &root, &runner)?;
    assert!(matches!(action, IssueAction::Open { .. }));
    let calls = runner.calls();
    let subcommands: Vec<String> = calls.iter().map(|c| c[..3].join(" ")).collect();
    assert_eq!(
        subcommands,
        vec!["gh issue list", "gh label create", "gh issue create"]
    );
    assert!(calls[0].contains(&"scheduled-mutants-1".to_owned()));
    assert!(
        calls[2].contains(&"--label".to_owned())
            && calls[2].contains(&"scheduled-mutants-1".to_owned())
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
        &[
            (
                "mutants.out.parts/quarter-1/part-1-of-1/mutants.out/missed.txt",
                b"crates/x/src/lib.rs:3:5: replace f with ()\n",
            ),
            (
                "mutants.out.parts/quarter-1/part-1-of-1/mutants.out/timeout.txt",
                b"",
            ),
        ],
    )?;
    let job = mutants("1", 1)?;
    let runner = Fake::new(gh_with_none);
    let error = scheduled_command(job, &root, URL, true, &runner)
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("crates/x/src/lib.rs:3:5") && error.contains("1 finding"),
        "{error}"
    );
    assert!(error.contains("open a new issue"), "{error}");
    assert!(runner.calls().iter().all(|call| call[0] != "gh"));
    let runner = Fake::new(gh_with_none);
    assert!(scheduled_command(job, &root, URL, false, &runner).is_err());
    assert!(
        runner
            .calls()
            .iter()
            .any(|call| call[..3].join(" ") == "gh issue create")
    );
    let clean = temp_workspace(
        "scheduled-command-clean",
        &[
            (
                "mutants.out.parts/quarter-1/part-1-of-1/mutants.out/missed.txt",
                b"",
            ),
            (
                "mutants.out.parts/quarter-1/part-1-of-1/mutants.out/timeout.txt",
                b"",
            ),
        ],
    )?;
    let text = scheduled_command(job, &clean, URL, true, &Fake::new(gh_with_none))?;
    assert!(text.contains("nothing to do"), "{text}");
    let gh_down = Fake::new(|program, args| match (program, args) {
        ("gh", _) => out(1, ""),
        _ => out(0, ""),
    });
    assert!(scheduled_command(job, &clean, URL, false, &gh_down).is_err());
    let untested = temp_workspace("scheduled-command-untested", &[])?;
    assert!(scheduled_command(job, &untested, URL, true, &Fake::new(gh_with_none)).is_err());
    Ok(())
}
