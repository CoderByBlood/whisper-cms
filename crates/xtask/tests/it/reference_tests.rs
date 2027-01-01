//! Contract tests for `cargo xtask reference`: what it has the reference machine and this computer do, and what it
//! leaves for the tracking issue.

use std::path::Path;

use xtask::{
    ScheduledJob, ToolError, ToolOutput, reference_command, reference_findings, run_scheduled,
};

use crate::fake::{Answer, Fake, out};
use crate::temp::temp_workspace;

const MACHINE: &str = "timing@192.0.2.1";
const PACKAGES: &str = "crates/whisper/tests/fixtures/sdk/assemblyscript/package-lock.json";

/// Whether these are the arguments of the run of a half, and not of a build.
fn runs(args: &[&str]) -> bool {
    let all = args.join(" ");
    all.contains("--profile reference") && !all.contains("--no-run")
}

fn passing(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    match (program, runs(args)) {
        ("ssh", true) => out(0, "   PASS [   1.000s] (1/1) a::it a_reference::there\n"),
        ("env", true) => out(0, "   PASS [   1.000s] (1/1) a::it a_reference::here\n"),
        _ => out(0, ""),
    }
}

fn run(
    name: &str,
    answer: Answer,
    names: &[&str],
) -> (Result<String, String>, Vec<Vec<String>>, Vec<String>) {
    let root =
        temp_workspace(&format!("reference-{name}"), &[(PACKAGES, b"{}")]).unwrap_or_default();
    let runner = Fake::new(answer);
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let said = reference_command(&root, Some(MACHINE), &names, &runner);
    let left = reference_findings(&root);
    let left = { left.iter() }.map(|one| format!("{} {}: {}", one.rule, one.location, one.message));
    (said, runner.calls(), left.collect())
}

#[test]
fn both_halves_run_once_the_machine_has_the_same_program() {
    let (said, calls, left) = run("passes", passing, &["feeds_reference::"]);
    let said = said.unwrap();
    assert!(said.contains("there") && said.contains("here"), "{said}");
    assert_eq!(left, Vec::<String>::new());
    let calls: Vec<String> = calls.iter().map(|call| call.join(" ")).collect();
    let at = |wanted: fn(&str) -> bool| calls.iter().position(|call| wanted(call)).unwrap();
    let copied = at(|call| {
        // What is built there stays there, or it is all built again each time.
        call.starts_with("rsync ")
            && call.contains(" --exclude=/target --exclude=node_modules ")
            && call.ends_with(" ./ timing@192.0.2.1:whisper-cms/")
    });
    let packages = at(|call| call.contains("npm") && !call.starts_with("ssh"));
    let prepared = at(|call| call.starts_with("ssh ") && call.ends_with("--no-run"));
    let built = at(|call| call.starts_with("cargo ") && call.ends_with("--no-run"));
    let there = at(|call| call.starts_with("ssh ") && call.ends_with(" never feeds_reference::"));
    let here = at(|call| {
        call.starts_with("env REFERENCE_MACHINE=timing@192.0.2.1 cargo nextest run ")
            && call.ends_with(" feeds_reference:: --run-ignored only")
    });
    assert_eq!((copied, packages), (0, 1));
    assert!(prepared.max(built) < there && there < here, "{calls:?}");
    assert_eq!(calls.len(), 6);
}

#[test]
fn what_fails_is_told_with_what_it_printed_each_once() {
    fn failing(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match (program, runs(args)) {
            ("ssh", true) => out(
                100,
                "        SLOW [> 60.000s] (─────) a::it b_reference::slow\n\
                 \x20       FAIL [   2.000s] (1/3) a::it b_reference::slow\n\
                 \x20 stdout ───\n\
                 \x20   95 % within 80 ms\n\
                 \x20   of [2, 1]\n\
                 \x20    TIMEOUT [ 600.000s] (2/3) a::it b_reference::hangs\n\
                 \x20       PASS [   2.000s] a::it b_reference::fine\n\
                 \x20 stdout ───\n\
                 \x20   95 % within 2 ms\n\
                 ────────────\n\
                 \x20    Summary [ 700.000s] 3 tests run\n\
                 \x20       FAIL [   2.000s] (1/3) a::it b_reference::slow\n",
            ),
            _ => passing(program, args),
        }
    }
    let (said, _, left) = run("fails", failing, &[]);
    let said = said.unwrap_err();
    assert!(said.contains("2 failed:"), "{said}");
    assert_eq!(
        left,
        [
            "reference a::it b_reference::slow: FAIL\n  stdout ───\n    95 % within 80 ms\n    of [2, 1]",
            "reference a::it b_reference::hangs: TIMEOUT",
        ]
    );
}

