//! Comparing what benchmarks cost at two commits, and the report of it
//! (specs/017-performance-benchmarks/data-model.md *Verdict*, contracts/xtask-cli.md).

use std::collections::{BTreeMap, BTreeSet};

use super::describe::BenchmarkDescription;
use super::explain::{Allowance, Explanation};
use super::table::{Align, aligned, count, nanoseconds};

/// The file that explains regressions, relative to the workspace root.
pub(super) const EXPLANATIONS_FILE: &str = "benchmark-explanations.toml";

/// A fall of at least this many percent is reported as such.
const FASTER: f64 = 1.0;

/// What the suggested explanation allows over the rise at least, in percent, so that it also fits
/// the next run.
const MARGIN: f64 = 0.5;

/// What a benchmark costs at one commit.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// The benchmark.
    pub name: String,
    /// Instructions per round.
    pub cost: u64,
    /// Nanoseconds per round, for the reader only: no verdict depends on it.
    pub time: f64,
}

/// What a comparison says of a benchmark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It costs about the same; a rise is within its tolerance.
    Unchanged,
    /// It costs at least 1 % less.
    Faster,
    /// It costs more than its tolerance and any explanation allow. Fails.
    Slower,
    /// It costs more than its tolerance, and an explanation allows that.
    Explained {
        /// The explanation's reason.
        reason: String,
    },
    /// The base does not have it.
    New,
    /// Only the base has it. Fails without a reason.
    Removed {
        /// The explanation's reason, if there is one.
        reason: Option<String>,
    },
}

impl Verdict {
    const fn passes(&self) -> bool {
        !matches!(self, Self::Slower | Self::Removed { reason: None })
    }

    fn text(&self) -> String {
        match self {
            Self::Unchanged => "unchanged".to_owned(),
            Self::Faster => "faster".to_owned(),
            Self::Slower => "slower".to_owned(),
            Self::Explained { reason } => format!("explained: {reason}"),
            Self::New => "new".to_owned(),
            Self::Removed { reason: None } => "removed".to_owned(),
            Self::Removed {
                reason: Some(reason),
            } => format!("removed: {reason}"),
        }
    }
}

/// A benchmark at both commits.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    name: String,
    base: Option<Measurement>,
    now: Option<Measurement>,
    /// The rise accepted: the tolerance, or what an explanation allows if that is more.
    accepted: f64,
    verdict: Verdict,
}

impl Row {
    /// The rise in percent, if the benchmark is at both commits.
    fn rise(&self) -> Option<f64> {
        self.base
            .as_ref()
            .zip(self.now.as_ref())
            .map(|(base, now)| rise(base.cost, now.cost))
    }
}

/// How much more `now` is than `base`, in percent; negative when it is less.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of instructions are far below 2^53, where every integer is exact"
)]
fn rise(base: u64, now: u64) -> f64 {
    let (base, now) = (base as f64, now as f64);
    (now - base) * 100.0 / base
}

/// How many times `of` `cost` is.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of instructions are far below 2^53, where every integer is exact"
)]
fn times(cost: u64, of: u64) -> f64 {
    cost as f64 / of as f64
}

/// A benchmark that has a bound, and what it costs now as a number of times what the other one
/// costs.
#[derive(Clone, Debug, PartialEq)]
struct Bounded {
    name: String,
    of: String,
    /// The most it may be.
    times: f64,
    /// What it is.
    found: f64,
}

impl Bounded {
    fn holds(&self) -> bool {
        self.found <= self.times
    }

    fn text(&self) -> String {
        let Self {
            name,
            of,
            times,
            found,
        } = self;
        format!("{name} costs {found:.2} times {of}; at most {times} is allowed\n")
    }
}

/// The benchmarks of a change beside those of its base.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The base, or `None` when there is nothing to compare with.
    commit: Option<String>,
    /// In order of name.
    rows: Vec<Row>,
    /// The benchmarks with an explanation they do not need.
    unneeded: Vec<String>,
    /// The bounds of the benchmarks measured with the one they name, in the order described.
    bounds: Vec<Bounded>,
}

