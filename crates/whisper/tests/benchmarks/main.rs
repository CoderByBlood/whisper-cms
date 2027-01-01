//! The benchmarks of `whisper`'s hot paths, as a program that the gate of `cargo xtask check` runs
//! at two commits to compare what they cost
//! (specs/017-performance-benchmarks/contracts/benchmark-program.md). Test runners run each once,
//! as a test that its work gives the right result.
//!
//! To add a benchmark, write its function in the file of its group and add it to that file's
//! `BENCHMARKS`. A new group is a new file, named in [`benchmarks`].

mod contract;
mod extensions;
mod ingestion;
mod plugins;
mod policy;
mod proposals;
mod rendering;
mod resolution;
mod search;
mod serving;
mod sites;
mod templates;
mod themes;
mod unused;

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use application::telemetry::{Counter, Gauge, Histogram, Label, Metrics};
use domain::certificate::CertificateFacts;

use sites::Which;

/// A named piece of work whose cost is measured.
#[derive(Clone, Copy)]
struct Benchmark {
    /// `group/name`, in lowercase letters, digits, and `-`.
    name: &'static str,
    /// How often the work is done when it is measured: enough for 40 million instructions
    /// (research R1).
    rounds: u32,
    /// The rise accepted in percent, at most 10, and why it is not the usual 5.
    tolerance: Option<(f64, &'static str)>,
    /// The most it may cost, as a number of times what another benchmark costs, and that
    /// benchmark's name: a bound that holds whatever the base costs.
    at_most: Option<(f64, &'static str)>,
    /// The site it reads.
    site: Option<Which>,
    /// Sets up from the prepared folder, then does the work that many times through [`timed`],
    /// and gives the time the rounds took.
    work: fn(&Path, u32) -> Result<Duration, String>,
}

/// Every benchmark, by group.
fn benchmarks() -> Vec<Benchmark> {
    [
        ingestion::BENCHMARKS,
        resolution::BENCHMARKS,
        rendering::BENCHMARKS,
        serving::BENCHMARKS,
        policy::BENCHMARKS,
        extensions::BENCHMARKS,
        templates::BENCHMARKS,
        themes::BENCHMARKS,
        proposals::BENCHMARKS,
        plugins::BENCHMARKS,
        search::BENCHMARKS,
        unused::BENCHMARKS,
    ]
    .concat()
}

/// Does `round` for each round from 0 to `rounds`, and gives the time they took. Each checks its
/// result, so that work skipped by mistake is a failure and not a gain (FR-002).
fn timed(rounds: u32, round: impl Fn(u32) -> Result<(), String>) -> Result<Duration, String> {
    let started = Instant::now();
    (0..rounds).try_for_each(round).map(|()| started.elapsed())
}

/// `Ok` when `right`, and otherwise `found`, which a benchmark did not expect.
fn expect(right: bool, found: impl std::fmt::Debug) -> Result<(), String> {
    if right {
        Ok(())
    } else {
        Err(format!("gave a wrong result: {found:?}"))
    }
}

/// An error as text.
fn text(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

/// Metrics that keep nothing, so that their recording is all that is measured.
struct Discarded;

impl Metrics for Discarded {
    fn add(&self, _: &Counter, _: u64, _: &[Label]) {}
    fn record(&self, _: &Histogram, _: f64, _: &[Label]) {}
    fn set(&self, _: &Gauge, _: f64, _: &[Label]) {}
    fn set_certificate(&self, _: &Gauge, _: f64, _: &CertificateFacts) {}
}

/// Why the program ends without success.
enum Failure {
    /// A benchmark failed.
    Failed(String),
    /// The arguments are wrong.
    Usage(String),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (status, message) = match run(&args) {
        Ok(output) => {
            print!("{output}");
            return ExitCode::SUCCESS;
        }
        Err(Failure::Failed(message)) => (1, message),
        Err(Failure::Usage(message)) => (2, message),
    };
    eprintln!("error: {message}");
    ExitCode::from(status)
}

/// Does what `args` ask and gives what to print.
fn run(args: &[&str]) -> Result<String, Failure> {
    match args {
        ["--describe"] => Ok(describe()),
        ["--prepare", folder] => [Which::Plain, Which::Full, Which::Searched]
            .iter()
            .try_for_each(|site| site.prepare(Path::new(folder)))
            .map(|()| String::new())
            .map_err(Failure::Failed),
        ["--work", folder, name, rounds] => {
            let benchmark = named(name)?;
            let rounds = rounds
                .parse()
                .map_err(|_| Failure::Usage(format!("`{rounds}` is not a number of rounds")))?;
            work(&benchmark, Path::new(folder), rounds).map(|_| String::new())
        }
        ["--time", folder, names @ ..] => time(Path::new(folder), names),
        _ => tests(args),
    }
}

/// The benchmark `name`.
fn named(name: &str) -> Result<Benchmark, Failure> {
    benchmarks()
        .into_iter()
        .find(|benchmark| benchmark.name == name)
        .ok_or_else(|| Failure::Usage(format!("there is no benchmark `{name}`")))
}

/// Does the work of `benchmark`, naming it in the error.
fn work(benchmark: &Benchmark, folder: &Path, rounds: u32) -> Result<Duration, Failure> {
    (benchmark.work)(folder, rounds)
        .map_err(|error| Failure::Failed(format!("{}: {error}", benchmark.name)))
}

/// Every benchmark, for the gate.
fn describe() -> String {
    let described = benchmarks().into_iter().map(|benchmark| {
        let mut described =
            serde_json::json!({ "name": benchmark.name, "rounds": benchmark.rounds });
        if let (Some((percent, reason)), Some(object)) =
            (benchmark.tolerance, described.as_object_mut())
        {
            let tolerance = serde_json::json!({ "percent": percent, "reason": reason });
            object.insert("tolerance".to_owned(), tolerance);
        }
        if let (Some((times, of)), Some(object)) = (benchmark.at_most, described.as_object_mut()) {
            let bound = serde_json::json!({ "times": times, "of": of });
            object.insert("at_most".to_owned(), bound);
        }
        described
    });
    format!("{}\n", serde_json::Value::from_iter(described))
}

/// The time of a round of each benchmark of `names`, or of all: the median of five runs.
fn time(folder: &Path, names: &[&str]) -> Result<String, Failure> {
    let chosen = if names.is_empty() {
        benchmarks()
    } else {
        names
            .iter()
            .map(|name| named(name))
            .collect::<Result<_, _>>()?
    };
    let times = chosen
        .iter()
        .map(|benchmark| {
            let mut runs = (0..5)
                .map(|_| work(benchmark, folder, benchmark.rounds))
                .collect::<Result<Vec<_>, _>>()?;
            runs.sort();
            let median = runs.get(2).copied().unwrap_or_default();
            let nanoseconds = median.as_secs_f64() * 1e9 / f64::from(benchmark.rounds);
            Ok(serde_json::json!({ "name": benchmark.name, "nanoseconds": nanoseconds }))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(format!("{}\n", serde_json::Value::from(times)))
}

/// Answers a test runner: lists the benchmarks and the tests of the contract, or runs those its
/// filters name, a benchmark for one round.
fn tests(args: &[&str]) -> Result<String, Failure> {
    const KNOWN: [&str; 6] = [
        "--list",
        "--format",
        "terse",
        "--ignored",
        "--exact",
        "--nocapture",
    ];
    if let Some(unknown) = args
        .iter()
        .find(|arg| arg.starts_with('-') && !KNOWN.contains(arg))
    {
        return Err(Failure::Usage(format!(
            "`{unknown}` is unknown or lacks its values; see \
             specs/017-performance-benchmarks/contracts/benchmark-program.md"
        )));
    }
    let given = |option| args.contains(&option);
    let filters: Vec<&str> = args
        .iter()
        .copied()
        .filter(|arg| !KNOWN.contains(arg))
        .collect();
    let runs = |name: &str| {
        !given("--ignored")
            && (filters.is_empty()
                || filters.iter().any(|filter| {
                    if given("--exact") {
                        name == *filter
                    } else {
                        name.contains(filter)
                    }
                }))
    };
    let done = if given("--list") { ": test" } else { " ... ok" };
    let measured = benchmarks()
        .into_iter()
        .filter(|benchmark| runs(benchmark.name))
        .map(|benchmark| {
            if !given("--list") {
                once(&benchmark)?;
            }
            Ok(format!("{}{done}\n", benchmark.name))
        });
    let contract = contract::TESTS
        .iter()
        .filter(|(name, _)| runs(name))
        .map(|(name, test)| {
            if !given("--list") {
                test();
            }
            Ok(format!("{name}{done}\n"))
        });
    measured.chain(contract).collect()
}

/// Runs `benchmark` for one round, in a folder of its own.
fn once(benchmark: &Benchmark) -> Result<(), Failure> {
    let folder = tempfile::tempdir().map_err(|error| Failure::Failed(error.to_string()))?;
    benchmark
        .site
        .map_or(Ok(()), |site| site.prepare(folder.path()))
        .map_err(Failure::Failed)?;
    work(benchmark, folder.path(), 1).map(drop)
}
