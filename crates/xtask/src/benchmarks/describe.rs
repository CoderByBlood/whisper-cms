//! What the benchmark program says about its benchmarks, and what Valgrind counts
//! (specs/017-performance-benchmarks/data-model.md).

use std::collections::BTreeSet;

use serde::Deserialize;

/// The rise accepted unless a benchmark states another one, in percent.
const USUAL_TOLERANCE: f64 = 5.0;

/// The most a benchmark may state, in percent.
const HIGHEST_TOLERANCE: f64 = 10.0;

/// A tolerance that is not the usual one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tolerance {
    /// The rise accepted without an explanation, in percent: over 0 and at most 10.
    pub percent: f64,
    /// Why it is not the usual 5; not blank.
    pub reason: String,
}

/// A benchmark, as the program describes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BenchmarkDescription {
    /// `group/name`, in lowercase letters, digits, and `-`.
    pub name: String,
    /// How often its work is done to measure it, at least once.
    pub rounds: u32,
    /// Its tolerance, if it is not the usual one.
    pub tolerance: Option<Tolerance>,
}

impl BenchmarkDescription {
    /// The rise accepted without an explanation, in percent.
    #[must_use]
    pub fn percent(&self) -> f64 {
        self.tolerance
            .as_ref()
            .map_or(USUAL_TOLERANCE, |tolerance| tolerance.percent)
    }
}

/// Parses what the program prints for `--describe`.
///
/// # Errors
///
/// A message naming the benchmark when one breaks a rule of its fields or is described twice, and
/// when `json` is not a description.
pub fn parse_descriptions(json: &str) -> Result<Vec<BenchmarkDescription>, String> {
    let descriptions: Vec<BenchmarkDescription> = serde_json::from_str(json).map_err(|error| {
        format!("the description of the benchmarks is not the JSON of the contract: {error}")
    })?;
    let mut names = BTreeSet::new();
    descriptions
        .iter()
        .find_map(|description| {
            let name = &description.name;
            if names.insert(name) {
                broken(description)
            } else {
                Some(format!("the benchmark `{name}` is described twice"))
            }
        })
        .map_or(Ok(()), Err)
        .map(|()| descriptions)
}

/// The rule `description` breaks, if any.
fn broken(description: &BenchmarkDescription) -> Option<String> {
    let name = &description.name;
    let well_formed = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let named = name
        .split_once('/')
        .is_some_and(|(group, rest)| well_formed(group) && well_formed(rest));
    let percent = description.percent();
    if !named {
        Some(format!(
            "the benchmark `{name}` must be named `group/name`, in lowercase letters, digits, and `-`"
        ))
    } else if description.rounds == 0 {
        Some(format!("the benchmark `{name}` must have at least 1 round"))
    } else if percent <= 0.0 || percent > HIGHEST_TOLERANCE {
        Some(format!(
            "the tolerance of the benchmark `{name}` must be over 0 and at most {HIGHEST_TOLERANCE} %"
        ))
    } else if description
        .tolerance
        .as_ref()
        .is_some_and(|tolerance| tolerance.reason.trim().is_empty())
    {
        Some(format!(
            "the tolerance of the benchmark `{name}` must give its reason"
        ))
    } else {
        None
    }
}

/// The instructions counted, from what `valgrind --tool=cachegrind` prints: the number of its
/// line `I refs`.
///
/// ```
/// let printed = "==7== I refs:        1,234,567\n";
/// assert_eq!(xtask::instructions(printed), Some(1_234_567));
/// ```
#[must_use]
pub fn instructions(printed: &str) -> Option<u64> {
    printed.lines().find_map(|line| {
        let (label, count) = line.split_once(':')?;
        let words: Vec<&str> = label.split_whitespace().skip(1).collect();
        (words == ["I", "refs"])
            .then(|| count.trim().replace(',', "").parse().ok())
            .flatten()
    })
}
