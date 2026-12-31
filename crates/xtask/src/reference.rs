//! The reference tests (constitution, Types of tests): one half runs on the reference machine, and the visitors of the
//! other half ask it from this computer.

use std::fs;
use std::path::Path;
use std::thread;

use serde::{Deserialize, Serialize};

use crate::report::{Finding, GuardrailName};
use crate::runner::ToolRunner;
use crate::tools::{failure_message, install_fixtures};

/// What failed, for `cargo xtask scheduled reference`, relative to the workspace.
const RESULTS: &str = "target/reference.json";

/// Where the machine has the workspace, in the home of the user that it lets in.
const THERE: &str = "whisper-cms";

/// The reference tests are all in the binaries named `it`.
const TESTS: [&str; 12] = [
    "nextest",
    "run",
    "--profile",
    "reference",
    "--release",
    "--workspace",
    "--test",
    "it",
    "--locked",
    "--no-tests=pass",
    "--color",
    "never",
];

/// How much of what a failed test printed is kept, from its beginning and from its end.
const KEPT: usize = 1_500;

/// A test that failed, or a step before the tests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Failure {
    test: String,
    said: String,
}

/// `cargo xtask reference`: brings this workspace to `machine`, builds it there and here, and runs the reference tests
/// whose names have one of `names` in them, or all. What failed is also left for `cargo xtask scheduled reference`.
///
/// # Errors
///
/// What the tests printed, and the names of those that failed.
pub fn reference_command<R: ToolRunner>(
    root: &Path,
    machine: Option<&str>,
    names: &[String],
    runner: &R,
) -> Result<String, String> {
    let machine = machine.ok_or(
        "name the reference machine with `--machine user@address` or `REFERENCE_MACHINE`; \
         docs/contributing/engineering-standards.md says how one is set up",
    )?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "_:".contains(c);
    if let Some(name) = names.iter().find(|name| !name.chars().all(plain)) {
        return Err(format!("`{name}` is no part of a test's name"));
    }
    let (printed, failures) = match prepare(root, machine, runner) {
        Err(failure) => (String::new(), vec![failure]),
        Ok(()) => tests(root, machine, names, runner),
    };
    if !names.is_empty() && failures.is_empty() && !printed.contains("PASS [") {
        return Err(format!("no reference test is named {}", names.join(" or ")));
    }
    // The issue is for everyone, and where the machine is concerns nobody.
    let host = machine.rsplit('@').next().unwrap_or(machine);
    let failures: Vec<_> = { failures.into_iter() }
        .map(|failure| Failure {
            said: failure.said.replace(host, "[the machine]"),
            ..failure
        })
        .collect();
    leave(root, &failures)?;
    if failures.is_empty() {
        return Ok(printed);
    }
    let list: Vec<_> = { failures.iter() }
        .map(|failure| format!("  {}\n{}\n", failure.test, failure.said))
        .collect();
    let list = list.concat();
    Err(format!("{printed}\n{} failed:\n{list}", failures.len()))
}

/// Has the same program on the machine and here, and the packages that tests build plugins with.
fn prepare<R: ToolRunner>(root: &Path, machine: &str, runner: &R) -> Result<(), Failure> {
    let to = format!("{machine}:{THERE}/");
    // By their content, and without their dates, so that the machine builds only what changed.
    // What is built there stays. The `rsync` of macOS deletes what only `.gitignore` names, so it is named here too.
    let copy = [
        "-rlpcz",
        "--delete",
        "--exclude=/.git",
        "--exclude=/target",
        "--exclude=node_modules",
        "--filter=:- .gitignore",
        "-e",
        "ssh -o BatchMode=yes",
        "./",
        &to,
    ];
    step(root, "rsync", &copy, runner)?;
    let build = [&TESTS[..], &["--no-run"]].concat();
    let there = format!(
        "rustup toolchain install && \
         npm ci --no-audit --no-fund --prefix crates/whisper/tests/fixtures/sdk/assemblyscript && \
         cargo {}",
        build.join(" ")
    );
    let packages = install_fixtures(root, runner, GuardrailName::Tests);
    if let Some(finding) = packages {
        return Err(failure(finding.location, &finding.message));
    }
    thread::scope(|scope| {
        let there = scope.spawn(|| step(root, "ssh", &remote(machine, &there), runner));
        let here = step(root, "cargo", &build, runner);
        there.join().map_or_else(
            |_| Err(failure("ssh".to_owned(), "it did not end")),
            |there| there.and(here),
        )
    })
}

/// The arguments of `ssh` that have the machine run `command` where the workspace is.
fn remote(machine: &str, command: &str) -> [String; 6] {
    // `/tmp` is memory on some systems, and a site is on a disk.
    let command = format!(
        "cd {THERE} && export PATH=\"$HOME/.cargo/bin:$PATH\" TMPDIR=/var/tmp && {command}"
    );
    [
        "-o".to_owned(),
        "BatchMode=yes".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        machine.to_owned(),
        command,
    ]
}

