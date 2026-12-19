//! The guardrails that run external tools (research R3, R7, R12).

use std::fs;
use std::path::Path;

use crate::report::{Finding, GuardrailName, Outcome};
use crate::runner::{ToolOutput, ToolRunner};

/// A Cargo subcommand installed separately, with the oldest version the guardrails accept.
struct CargoTool {
    subcommand: &'static str,
    install: &'static str,
    minimum: Version,
}

const LLVM_COV: CargoTool = CargoTool {
    subcommand: "llvm-cov",
    install: "cargo install --locked cargo-llvm-cov",
    minimum: Version(0, 9, 0),
};
const NEXTEST: CargoTool = CargoTool {
    subcommand: "nextest",
    install: "cargo install --locked cargo-nextest",
    minimum: Version(0, 9, 100),
};
const DENY: CargoTool = CargoTool {
    subcommand: "deny",
    install: "cargo install --locked cargo-deny",
    minimum: Version(0, 22, 0),
};
const AUDIT: CargoTool = CargoTool {
    subcommand: "audit",
    install: "cargo install --locked cargo-audit",
    minimum: Version(0, 23, 0),
};
const RUSTFMT: CargoTool = CargoTool {
    subcommand: "fmt",
    install: "rustup component add rustfmt",
    minimum: Version(0, 0, 0),
};
const CLIPPY: CargoTool = CargoTool {
    subcommand: "clippy",
    install: "rustup component add clippy",
    minimum: Version(0, 0, 0),
};

const FAIL_UNDER: [&str; 6] = [
    "--fail-under-lines",
    "100",
    "--fail-under-regions",
    "100",
    "--fail-under-functions",
    "100",
];
/// The default profile of `.config/nextest.toml` leaves out the timing tests.
const TEST_ARGS: [&str; 8] = [
    "llvm-cov",
    "nextest",
    "--workspace",
    "--all-targets",
    "--locked",
    "--color",
    "never",
    "--no-report",
];
/// The `timing` profile of `.config/nextest.toml` selects the timing tests.
const TIMING_ARGS: [&str; 10] = [
    "nextest",
    "run",
    "--profile",
    "timing",
    "--release",
    "--workspace",
    "--tests",
    "--locked",
    "--color",
    "never",
];
/// How many of the slowest tests a passing run reports.
const SLOWEST: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// Parses `x.y.z`, ignoring a leading `v` and any pre-release or build suffix.
    fn parse(text: &str) -> Option<Self> {
        let core = text
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or_default();
        let mut parts = core.split('.').map(str::parse::<u64>);
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch)), None) => {
                Some(Self(major, minor, patch))
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// `toolchain`: the active `rustc` is the release pinned in `rust-toolchain.toml`.
pub(crate) fn toolchain<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    let rule = "toolchain: pinned release";
    let pinned = match pinned_toolchain(root) {
        Ok(version) => version,
        Err(message) => return Outcome::failed(Finding::new(rule, "rust-toolchain.toml", message)),
    };
    match runner.run("rustc", &["--version"], root) {
        Err(error) => Outcome::failed(Finding::new(rule, "rustc --version", error.to_string())),
        Ok(output) => match first_line_token(&output.stdout, 1).and_then(Version::parse) {
            Some(active) if active == pinned => Outcome::Passed,
            _ => Outcome::failed(Finding::new(
                rule,
                "rustc --version",
                format!(
                    "the active compiler is `{}`, but rust-toolchain.toml pins {pinned}; \
                     install it with `rustup toolchain install {pinned}`",
                    output.combined()
                ),
            )),
        },
    }
}

fn pinned_toolchain(root: &Path) -> Result<Version, String> {
    let text = fs::read_to_string(root.join("rust-toolchain.toml"))
        .map_err(|error| format!("could not be read: {error}"))?;
    let value: toml::Table =
        toml::from_str(&text).map_err(|error| format!("is not valid TOML: {error}"))?;
    value
        .get("toolchain")
        .and_then(|t| t.get("channel"))
        .and_then(toml::Value::as_str)
        .and_then(Version::parse)
        .ok_or_else(|| "must pin `[toolchain] channel` to a release such as \"1.100.1\"".to_owned())
}

