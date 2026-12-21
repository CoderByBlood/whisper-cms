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

/// The most a benchmark may cost, as a number of times what another one costs: a bound that holds
/// whatever the base costs.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bound {
    /// How many times: a number over 0.
    pub times: f64,
    /// The other benchmark, which is described too.
    pub of: String,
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
    /// Its bound, if it has one.
    #[serde(default)]
    pub at_most: Option<Bound>,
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
/// A message naming the benchmark when one breaks a rule of its fields, is described twice, or has
/// a bound that does not name another described benchmark, and when `json` is not a description.
pub fn parse_descriptions(json: &str) -> Result<Vec<BenchmarkDescription>, String> {
    let descriptions: Vec<BenchmarkDescription> = serde_json::from_str(json).map_err(|error| {
        format!("the description of the benchmarks is not the JSON of the contract: {error}")
    })?;
    let mut names = BTreeSet::new();
    let problem = descriptions
        .iter()
        .find_map(|description| {
            let name = &description.name;
            if names.insert(name.as_str()) {
                broken(description)
            } else {
                Some(format!("the benchmark `{name}` is described twice"))
            }
        })
        .or_else(|| unbound(&descriptions, &names));
    problem.map_or(Ok(descriptions), Err)
}

/// The first bound of `descriptions` that is not a number of times over 0 of another benchmark of
/// `names`, if any.
fn unbound(descriptions: &[BenchmarkDescription], names: &BTreeSet<&str>) -> Option<String> {
    descriptions.iter().find_map(|description| {
        let name = &description.name;
        description.at_most.as_ref().and_then(|bound| {
            let of = &bound.of;
            if !(bound.times.is_finite() && bound.times > 0.0) {
                Some(format!(
                    "the bound of the benchmark `{name}` must be a number of times over 0"
                ))
            } else if of == name || !names.contains(of.as_str()) {
                Some(format!(
                    "the bound of the benchmark `{name}` must name another benchmark, not `{of}`"
                ))
            } else {
                None
            }
        })
    })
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