/// Runs a program that has to succeed before the tests.
fn step<R: ToolRunner, S: AsRef<str>>(
    root: &Path,
    program: &str,
    args: &[S],
    runner: &R,
) -> Result<(), Failure> {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    match runner.run(program, &args, root) {
        Err(error) => Err(failure(program.to_owned(), &error.to_string())),
        Ok(output) if output.success() => Ok(()),
        Ok(output) => Err(failure(program.to_owned(), &failure_message(&output))),
    }
}

/// What both halves of the tests printed, and what failed of them. They run one after the other.
fn tests<R: ToolRunner>(
    root: &Path,
    machine: &str,
    names: &[String],
    runner: &R,
) -> (String, Vec<Failure>) {
    let names = names.iter().map(String::as_str);
    let selected: Vec<&str> = TESTS.into_iter().chain(names).collect();
    let there = remote(machine, &format!("cargo {}", selected.join(" ")));
    let there: Vec<&str> = there.iter().map(String::as_str).collect();
    // Those whose visitors are here are ignored elsewhere.
    let setting = format!("REFERENCE_MACHINE={machine}");
    let here = [
        &[&setting, "cargo"],
        &selected[..],
        &["--run-ignored", "only"],
    ]
    .concat();
    let halves = [("ssh", there), ("env", here)].map(|(program, args)| {
        match runner.run(program, &args, root) {
            Err(error) => {
                let failed = failure(program.to_owned(), &error.to_string());
                (String::new(), vec![failed])
            }
            Ok(output) => {
                let printed = format!("{}\n", output.combined());
                let mut failed = failed_tests(&printed);
                if failed.is_empty() && !output.success() {
                    failed.push(failure(program.to_owned(), &failure_message(&output)));
                }
                (printed, failed)
            }
        }
    });
    let (printed, failed): (Vec<_>, Vec<_>) = halves.into_iter().unzip();
    (printed.concat(), failed.concat())
}

/// A failure that keeps the beginning and the end of a long `said`.
fn failure(test: String, said: &str) -> Failure {
    let length = said.chars().count();
    let said = if length > 2 * KEPT {
        let begin: String = said.chars().take(KEPT).collect();
        let end: String = said.chars().skip(length - KEPT).collect();
        format!("{begin}\n[…]\n{end}")
    } else {
        said.to_owned()
    };
    Failure { test, said }
}

/// How a test ended, and its name, from a line of `cargo nextest` such as `FAIL [   1.234s] (1/2) package::binary test`.
fn ended(line: &str) -> Option<(&str, &str)> {
    let (how, rest) = line.trim().split_once(" [")?;
    let (seconds, test) = rest.split_once("s] ")?;
    seconds.trim().parse::<f64>().ok()?;
    let name = test.split_once(") ").map_or(test, |(_, name)| name);
    Some((how, name.trim()))
}

/// The tests that failed according to `printed`, each once, with what they printed: it follows the line that tells how a
/// test ended, up to the next such line, or one that divides.
fn failed_tests(printed: &str) -> Vec<Failure> {
    let mut found: Vec<Failure> = Vec::new();
    let mut lines = printed.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((how, test)) = ended(line) else {
            continue;
        };
        if ["PASS", "SLOW", "LEAK", "Summary"].contains(&how)
            || found.iter().any(|one| one.test == test)
        {
            continue;
        }
        let mut said = vec![how];
        while let Some(line) =
            lines.next_if(|line| ended(line).is_none() && !line.starts_with("────"))
        {
            said.push(line);
        }
        found.push(failure(test.to_owned(), said.join("\n").trim()));
    }
    found
}

/// Writes `failures` where [`reference_findings`] reads them.
fn leave(root: &Path, failures: &[Failure]) -> Result<(), String> {
    let file = root.join(RESULTS);
    serde_json::to_string(failures)
        .map_err(std::io::Error::from)
        .and_then(|text| {
            fs::create_dir_all(root.join("target")).and_then(|()| fs::write(&file, text))
        })
        .map_err(|error| format!("{}: {error}", file.display()))
}

/// What the last run of the reference tests in `root` found. Without its results nobody knows whether the tests pass,
/// and that is a finding too.
#[must_use]
pub fn reference_findings(root: &Path) -> Vec<Finding> {
    let read = fs::read_to_string(root.join(RESULTS)).map_err(|error| error.to_string());
    let failures = read.and_then(|text| {
        serde_json::from_str::<Vec<Failure>>(&text).map_err(|error| error.to_string())
    });
    let failures = failures.unwrap_or_else(|error| {
        let said = format!("the tests did not run to their end: {error}");
        vec![failure(RESULTS.to_owned(), &said)]
    });
    failures
        .into_iter()
        .map(|failure| Finding::new("reference", failure.test, failure.said))
        .collect()
}
