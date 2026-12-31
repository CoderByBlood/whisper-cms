//! The guardrails that run external tools (research R3, R7, R12).

use std::fs;
use std::path::{Path, PathBuf};

use crate::part::Part;
use crate::report::{Finding, GuardrailName, Outcome};
use crate::runner::{ToolOutput, ToolRunner};
use crate::settings::read_targets;

/// The AssemblyScript SDK's sources: a workspace with them builds AssemblyScript plugins, which
/// needs Node.js (specs/024-extension-sdk research R19).
const ASSEMBLYSCRIPT_SDK: &str = "sdk/assemblyscript";
/// The npm project of the AssemblyScript fixture plugins, which the `tests` guardrail installs and
/// the `audit` guardrail checks when its lock file exists.
pub(crate) const SDK_FIXTURES: &str = "crates/whisper/tests/fixtures/sdk/assemblyscript";
/// The oldest Node.js that runs the AssemblyScript compiler for the SDK.
const NODE_MINIMUM: Version = Version(24, 0, 0);
/// The target of Rust plugins; the toolchain guardrail checks it is installed when it is pinned.
const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// `npm` as a process is started on this platform: on Windows it is a `.cmd` script.
pub(crate) const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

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
/// The default profile of `.config/nextest.toml` leaves out the tests that need a release build.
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
/// The `performance` profile of `.config/nextest.toml` selects the functional and performance tests that need a release
/// build. They are all in the binaries named `it`; building the others takes minutes.
const PERFORMANCE_ARGS: [&str; 11] = [
    "nextest",
    "run",
    "--profile",
    "performance",
    "--release",
    "--workspace",
    "--test",
    "it",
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

/// `toolchain`: the active `rustc` is the release pinned in `rust-toolchain.toml`; with the SDKs,
/// Node.js 24 or later and the pinned WebAssembly target are installed too.
pub(crate) fn toolchain<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    Outcome::from_findings(
        [
            rustc_finding(root, runner),
            node_finding(root, runner),
            wasm_target_finding(root, runner),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

fn rustc_finding<R: ToolRunner>(root: &Path, runner: &R) -> Option<Finding> {
    let rule = "toolchain: pinned release";
    let pinned = match pinned_toolchain(root) {
        Ok(version) => version,
        Err(message) => return Some(Finding::new(rule, "rust-toolchain.toml", message)),
    };
    match runner.run("rustc", &["--version"], root) {
        Err(error) => Some(Finding::new(rule, "rustc --version", error.to_string())),
        Ok(output) => match first_line_token(&output.stdout, 1).and_then(Version::parse) {
            Some(active) if active == pinned => None,
            _ => Some(Finding::new(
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

/// Node.js, which runs the AssemblyScript compiler, when the workspace has the AssemblyScript SDK.
fn node_finding<R: ToolRunner>(root: &Path, runner: &R) -> Option<Finding> {
    if !root.join(ASSEMBLYSCRIPT_SDK).is_dir() {
        return None;
    }
    let (rule, command) = ("toolchain: node", "node --version");
    let install = format!(
        "install Node.js {} or later from https://nodejs.org",
        NODE_MINIMUM.0
    );
    match runner.run("node", &["--version"], root) {
        Err(error) => Some(Finding::new(rule, command, format!("{error}; {install}"))),
        Ok(output) => match first_version(&output.stdout) {
            Some(version) if version >= NODE_MINIMUM => None,
            Some(version) => Some(Finding::new(
                rule,
                command,
                format!("Node.js {version} is too old for the AssemblyScript SDK; {install}"),
            )),
            None => Some(Finding::new(
                rule,
                command,
                format!("could not read the version from `{}`", output.combined()),
            )),
        },
    }
}

/// The WebAssembly target of plugins, when `rust-toolchain.toml` pins it.
fn wasm_target_finding<R: ToolRunner>(root: &Path, runner: &R) -> Option<Finding> {
    let rule = "toolchain: wasm target";
    read_targets(root, rule)
        .ok()?
        .iter()
        .any(|target| target == WASM_TARGET)
        .then(|| runner.run("rustup", &["target", "list", "--installed"], root))
        .and_then(|installed| {
            let install = format!("install it with `rustup target add {WASM_TARGET}`");
            match installed {
                Ok(output) if output.stdout.lines().any(|line| line.trim() == WASM_TARGET) => None,
                Ok(_) => Some(format!(
                    "the target `{WASM_TARGET}` that plugins are built for is not installed; \
                     {install}"
                )),
                Err(error) => Some(format!("{error}; {install}")),
            }
        })
        .map(|message| Finding::new(rule, "rustup target list --installed", message))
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

/// `tests`: every test but those that need a release build, instrumented for the `coverage` guardrail, after
/// installing the packages of the AssemblyScript fixtures.
pub(crate) fn tests<R: ToolRunner>(root: &Path, part: Option<Part>, runner: &R) -> Outcome {
    let tools = [&LLVM_COV, &NEXTEST];
    run_tests(root, runner, GuardrailName::Tests, &tools, &TEST_ARGS, part)
}

/// The folder of the AssemblyScript fixtures, when it has a lock file.
fn sdk_fixtures(root: &Path) -> Option<PathBuf> {
    let folder = root.join(SDK_FIXTURES);
    folder.join("package-lock.json").is_file().then_some(folder)
}

/// Runs `npm <args>` in the AssemblyScript fixtures, when there are any: a finding unless it
/// succeeds.
fn npm<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    args: &[&str],
) -> Option<Finding> {
    // Without `?`, so that every instantiation has the same regions.
    sdk_fixtures(root).and_then(|folder| {
        let command = format!("{NPM} {}", args.join(" "));
        match runner.run(NPM, args, &folder) {
            Err(error) => Some(Finding::new(name.as_str(), command, error.to_string())),
            Ok(output) if output.success() => None,
            Ok(output) => Some(Finding::new(
                name.as_str(),
                command,
                failure_message(&output),
            )),
        }
    })
}

/// Installs the packages of the AssemblyScript fixtures, which tests build plugins with: a finding of
/// `name` unless that succeeds.
pub(crate) fn install_fixtures<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
) -> Option<Finding> {
    npm(root, runner, name, &["ci", "--no-audit", "--no-fund"])
}

/// `performance`: the functional and performance tests that need a release build, one at a time. Like `tests`, it first installs the packages of the AssemblyScript fixtures.
pub(crate) fn performance<R: ToolRunner>(root: &Path, part: Option<Part>, runner: &R) -> Outcome {
    run_tests(
        root,
        runner,
        GuardrailName::Performance,
        &[&NEXTEST],
        &PERFORMANCE_ARGS,
        part,
    )
}

/// How `cargo nextest` starts the line of a test that passed.
const PASSED_TEST: &str = "PASS [";
/// How it starts the line of one that took long.
const SLOW_TEST: &str = "SLOW [";

/// Runs tests through `cargo nextest`, after installing the packages of the AssemblyScript
/// fixtures: a pass reports the slowest of them and what they measured, and a failure leaves out the tests that passed.
fn run_tests<R: ToolRunner>(
    root: &Path,
    runner: &R,
    name: GuardrailName,
    tools: &[&CargoTool],
    args: &[&str],
    part: Option<Part>,
) -> Outcome {
    let part = part.map(Part::argument);
    let args: Vec<&str> = args.iter().copied().chain(part.as_deref()).collect();
    if let Some(finding) = install_fixtures(root, runner, name) {
        return Outcome::failed(finding);
    }
    require_all(root, runner, name, tools)
        .map_or_else(|| attempt(root, runner, name, &args), Err)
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

/// The seconds and the name of the test that `line` of `cargo nextest` says has passed. It reads
/// `PASS [   1.234s] (1/2) package::binary test`, the count being absent in some versions, or begins with `SLOW` at the
/// end of a run. A test that still runs has no such time: `SLOW [> 60.000s]`.
fn passed_test(line: &str) -> Option<(f64, &str)> {
    [PASSED_TEST, SLOW_TEST]
        .iter()
        .find_map(|start| line.trim_start().strip_prefix(start))
        .and_then(|line| line.split_once("s] "))
        .and_then(|(seconds, test)| {
            let name = test.split_once(") ").map_or(test, |(_, name)| name);
            seconds.trim().parse().ok().map(|time| (time, name.trim()))
        })
}

/// A pass naming the slowest tests in the output of `cargo nextest`, each once, and what tests printed, if the profile
/// shows that.
fn slowest_tests(output: &str) -> Outcome {
    let mut times: Vec<(f64, &str)> = output.lines().filter_map(passed_test).collect();
    if times.is_empty() {
        return Outcome::Passed;
    }
    times.sort_by(|(a, one), (b, other)| b.total_cmp(a).then_with(|| one.cmp(other)));
    times.dedup();
    let slowest = times
        .iter()
        .take(SLOWEST)
        .map(|(seconds, test)| format!("{seconds:>8.1}s  {test}"));
    let notes = std::iter::once("slowest tests:".to_owned()).chain(slowest);
    let printed = printed_by_tests(output);
    let heading = (!printed.is_empty()).then(|| "measured:".to_owned());
    Outcome::PassedWith(notes.chain(heading).chain(printed).collect())
}

/// The lines that tests that passed printed, each with the name of its test: they stand between the two lines with which
/// the test program begins and says how the test ended.
fn printed_by_tests(output: &str) -> Vec<String> {
    let mut test = "";
    let mut running = false;
    let mut found = Vec::new();
    for line in output.lines() {
        let printed = line.trim();
        if let Some((_, name)) = passed_test(line) {
            test = name;
        } else if printed == "running 1 test" {
            running = true;
        } else if printed.starts_with("test ") && printed.ends_with("... ok") {
            running = false;
        } else if running {
            found.push(format!("  {test}: {printed}"));
        }
    }
    found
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

/// `audit`: known vulnerabilities, of the crates and of the AssemblyScript fixtures' packages.
pub(crate) fn audit<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    let crates = match advisory_outcome(run_with(
        root,
        runner,
        GuardrailName::Audit,
        &AUDIT,
        &["audit"],
    )) {
        Outcome::Failed(findings) => findings.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let packages = npm(
        root,
        runner,
        GuardrailName::Audit,
        &["audit", "--audit-level=low"],
    );
    Outcome::from_findings(crates.into_iter().chain(packages).collect())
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
