//! The performance benchmarks' gate: the guardrail `benchmarks`, and `cargo xtask benchmarks`
//! (specs/017-performance-benchmarks/contracts/xtask-cli.md).
//!
//! A benchmark's cost is the number of instructions it takes, which Valgrind counts and nothing
//! else on the machine changes. The change and the commit it started from are measured in the same
//! run, so no numbers are kept.

mod compare;
mod describe;
mod explain;
mod measure;
mod table;

use std::fs;
use std::io;
use std::path::Path;

use crate::report::{Finding, Outcome};
use crate::runner::ToolRunner;
use crate::tools::{Version, first_version};

pub use compare::{Comparison, Measurement, Verdict, compare};
pub use describe::{BenchmarkDescription, Bound, Tolerance, instructions, parse_descriptions};
pub use explain::{Allowance, Explanation, new_explanations, parse_explanations};

use compare::EXPLANATIONS_FILE;
use measure::{Build, PROGRAM_SOURCE, Program, build, ran};
use table::{Align, aligned, nanoseconds};

/// The oldest Valgrind the count is tried with.
const VALGRIND: Version = Version(3, 22, 0);

/// Why a comparison is refused where it cannot be made.
const LINUX_ONLY: &str = "instructions are counted with Valgrind, on Linux only; run it in a Linux \
                          container or see the check `benchmarks (linux)`";

/// Why `cargo xtask benchmarks` did not succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BenchmarksError {
    /// The arguments are wrong: exit status 2.
    Usage(String),
    /// A benchmark fails the comparison, or something could not be run: exit status 1.
    Failed(String),
}

/// The guardrail `benchmarks` on the operating system `os`: compares the working tree of the
/// repository at `root` with the commit where it left `main`. Not applicable except on Linux.
pub fn benchmarks_guardrail<R: ToolRunner>(root: &Path, os: &str, runner: &R) -> Outcome {
    if os == "linux" {
        outcome(compared(root, None, &[], runner))
    } else {
        Outcome::NotApplicable(LINUX_ONLY.to_owned())
    }
}

fn outcome(compared: Result<Comparison, BenchmarksError>) -> Outcome {
    match compared {
        Ok(comparison) if comparison.passed() => {
            Outcome::PassedWith(comparison.render().lines().map(str::to_owned).collect())
        }
        Ok(comparison) => Outcome::failed(Finding::new(
            "benchmarks: unexplained regression or broken bound",
            "cargo xtask benchmarks",
            comparison.render(),
        )),
        Err(BenchmarksError::Usage(message) | BenchmarksError::Failed(message)) => {
            Outcome::failed(Finding::new(
                "benchmarks: cannot be measured",
                "cargo xtask benchmarks",
                message,
            ))
        }
    }
}

/// `cargo xtask benchmarks`: the time of the benchmarks of `names`, each a benchmark or a group,
/// or of all without one; with `base`, a commit, the comparison of the guardrail with it, on
/// Linux only.
///
/// # Errors
///
/// [`BenchmarksError::Usage`] for a name that is neither and a `root` that is no folder;
/// [`BenchmarksError::Failed`] when the comparison fails or cannot be made.
pub fn benchmarks_command<R: ToolRunner>(
    root: &Path,
    base: Option<&str>,
    names: &[String],
    os: &str,
    runner: &R,
) -> Result<String, BenchmarksError> {
    if !root.is_dir() {
        return Err(BenchmarksError::Usage(format!(
            "the workspace `{}` is not a directory",
            root.display()
        )));
    }
    match base {
        None => in_scratch(root, |scratch| times(root, names, scratch, runner)),
        Some(_) if os != "linux" => Err(BenchmarksError::Failed(LINUX_ONLY.to_owned())),
        Some(_) => compared(root, base, names, runner).and_then(|comparison| passed(&comparison)),
    }
}

fn passed(comparison: &Comparison) -> Result<String, BenchmarksError> {
    if comparison.passed() {
        Ok(comparison.render())
    } else {
        Err(BenchmarksError::Failed(comparison.render()))
    }
}