#[test]
fn a_run_that_ends_badly_without_a_failed_test_is_a_failure_whose_middle_is_left_out() {
    fn odd(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match (program, runs(args)) {
            ("ssh", true) => out(255, &format!("begin of 192.0.2.1 {}end", "x".repeat(4_000))),
            ("env", true) => Err(ToolError::NotFound {
                program: "env".to_owned(),
            }),
            _ => out(0, ""),
        }
    }
    let (_, _, left) = run("odd", odd, &[]);
    let [ssh, env] = left.as_slice() else {
        panic!("{left:?}");
    };
    assert!(
        ssh.starts_with("reference ssh: begin of [the machine] x") && ssh.contains("\n[…]\n"),
        "{ssh}"
    );
    assert!(ssh.ends_with("xendboom") && ssh.len() < 3_100, "{ssh}");
    assert!(env.contains("not found"), "{env}");
}

#[test]
fn without_the_program_on_both_sides_no_test_runs() {
    fn no_way(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "rsync" => out(255, ""),
            _ => passing(program, args),
        }
    }
    fn no_packages(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["ci", ..] => out(1, ""),
            _ => passing(program, args),
        }
    }
    fn no_ssh(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "ssh" => Err(ToolError::NotFound {
                program: "ssh".to_owned(),
            }),
            _ => passing(program, args),
        }
    }
    fn no_build(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "cargo" => out(101, ""),
            _ => passing(program, args),
        }
    }
    fn no_end(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        assert_ne!(program, "ssh");
        passing(program, args)
    }
    for (name, answer, wanted) in [
        ("way", no_way as Answer, "rsync: boom"),
        ("packages", no_packages, "ci"),
        ("ssh", no_ssh, "ssh: `ssh` was not found"),
        ("build", no_build, "cargo: boom"),
        ("end", no_end, "ssh: it did not end"),
    ] {
        let (said, calls, left) = run(name, answer, &[]);
        assert!(said.is_err(), "{name}");
        assert!(
            left.len() == 1 && left[0].contains(wanted),
            "{name}: {left:?}"
        );
        let ran = |call: &Vec<String>| runs(&call.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(!calls.iter().any(ran), "{name}: {calls:?}");
    }
}

#[test]
fn a_run_needs_a_machine_and_tests() {
    let runner = Fake::new(passing);
    let said = reference_command(Path::new("."), None, &[], &runner).unwrap_err();
    assert!(said.contains("REFERENCE_MACHINE"), "{said}");
    assert_eq!(runner.calls(), Vec::<Vec<String>>::new());
    let (said, calls, _) = run("shell", passing, &["a; b"]);
    assert!(said.unwrap_err().contains("`a; b`"));
    assert_eq!(calls, Vec::<Vec<String>>::new());
    let (said, _, _) = run("nothing", |_, _| out(0, ""), &["one", "two"]);
    assert!(said.unwrap_err().contains("one or two"));
}

#[test]
fn results_that_cannot_be_written_or_read_are_told() -> Result<(), String> {
    let root = temp_workspace("reference-no-results", &[("target", b"a file")])?;
    let said = reference_command(&root, Some(MACHINE), &[], &Fake::new(passing)).unwrap_err();
    assert!(said.contains("reference.json"), "{said}");
    let found = run_scheduled(ScheduledJob::Reference, &root, &Fake::new(passing))?;
    assert!(
        found.len() == 1 && found[0].message.contains("did not run"),
        "{found:?}"
    );
    let root = temp_workspace("reference-bad-results", &[("target/reference.json", b"{")])?;
    let found = reference_findings(&root);
    assert!(
        found.len() == 1 && found[0].message.contains("did not run"),
        "{found:?}"
    );
    Ok(())
}