/// Compares the measurements `now` with those at `base`, the commit `commit`, where
/// `descriptions` are those of the change and `explanations` the ones it adds. Without a
/// `commit`, `base` is empty and the comparison only holds the costs. Each bound is checked against
/// the costs now, when both benchmarks were measured.
///
/// # Errors
///
/// A message for each explanation that does not fit: a benchmark explained twice, a rise of one
/// the change does not have, and the removal of one it has, or that the base does not.
pub fn compare(
    commit: Option<&str>,
    base: &[Measurement],
    now: &[Measurement],
    descriptions: &[BenchmarkDescription],
    explanations: &[Explanation],
) -> Result<Comparison, Vec<String>> {
    let by_name = |measured: &[Measurement]| -> BTreeMap<String, Measurement> {
        measured
            .iter()
            .map(|one| (one.name.clone(), one.clone()))
            .collect()
    };
    let (base, now) = (by_name(base), by_name(now));
    let misfits = misfits(&base, &now, explanations);
    if !misfits.is_empty() {
        return Err(misfits);
    }
    let names: BTreeSet<&String> = base.keys().chain(now.keys()).collect();
    let rows: Vec<Row> = names
        .into_iter()
        .map(|name| {
            let tolerance = descriptions
                .iter()
                .find(|description| description.name == *name)
                .map_or(0.0, BenchmarkDescription::percent);
            let explanation = explanations.iter().find(|entry| entry.benchmark == *name);
            row(base.get(name), now.get(name), name, tolerance, explanation)
        })
        .collect();
    let unneeded = rows
        .iter()
        .filter(|row| {
            matches!(
                row.verdict,
                Verdict::Unchanged | Verdict::Faster | Verdict::New
            )
        })
        .filter(|row| explanations.iter().any(|entry| entry.benchmark == row.name))
        .map(|row| row.name.clone())
        .collect();
    let bounds: Vec<Bounded> = descriptions
        .iter()
        .filter_map(|description| {
            let bound = description.at_most.as_ref()?;
            let (cost, of) = now.get(&description.name).zip(now.get(&bound.of))?;
            Some(Bounded {
                name: description.name.clone(),
                of: bound.of.clone(),
                times: bound.times,
                found: times(cost.cost, of.cost),
            })
        })
        .collect();
    Ok(Comparison {
        commit: commit.map(short),
        rows,
        unneeded,
        bounds,
    })
}