/// `fmt`: `cargo fmt --all --check`.
pub(crate) fn fmt<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    run_with(
        root,
        runner,
        GuardrailName::Fmt,
        &RUSTFMT,
        &["fmt", "--all", "--check"],
    )
}

/// `clippy`: the lint table over every target.
pub(crate) fn clippy<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    run_with(
        root,
        runner,
        GuardrailName::Clippy,
        &CLIPPY,
        &["clippy", "--workspace", "--all-targets", "--locked"],
    )
}

/// `tests`: every test but the timing tests, instrumented for the `coverage` guardrail.
pub(crate) fn tests<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    let tools = [&LLVM_COV, &NEXTEST];
    run_tests(root, runner, GuardrailName::Tests, &tools, &TEST_ARGS)
}

/// `timing`: the timing tests, one at a time in a release build, where their bounds are the
/// specifications' own.
pub(crate) fn timing<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    run_tests(
        root,
        runner,
        GuardrailName::Timing,
        &[&NEXTEST],
        &TIMING_ARGS,
    )
}

/// How `cargo nextest` starts the line of a test that passed.
const PASSED_TEST: &str = "PASS [";

/// Runs tests through `cargo nextest`: a pass reports the slowest of them, and a failure leaves
/// out the tests that passed.
fn run_tests<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    tools: &[&CargoTool],
    args: &[&str],
) -> Outcome {
    require_all(root, runner, name, tools)
        .map_or_else(|| attempt(root, runner, name, args), Err)
        .map_or_else(
            |finding| {
                let failures: Vec<&str> = finding
                    .message
                    .lines()
                    .filter(|line| !line.trim_start().starts_with(PASSED_TEST))
                    .collect();
                Outcome::failed(Finding::new(
                    finding.rule.clone(),
                    finding.location.clone(),
                    failures.join("\n"),
                ))
            },
            |output| slowest_tests(&output.combined()),
        )
}

/// A pass naming the slowest tests in `cargo nextest` output, whose lines read
/// `PASS [   1.234s] (1/2) package::binary test`, the count being absent in some versions.
fn slowest_tests(output: &str) -> Outcome {
    let mut times: Vec<(f64, &str)> = output
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(PASSED_TEST))
        .filter_map(|line| line.split_once("s] "))
        .filter_map(|(seconds, test)| seconds.trim().parse().ok().map(|s| (s, test)))
        .map(|(seconds, test)| {
            (
                seconds,
                test.split_once(") ").map_or(test, |(_, name)| name),
            )
        })
        .collect();
    if times.is_empty() {
        return Outcome::Passed;
    }
    times.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let slowest = times
        .iter()
        .take(SLOWEST)
        .map(|(seconds, test)| format!("{seconds:>8.1}s  {}", test.trim()));
    Outcome::PassedWith(
        std::iter::once("slowest tests:".to_owned())
            .chain(slowest)
            .collect(),
    )
}

/// `doctests`: every documentation example.
pub(crate) fn doctests<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    run_tool(
        root,
        runner,
        GuardrailName::Doctests,
        &["test", "--workspace", "--doc", "--locked"],
    )
}

/// `coverage`: 100 % of lines, regions, and functions. Reuses the `tests` run when it happened
/// in the same check; otherwise runs the tests itself.
pub(crate) fn coverage<R: ToolRunner>(root: &Path, runner: &R, tests_ran: bool) -> Outcome {
    let report: Vec<&str> = ["llvm-cov", "report", "--show-missing-lines"]
        .into_iter()
        .chain(FAIL_UNDER)
        .collect();
    let full: Vec<&str> = TEST_ARGS
        .iter()
        .copied()
        .filter(|arg| *arg != "--no-report")
        .chain(["--show-missing-lines"])
        .chain(FAIL_UNDER)
        .collect();
    let args = if tests_ran { report } else { full };
    let tools = [&LLVM_COV, &NEXTEST];
    require_all(root, runner, GuardrailName::Coverage, &tools).map_or_else(
        || run_tool(root, runner, GuardrailName::Coverage, &args),
        Outcome::failed,
    )
}

