//! Mutation testing: which files a week tests, one machine's part of them, and what the parts found
//! (specs/002-ci-pipeline/research.md R7).

use std::fmt;
use std::fs;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::part::Part;
use crate::report::{Finding, GuardrailName};
use crate::runner::ToolRunner;
use crate::tools::{failure_message, install_fixtures};
use crate::workspace::read_workspace;

/// What is left out, by the start of its path, each for its reason:
/// - `testkit` helps the tests, and is no part of the product;
/// - a mutant of `whisper` takes minutes, as its tests start servers and compile plugins;
/// - the SDK's `wasm` module is compiled for WebAssembly alone, so no test of a mutant would see it.
const LEFT_OUT: [&str; 3] = [
    "crates/testkit/",
    "crates/whisper/",
    "crates/sdk/src/wasm.rs",
];

/// Where the parts leave their results, for `cargo xtask scheduled mutants`.
const RESULTS: &str = "mutants.out.parts";

/// Where mutants are built, relative to the workspace: beside what other commands build, which their flags
/// would have built anew each time.
const TARGET: &str = "target/mutants";

/// Mutants are built without line tables: nobody reads a backtrace of one, and a fifth of the disk that all takes is
/// theirs. GitHub's machines have little.
const NO_LINES: &str = "--config=profile.dev.debug=false";

/// The exit statuses of `cargo mutants` that are results: every mutant caught, some missed, some timed out.
const RESULT_STATUSES: [i32; 3] = [0, 2, 3];

/// A quarter of the source files, which one week's run tests: every file is in exactly one of four.
///
/// ```
/// use xtask::Quarter;
///
/// let quarter: Quarter = "2".parse().unwrap();
/// assert_eq!(quarter.to_string(), "2");
/// assert!("5".parse::<Quarter>().is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quarter(u32);

impl Quarter {
    /// How many there are.
    const COUNT: u32 = 4;

    /// The quarter of the file at `path`, relative to the workspace. Its path alone decides (by its FNV-1a
    /// hash), so that it stays there when other files come and go.
    #[must_use]
    pub fn of(path: &str) -> Self {
        let hash = path.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        Self(hash % Self::COUNT + 1)
    }
}

impl fmt::Display for Quarter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Quarter {
    type Err = String;

    /// Reads `1` to `4`.
    fn from_str(text: &str) -> Result<Self, String> {
        text.parse()
            .ok()
            .filter(|number| (1..=Self::COUNT).contains(number))
            .map(Self)
            .ok_or_else(|| format!("`{text}` is not a quarter; write a number from 1 to 4"))
    }
}