/// The first 12 characters of a commit's id, as reports show it.
fn short(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// What is wrong with each explanation that does not fit the benchmarks.
fn misfits(
    base: &BTreeMap<String, Measurement>,
    now: &BTreeMap<String, Measurement>,
    explanations: &[Explanation],
) -> Vec<String> {
    let mut named = BTreeSet::new();
    explanations
        .iter()
        .filter_map(|entry| {
            let name = &entry.benchmark;
            let first = named.insert(name);
            let problem = match (
                &entry.allowance,
                base.contains_key(name),
                now.contains_key(name),
            ) {
                _ if !first => "has two new entries; keep one",
                (Allowance::Rise(_), _, true) | (Allowance::Removal, true, false) => return None,
                (Allowance::Rise(_), _, false) => "is not a benchmark",
                (Allowance::Removal, _, true) => "is not removed",
                (Allowance::Removal, false, false) => "was not a benchmark of the base either",
            };
            Some(format!("{EXPLANATIONS_FILE}: `{name}` {problem}"))
        })
        .collect()
}

/// The row of the benchmark `name`, with what `explanation`, if there is one, allows.
fn row(
    base: Option<&Measurement>,
    now: Option<&Measurement>,
    name: &str,
    tolerance: f64,
    explanation: Option<&Explanation>,
) -> Row {
    let reason = explanation.map(|entry| entry.reason.clone());
    let allowed = explanation.map_or(0.0, |entry| match entry.allowance {
        Allowance::Rise(percent) => percent,
        Allowance::Removal => 0.0,
    });
    let verdict = match (base, now) {
        (None, _) => Verdict::New,
        (Some(_), None) => Verdict::Removed { reason },
        (Some(base), Some(now)) => {
            let rise = rise(base.cost, now.cost);
            match reason {
                _ if rise <= -FASTER => Verdict::Faster,
                _ if rise <= tolerance => Verdict::Unchanged,
                Some(reason) if rise <= allowed => Verdict::Explained { reason },
                _ => Verdict::Slower,
            }
        }
    };
    Row {
        name: name.to_owned(),
        base: base.cloned(),
        now: now.cloned(),
        accepted: tolerance.max(allowed),
        verdict,
    }
}

impl Comparison {
    /// Whether no benchmark fails, and every bound holds.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.rows.iter().all(|row| row.verdict.passes()) && self.bounds.iter().all(Bounded::holds)
    }

    /// Each benchmark's name and verdict, in order of name.
    pub fn verdicts(&self) -> impl Iterator<Item = (&str, &Verdict)> {
        self.rows
            .iter()
            .map(|row| (row.name.as_str(), &row.verdict))
    }

    /// The report: a table, each bound, then what to do about each benchmark that fails.
    #[must_use]
    pub fn render(&self) -> String {
        let bounds: String = self.bounds.iter().map(Bounded::text).collect();
        let broken =
            self.bounds
                .iter()
                .filter(|bound| !bound.holds())
                .fold(String::new(), |text, bound| {
                    text + &format!(
                        "\n{} is over its bound. See it again, on Linux, with: \
                     cargo xtask benchmarks --base HEAD {} {}\n",
                        bound.name, bound.name, bound.of
                    )
                });
        match &self.commit {
            None => format!("{}{bounds}{broken}", self.costs()),
            Some(commit) => {
                let advice: String = self
                    .rows
                    .iter()
                    .filter(|row| !row.verdict.passes())
                    .map(|row| advice(row, commit))
                    .collect();
                let unneeded = self.unneeded.iter().fold(String::new(), |text, name| {
                    text + &format!("the explanation for {name} is not needed\n")
                });
                format!(
                    "base {commit}\n{}{bounds}{unneeded}{advice}{broken}",
                    self.table()
                )
            }
        }
    }

    /// The costs alone.
    fn costs(&self) -> String {
        let cells = self.rows.iter().filter_map(|row| row.now.as_ref());
        let cells = cells.map(|now| vec![now.name.clone(), count(now.cost), nanoseconds(now.time)]);
        let table = aligned(
            &[
                ("benchmark", Align::Left),
                ("instructions", Align::Right),
                ("time", Align::Right),
            ],
            cells.collect(),
        );
        format!("nothing has changed since the base; the costs are\n{table}")
    }

    fn table(&self) -> String {
        let cost = |measured: Option<&Measurement>| measured.map_or_default(|one| count(one.cost));
        let time =
            |measured: Option<&Measurement>| measured.map_or_default(|one| nanoseconds(one.time));
        let cells = self.rows.iter().map(|row| {
            let (base, now) = (row.base.as_ref(), row.now.as_ref());
            vec![
                row.name.clone(),
                cost(base),
                cost(now),
                row.rise().map_or_default(|rise| format!("{rise:+.1} %")),
                time(base),
                time(now),
                row.verdict.text(),
            ]
        });
        aligned(
            &[
                ("benchmark", Align::Left),
                ("instructions at base", Align::Right),
                ("now", Align::Right),
                ("change", Align::Right),
                ("time at base", Align::Right),
                ("now", Align::Right),
                ("", Align::Left),
            ],
            cells.collect(),
        )
    }
}

/// What to do about `row`, which fails.
fn advice(row: &Row, commit: &str) -> String {
    let name = &row.name;
    let entry = |allowance: String| {
        format!("  [[explanation]]\n  benchmark = \"{name}\"\n  {allowance}\n  reason = \"...\"\n")
    };
    match row.rise() {
        Some(rise) => format!(
            "\n{name} costs {rise:.1} % more; at most {} % is allowed.\n\
             See it again, on Linux, with: cargo xtask benchmarks --base {commit} {name}\n\
             If the rise is worth it, add to {EXPLANATIONS_FILE}:\n{}",
            row.accepted,
            entry(format!("allow = {:.0}", (rise + MARGIN).ceil()))
        ),
        None => format!(
            "\n{name} is gone. If that is meant, add to {EXPLANATIONS_FILE}:\n{}",
            entry("removed = true".to_owned())
        ),
    }
}
