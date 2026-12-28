//! Building the benchmark program at a commit and measuring with it
//! (specs/017-performance-benchmarks/research.md R1, R4, R5).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

use serde::Deserialize;

use super::compare::Measurement;
use super::describe::{BenchmarkDescription, instructions, parse_descriptions};
use super::table::count;
use crate::runner::{ToolOutput, ToolRunner};
use crate::tools::failure_message;

/// The program's source, by which a commit is known to have it.
pub(super) const PROGRAM_SOURCE: &str = "crates/whisper/tests/benchmarks/main.rs";

/// The least work a benchmark must do, in instructions: what differs between two runs of a
/// process is then under 1 % of it.
const LEAST_WORK: u64 = 40_000_000;

/// How many benchmarks are counted at a time: as many as a runner of CI has processors. Instructions are the
/// same however busy the machine is; times are not, so those are taken one at a time.
const AT_ONCE: usize = 4;

/// Runs `program` in `dir` and gives its output, or a message with the command and why it failed.
pub(super) fn ran<R: ToolRunner>(
    runner: &R,
    dir: &Path,
    program: &str,
    args: &[&str],
) -> Result<ToolOutput, String> {
    let finished = runner.run(program, args, dir);
    succeeded(program, args, finished)
}

fn succeeded(
    program: &str,
    args: &[&str],
    finished: Result<ToolOutput, crate::ToolError>,
) -> Result<ToolOutput, String> {
    match finished {
        Ok(output) if output.success() => Ok(output),
        Ok(output) => Err(failure_message(&output)),
        Err(error) => Err(error.to_string()),
    }
    .map_err(|message| format!("`{program} {}` failed:\n{message}", args.join(" ")))
}