/// `deny`: advisories, licences, bans, and duplicates.
pub(crate) fn deny<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    advisory_outcome(run_with(
        root,
        runner,
        GuardrailName::Deny,
        &DENY,
        &["deny", "check"],
    ))
}

/// `audit`: known vulnerabilities.
pub(crate) fn audit<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    advisory_outcome(run_with(
        root,
        runner,
        GuardrailName::Audit,
        &AUDIT,
        &["audit"],
    ))
}

/// Explains a failure caused by an advisory database that could not be fetched.
fn advisory_outcome(outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Failed(findings) if findings.iter().any(|f| is_fetch_failure(&f.message)) => {
            Outcome::from_findings(
                findings
                    .iter()
                    .map(|f| {
                        Finding::new(
                            f.rule.clone(),
                            f.location.clone(),
                            format!(
                                "the advisory database could not be updated; check the network \
                                 connection and run the check again\n{}",
                                f.message
                            ),
                        )
                    })
                    .collect(),
            )
        }
        other => other,
    }
}

fn is_fetch_failure(output: &str) -> bool {
    output.lines().map(str::to_lowercase).any(|line| {
        line.contains("advisory")
            && ["failed", "couldn't", "could not", "unable"]
                .iter()
                .any(|word| line.contains(word))
    })
}

/// Checks that `tool` is installed and recent enough, then runs `cargo <args>`.
fn run_with<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    tool: &CargoTool,
    args: &[&str],
) -> Outcome {
    match require(root, runner, name, tool) {
        Some(finding) => Outcome::failed(finding),
        None => run_tool(root, runner, name, args),
    }
}

/// The first finding of [`require`] among `tools`.
fn require_all<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    tools: &[&CargoTool],
) -> Option<Finding> {
    tools
        .iter()
        .find_map(|tool| require(root, runner, name, tool))
}

/// A finding if `tool` is missing, too old, or reports a version that cannot be read.
fn require<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    tool: &CargoTool,
) -> Option<Finding> {
    let rule = format!("{name}: required tool");
    let command = format!("cargo {} --version", tool.subcommand);
    let output = match runner.run("cargo", &[tool.subcommand, "--version"], root) {
        Err(error) => return Some(Finding::new(rule, command, error.to_string())),
        Ok(output) => output,
    };
    if !output.success() {
        return Some(Finding::new(
            rule,
            command,
            format!(
                "`cargo {}` is not installed; install it with `{}`",
                tool.subcommand, tool.install
            ),
        ));
    }
    if tool.minimum == Version(0, 0, 0) {
        return None;
    }
    match first_version(&output.stdout) {
        Some(version) if version >= tool.minimum => None,
        Some(version) => Some(Finding::new(
            rule,
            command,
            format!(
                "version {version} is older than the required {}; update it with `{}`",
                tool.minimum, tool.install
            ),
        )),
        None => Some(Finding::new(
            rule,
            command,
            format!("could not read the version from `{}`", output.combined()),
        )),
    }
}

/// Runs `cargo <args>`: passed on status 0, otherwise failed with the tool's output.
fn run_tool<R: ToolRunner>(root: &Path, runner: &R, name: GuardrailName, args: &[&str]) -> Outcome {
    attempt(root, runner, name, args).map_or_else(Outcome::failed, |_| Outcome::Passed)
}

/// Runs `cargo <args>`: its output on status 0, otherwise a finding with it.
fn attempt<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    args: &[&str],
) -> Result<ToolOutput, Finding> {
    let command = format!("cargo {}", args.join(" "));
    let rule = name.as_str();
    match runner.run("cargo", args, root) {
        Err(error) => Err(Finding::new(rule, command, error.to_string())),
        Ok(output) if output.success() => Ok(output),
        Ok(output) => Err(Finding::new(rule, command, failure_message(&output))),
    }
}

pub(crate) fn failure_message(output: &ToolOutput) -> String {
    let text = output.combined();
    if text.is_empty() {
        format!("exited with status {} and printed nothing", output.status)
    } else {
        text
    }
}

fn first_line_token(text: &str, index: usize) -> Option<&str> {
    text.lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .nth(index)
}

/// The first word of the first line that is a version.
pub(crate) fn first_version(text: &str) -> Option<Version> {
    text.lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .find_map(Version::parse)
}