/// Runs `work` with a folder for what it builds, outside the repository so that Cargo reads no
/// configuration of one checkout for another, and removes it.
fn in_scratch<T>(root: &Path, work: impl FnOnce(&Path) -> T) -> T {
    let repository = root.file_name().unwrap_or_default().to_string_lossy();
    let name = format!("whisper-benchmarks-{}-{repository}", std::process::id());
    let scratch = std::env::temp_dir().join(name);
    let result = work(&scratch);
    // What is left is in the system's temporary folder, so it does no harm.
    let _: io::Result<()> = fs::remove_dir_all(&scratch);
    result
}

/// The time of each benchmark of `names`.
fn times<R: ToolRunner>(
    root: &Path,
    names: &[String],
    scratch: &Path,
    runner: &R,
) -> Result<String, BenchmarksError> {
    let program = build(runner, root, &Build::Plain, &scratch.join("now"))
        .map_err(BenchmarksError::Failed)?;
    known(names, &[&program])?;
    let chosen = chosen(&program, names);
    let chosen: Vec<&str> = chosen.iter().map(|one| one.name.as_str()).collect();
    program
        .prepare(runner)
        .and_then(|()| program.times(runner, &chosen))
        .map(|times| {
            aligned(
                &[("benchmark", Align::Left), ("time", Align::Right)],
                times
                    .into_iter()
                    .map(|(name, time)| vec![name, nanoseconds(time)])
                    .collect(),
            )
        })
        .map_err(BenchmarksError::Failed)
}

/// Whether `asked` names `benchmark` or its group.
fn names(asked: &str, benchmark: &str) -> bool {
    benchmark
        .strip_prefix(asked)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The benchmarks of `program` that are asked for: all without a name.
fn chosen<'a>(program: &'a Program, asked: &[String]) -> Vec<&'a BenchmarkDescription> {
    program
        .descriptions
        .iter()
        .filter(|one| asked.is_empty() || asked.iter().any(|name| names(name, &one.name)))
        .collect()
}

/// A usage error for a name that no benchmark of `programs` has.
fn known(asked: &[String], programs: &[&Program]) -> Result<(), BenchmarksError> {
    let all: Vec<&str> = programs
        .iter()
        .flat_map(|program| &program.descriptions)
        .map(|one| one.name.as_str())
        .collect();
    asked
        .iter()
        .find(|name| !all.iter().any(|one| names(name, one)))
        .map_or(Ok(()), |name| {
            Err(BenchmarksError::Usage(format!(
                "`{name}` is neither a benchmark nor a group; there are:\n  {}",
                all.join("\n  ")
            )))
        })
}

/// What the change is compared with.
struct Base {
    /// The commit, or `None` when the change is that very commit.
    commit: Option<String>,
    /// Whether the commit has the benchmark program.
    program: bool,
    /// The explanations the change adds to the commit's.
    added: Vec<Explanation>,
}

/// Compares the benchmarks of `asked` with `base`, or with the commit where the working tree left
/// `main`. Finds what is wrong with the tools and files before anything is built.
fn compared<R: ToolRunner>(
    root: &Path,
    base: Option<&str>,
    asked: &[String],
    runner: &R,
) -> Result<Comparison, BenchmarksError> {
    let base = valgrind(runner.run("valgrind", &["--version"], root))
        .and_then(|()| explanations(root))
        .and_then(|explanations| found(root, base, &explanations, runner))
        .map_err(BenchmarksError::Failed)?;
    in_scratch(root, |scratch| {
        let target = root.join("target").join("benchmarks");
        let now = build(runner, root, &Build::Shared(&target), &scratch.join("now"))
            .map_err(BenchmarksError::Failed)?;
        let measured = now
            .prepare(runner)
            .and_then(|()| now.measure(runner, &chosen(&now, asked)))
            .map_err(BenchmarksError::Failed)?;
        let commit = base.commit.as_deref();
        let old = match commit.filter(|_| base.program) {
            Some(commit) => Some(at_base(root, commit, &target, asked, scratch, runner)?),
            None => None,
        };
        let (old, before) = old.unzip();
        let programs: Vec<&Program> = std::iter::once(&now).chain(&old).collect();
        known(asked, &programs)?;
        let added: Vec<Explanation> = base
            .added
            .into_iter()
            .filter(|entry| {
                asked.is_empty() || asked.iter().any(|name| names(name, &entry.benchmark))
            })
            .collect();
        compare(
            commit,
            &before.unwrap_or_default(),
            &measured,
            &now.descriptions,
            &added,
        )
        .map_err(|errors| BenchmarksError::Failed(errors.join("\n")))
    })
}