/// The source files whose mutants `quarter` tests, in the order of their paths.
///
/// # Errors
///
/// A message when the workspace cannot be read, or has no file in the quarter.
pub fn mutated_files(root: &Path, quarter: Quarter) -> Result<Vec<String>, String> {
    let read = read_workspace(root).map_err(|findings| {
        findings
            .iter()
            .map(|finding| format!("{}: {}", finding.location, finding.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let mut files: Vec<String> = read
        .sources
        .into_iter()
        .filter(|file| {
            file.path_in_crate()
                .is_some_and(|path| path.starts_with("src/"))
        })
        .map(|file| file.path)
        .filter(|path| !LEFT_OUT.iter().any(|left_out| path.starts_with(left_out)))
        .filter(|path| Quarter::of(path) == quarter)
        .collect();
    files.sort();
    if files.is_empty() {
        // Without a file, `cargo mutants` would test them all.
        Err(format!("quarter {quarter} has no source files"))
    } else {
        Ok(files)
    }
}

/// The folder of one part's results.
fn part_folder(root: &Path, quarter: Quarter, part: Part) -> PathBuf {
    root.join(RESULTS)
        .join(format!("quarter-{quarter}"))
        .join(format!("part-{}", part.to_string().replace('/', "-of-")))
}

/// `cargo xtask mutants`: tests the mutants of one part of `quarter`, and leaves the results where
/// `cargo xtask scheduled mutants` reads them. Mutants that no test caught are results, not errors.
///
/// # Errors
///
/// A message when the files cannot be read, or `cargo mutants` cannot be run or fails, such as when the
/// tests of the unchanged code do.
pub fn mutants_command<R: ToolRunner>(
    root: &Path,
    quarter: Quarter,
    part: Part,
    runner: &R,
) -> Result<String, String> {
    let files = mutated_files(root, quarter)?;
    let folder = part_folder(root, quarter, part);
    fs::create_dir_all(&folder)
        .map_err(|error| format!("{} could not be made: {error}", folder.display()))?;
    let folder = folder.to_string_lossy();
    let shard = part.shard();
    let target = format!("--target-dir={}", root.join(TARGET).display());
    // The tests are those of the guardrail `tests`, and need what it installs. The copy that `cargo mutants`
    // tests has it too.
    if let Some(finding) = install_fixtures(root, runner, GuardrailName::Tests) {
        return Err(format!(
            "`{}` failed:\n{}",
            finding.location, finding.message
        ));
    }
    // Some of the SDK's tests run `whisper`, which `cargo mutants` does not build, as it changes nothing in it.
    let whisper = [
        "build",
        "--package=whisper",
        &target,
        NO_LINES,
        "--config=build.rustflags=['--cap-lints=warn']",
    ];
    let built = runner
        .run("cargo", &whisper, root)
        .map_err(|error| error.to_string())?;
    if !built.success() {
        return Err(format!(
            "`cargo build --package whisper` failed:\n{}",
            failure_message(&built)
        ));
    }
    let target = format!("--cargo-arg={target}");
    let no_lines = format!("--cargo-arg={NO_LINES}");
    let args: Vec<&str> = [
        "mutants",
        "--workspace",
        // As the guardrail `tests` runs them: each test in a process of its own, and none that needs a release build.
        "--test-tool=nextest",
        // The first test that fails has caught the mutant.
        "--cargo-test-arg=--fail-fast",
        // Otherwise the lints refuse many mutants, such as those that no longer use a parameter, and no
        // test is asked about them.
        "--cap-lints=true",
        // Some of this crate's tests ask Git which files there are.
        "--copy-vcs=true",
        &target,
        &no_lines,
        "--minimum-test-timeout=60",
        // The compiler works out constants, and a mutant can make that endless. Others are built within minutes.
        "--build-timeout=600",
        // Neighbors take about as long as each other, so the parts do too.
        "--sharding=round-robin",
        "--colors=never",
        "--shard",
        &shard,
        "--output",
        &folder,
    ]
    .into_iter()
    .chain(files.iter().flat_map(|file| ["--file", file.as_str()]))
    .collect();
    let output = runner
        .run("cargo", &args, root)
        .map_err(|error| error.to_string())?;
    if RESULT_STATUSES.contains(&output.status) {
        Ok(output.stdout)
    } else {
        Err(format!(
            "`cargo mutants` failed:\n{}",
            failure_message(&output)
        ))
    }
}

/// What all `parts` parts of `quarter` found.
///
/// # Errors
///
/// A message when a part's results are missing: what it would have found is not known then.
pub(crate) fn quarter_findings(
    root: &Path,
    quarter: Quarter,
    parts: NonZeroU16,
) -> Result<Vec<Finding>, String> {
    let read = |folder: &Path, name: &str| {
        let path = folder.join("mutants.out").join(name);
        fs::read_to_string(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))
    };
    let mut findings = Part::all(parts)
        .map(|part| {
            let folder = part_folder(root, quarter, part);
            let missed = read(&folder, "missed.txt")?;
            read(&folder, "timeout.txt").map(|timed_out| mutant_findings(&missed, &timed_out))
        })
        .collect::<Result<Vec<_>, String>>()?
        .concat();
    findings.sort_by_cached_key(place);
    Ok(findings)
}

/// Where a mutant is, to sort by: its file, line, and column.
fn place(finding: &Finding) -> (String, Vec<u32>) {
    let mut parts = finding.location.split(':');
    let file = parts.next().unwrap_or_default().to_owned();
    (file, parts.filter_map(|part| part.parse().ok()).collect())
}

/// One finding per line of `cargo mutants`' `missed.txt` and `timeout.txt`, such as
/// `crates/x/src/lib.rs:3:5: replace f -> bool with true`.
#[must_use]
pub fn mutant_findings(missed: &str, timed_out: &str) -> Vec<Finding> {
    let parse = |rule: &'static str, text: &str| -> Vec<Finding> {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let (location, change) = line.split_once(": ").unwrap_or((line, ""));
                Finding::new(rule, location, change)
            })
            .collect()
    };
    parse("mutants: missed", missed)
        .into_iter()
        .chain(parse("mutants: timeout", timed_out))
        .collect()
}