/// How a commit's program is built.
pub(super) enum Build<'a> {
    /// In the workspace's own target folder, as it is.
    Plain,
    /// In this target folder, from which the workspace's own crates are removed before, as two
    /// checkouts share it and Cargo tells their crates apart by file times only (research R5).
    Shared(&'a Path),
    /// As `Shared`, with the toolchain the checkout itself names, whichever runs this.
    Base(&'a Path),
}

/// A benchmark program built from a checkout.
pub(super) struct Program {
    /// The folder it is run in.
    checkout: PathBuf,
    /// The copy of the program.
    path: String,
    /// The folder of the sites it prepares.
    sites: String,
    /// Its benchmarks.
    pub descriptions: Vec<BenchmarkDescription>,
}

/// Builds the program of `checkout`, copies it to `scratch`, which is made, and asks it for its
/// benchmarks.
pub(super) fn build<R: ToolRunner>(
    runner: &R,
    checkout: &Path,
    how: &Build<'_>,
    scratch: &Path,
) -> Result<Program, String> {
    let (program, before, target): (_, &[&str], _) = match how {
        Build::Plain => ("cargo", &[], None),
        Build::Shared(target) => ("cargo", &[], Some(target)),
        Build::Base(target) => ("env", &["-u", "RUSTUP_TOOLCHAIN", "cargo"], Some(target)),
    };
    let target = target.map(|target| target.display().to_string());
    let target: Vec<&str> = target
        .iter()
        .flat_map(|target| ["--target-dir", target])
        .collect();
    if !target.is_empty() {
        let clean = [before, &["clean", "--release", "--workspace"], &target].concat();
        ran(runner, checkout, program, &clean)?;
    }
    let build = [
        before,
        &["build", "--release", "--locked", "--package", "whisper"],
        &["--test", "benchmarks"],
        &["--message-format", "json-render-diagnostics"],
        &target,
    ]
    .concat();
    let messages = ran(runner, checkout, program, &build)?;
    let path = copied(&messages.stdout, scratch)?;
    let described = ran(runner, checkout, &path, &["--describe"])?;
    parse_descriptions(&described.stdout).map(|descriptions| Program {
        checkout: checkout.to_path_buf(),
        path,
        sites: scratch.join("sites").display().to_string(),
        descriptions,
    })
}

/// One line of Cargo's messages.
#[derive(Deserialize)]
struct Message {
    target: Option<Target>,
    executable: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
}

/// Copies the program that Cargo's `messages` name to `scratch`, and gives its path.
fn copied(messages: &str, scratch: &Path) -> Result<String, String> {
    let built = messages
        .lines()
        .filter_map(|line| serde_json::from_str::<Message>(line).ok())
        .filter(|message| {
            message
                .target
                .as_ref()
                .is_some_and(|target| target.name == "benchmarks")
        })
        .find_map(|message| message.executable)
        .ok_or("Cargo did not name the benchmark program it built")?;
    let extension = std::env::consts::EXE_SUFFIX;
    let copy = scratch.join(format!("benchmarks{extension}"));
    fs::create_dir_all(scratch)
        .and_then(|()| fs::copy(&built, &copy))
        .map(|_| copy.display().to_string())
        .map_err(|error| {
            format!(
                "`{}` could not be copied to `{}`: {error}",
                built.display(),
                copy.display()
            )
        })
}

/// A benchmark's time, as the program gives it.
#[derive(Deserialize)]
struct Time {
    name: String,
    nanoseconds: f64,
}

impl Program {
    /// Makes the sites, which every measurement reads.
    pub(super) fn prepare<R: ToolRunner>(&self, runner: &R) -> Result<(), String> {
        let args = ["--prepare", &self.sites];
        ran(runner, &self.checkout, &self.path, &args).map(drop)
    }

    /// The time of a round of each benchmark of `names`, in nanoseconds.
    pub(super) fn times<R: ToolRunner>(
        &self,
        runner: &R,
        names: &[&str],
    ) -> Result<Vec<(String, f64)>, String> {
        let args = [&["--time", &self.sites][..], names].concat();
        ran(runner, &self.checkout, &self.path, &args)
            .and_then(|printed| timed(&printed.stdout, names))
    }

    /// What each of `chosen` costs.
    pub(super) fn measure<R: ToolRunner>(
        &self,
        runner: &R,
        chosen: &[&BenchmarkDescription],
    ) -> Result<Vec<Measurement>, String> {
        let costs = self.costs(runner, chosen)?;
        let names: Vec<&str> = chosen.iter().map(|one| one.name.as_str()).collect();
        let measured = |(cost, (name, time))| Measurement { name, cost, time };
        self.times(runner, &names)
            .map(|times| costs.into_iter().zip(times).map(measured).collect())
    }

    /// The instructions of a round of each of `chosen`, in their order.
    fn costs<R: ToolRunner>(
        &self,
        runner: &R,
        chosen: &[&BenchmarkDescription],
    ) -> Result<Vec<u64>, String> {
        let next = AtomicUsize::new(0);
        let (sender, results) = mpsc::channel();
        thread::scope(|scope| {
            for _ in 0..AT_ONCE.min(chosen.len()) {
                let (sender, next) = (sender.clone(), &next);
                scope.spawn(move || {
                    let mut place = next.fetch_add(1, Ordering::Relaxed);
                    while let Some(description) = chosen.get(place) {
                        // The receiver is there until all have ended.
                        let _ = sender.send((place, self.cost(runner, description)));
                        place = next.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        drop(sender);
        let by_place: BTreeMap<usize, _> = results.into_iter().collect();
        by_place.into_values().collect()
    }

    /// The instructions of a round of `description`: those of the process with its rounds, less
    /// those without, so that starting and setting up do not count. One after the other, as both may
    /// write to the same folder of a site.
    fn cost<R: ToolRunner>(
        &self,
        runner: &R,
        description: &BenchmarkDescription,
    ) -> Result<u64, String> {
        self.counted(runner, &description.name, 0)
            .and_then(|start| {
                self.counted(runner, &description.name, description.rounds)
                    .map(|whole| whole.saturating_sub(start))
            })
            .and_then(|work| per_round(description, work))
    }

    /// The instructions of the process that does the work of `name` for `rounds`.
    fn counted<R: ToolRunner>(&self, runner: &R, name: &str, rounds: u32) -> Result<u64, String> {
        let rounds = rounds.to_string();
        let args = [
            "--tool=cachegrind",
            "--cache-sim=no",
            "--cachegrind-out-file=/dev/null",
            &self.path,
            "--work",
            &self.sites,
            name,
            &rounds,
        ];
        ran(runner, &self.checkout, "valgrind", &args).and_then(|printed| {
            let printed = printed.combined();
            instructions(&printed)
                .ok_or_else(|| format!("Valgrind did not give a count of instructions:\n{printed}"))
        })
    }
}

/// `work` by round, if it is enough to be measured.
fn per_round(description: &BenchmarkDescription, work: u64) -> Result<u64, String> {
    if work < LEAST_WORK {
        Err(format!(
            "`{}` does {} instructions in {} rounds, and needs at least {} to be measured \
             precisely: give it more rounds",
            description.name,
            count(work),
            description.rounds,
            count(LEAST_WORK)
        ))
    } else {
        Ok(work / u64::from(description.rounds.max(1)))
    }
}

/// The time of each of `names`, from what the program `printed`.
fn timed(printed: &str, names: &[&str]) -> Result<Vec<(String, f64)>, String> {
    let times: Vec<Time> = serde_json::from_str(printed)
        .map_err(|error| format!("the times are not the JSON of the contract: {error}"))?;
    names
        .iter()
        .map(|name| {
            times
                .iter()
                .find(|time| time.name == *name)
                .map(|time| (time.name.clone(), time.nanoseconds))
                .ok_or_else(|| format!("the program gave no time for `{name}`"))
        })
        .collect()
}