/// Whether Valgrind is there, from its answer to `--version`.
fn valgrind(answer: Result<crate::ToolOutput, crate::ToolError>) -> Result<(), String> {
    let problem = match answer {
        Err(error) => error.to_string(),
        Ok(output) => {
            let printed = output.combined();
            match first_version(&printed.replace('-', " ")) {
                Some(version) if version >= VALGRIND => return Ok(()),
                _ => format!("`valgrind --version` says `{printed}`"),
            }
        }
    };
    Err(format!(
        "counting instructions needs Valgrind {VALGRIND} or later: {problem}\n\
         Install it with `sudo apt-get install valgrind` or your system's package manager."
    ))
}

/// The explanations in the working tree; none without the file.
fn explanations(root: &Path) -> Result<Vec<Explanation>, String> {
    let text = fs::read_to_string(root.join(EXPLANATIONS_FILE)).unwrap_or_default();
    parse_explanations(&text).map_err(|message| format!("{EXPLANATIONS_FILE} {message}"))
}

/// Finds the base, whether it has the program, and which of `explanations` it does not hold.
fn found<R: ToolRunner>(
    root: &Path,
    base: Option<&str>,
    explanations: &[Explanation],
    runner: &R,
) -> Result<Base, String> {
    let git = |args: &[&str]| ran(runner, root, "git", args).map(|output| output.stdout);
    let id = |revision: &str| {
        git(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{revision}^{{commit}}"),
        ])
        .map(|printed| printed.trim().to_owned())
    };
    let commit = match base {
        Some(revision) => id(revision)?,
        None => git(&["merge-base", "HEAD", "origin/main"])
            .or_else(|_| git(&["merge-base", "HEAD", "main"]))
            .map(|printed| printed.trim().to_owned())
            .map_err(|error| {
                format!(
                    "the commit where this branch left `main` is not found; fetch it with \
                     `git fetch origin main`, or the whole history in a shallow clone\n{error}"
                )
            })?,
    };
    if id("HEAD")? == commit && git(&["status", "--porcelain"])?.is_empty() {
        return Ok(Base {
            commit: None,
            program: false,
            added: Vec::new(),
        });
    }
    let files = [EXPLANATIONS_FILE, PROGRAM_SOURCE];
    let tree = ["ls-tree", "-r", "--name-only", &commit, "--"];
    let present = git(&[&tree[..], &files].concat())?;
    let has = |file: &str| present.lines().any(|line| line == file);
    let before = if has(EXPLANATIONS_FILE) {
        git(&["show", &format!("{commit}:{EXPLANATIONS_FILE}")])?
    } else {
        String::new()
    };
    // Entries of the base that cannot be read explain nothing, then or now.
    let before = parse_explanations(&before).unwrap_or_default();
    Ok(Base {
        program: has(PROGRAM_SOURCE),
        commit: Some(commit),
        added: new_explanations(explanations, &before),
    })
}

/// The program of `commit` and its measurements, from a checkout that is removed afterwards.
fn at_base<R: ToolRunner>(
    root: &Path,
    commit: &str,
    target: &Path,
    asked: &[String],
    scratch: &Path,
    runner: &R,
) -> Result<(Program, Vec<Measurement>), BenchmarksError> {
    let checkout = scratch.join("checkout");
    let path = checkout.display().to_string();
    let add = ["worktree", "add", "--quiet", "--detach", &path, commit];
    // What a run that was stopped left behind.
    ran(runner, root, "git", &["worktree", "prune"]).map_err(BenchmarksError::Failed)?;
    let measured = ran(runner, root, "git", &add)
        .and_then(|_| {
            build(
                runner,
                &checkout,
                &Build::Base(target),
                &scratch.join("old"),
            )
        })
        .and_then(|program| {
            program
                .prepare(runner)
                .and_then(|()| program.measure(runner, &chosen(&program, asked)))
                .map(|measured| (program, measured))
        });
    // If this fails, the next run prunes what is left.
    let _ = runner.run("git", &["worktree", "remove", "--force", &path], root);
    measured.map_err(BenchmarksError::Failed)
}
