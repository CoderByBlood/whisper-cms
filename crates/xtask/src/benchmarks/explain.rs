//! `benchmark-explanations.toml`: why a benchmark costs more than it did, or is gone
//! (specs/017-performance-benchmarks/data-model.md, research R6).

use serde::Deserialize;

/// What an explanation allows.
#[derive(Clone, Debug, PartialEq)]
pub enum Allowance {
    /// A rise of at most this many percent.
    Rise(f64),
    /// That the benchmark is gone.
    Removal,
}

/// An entry of `benchmark-explanations.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Explanation {
    /// The benchmark it is about.
    pub benchmark: String,
    /// What it allows.
    pub allowance: Allowance,
    /// Why; not blank.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    explanation: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    benchmark: String,
    allow: Option<f64>,
    removed: Option<bool>,
    reason: String,
}

/// Parses `benchmark-explanations.toml`. Text without entries gives none.
///
/// # Errors
///
/// A message naming the entry and its key when one breaks a rule, and when `text` is not TOML or
/// holds an unknown key.
pub fn parse_explanations(text: &str) -> Result<Vec<Explanation>, String> {
    let file: File =
        toml::from_str(text).map_err(|error| format!("is not valid TOML of its form: {error}"))?;
    file.explanation
        .into_iter()
        .enumerate()
        .map(|(at, entry)| {
            let named = format!("entry {} (`{}`)", at + 1, entry.benchmark);
            checked(entry).map_err(|message| format!("{named}: {message}"))
        })
        .collect()
}

fn checked(entry: Entry) -> Result<Explanation, &'static str> {
    if entry.reason.trim().is_empty() {
        return Err("`reason` must not be blank");
    }
    let allowance = match (entry.allow, entry.removed) {
        (Some(percent), None) if percent > 0.0 && percent.is_finite() => Allowance::Rise(percent),
        (Some(_), None) => return Err("`allow` must be a number of percent over 0"),
        (None, Some(true)) => Allowance::Removal,
        (None, Some(false)) => return Err("`removed` can only be true"),
        _ => return Err("needs exactly one of `allow` and `removed`"),
    };
    Ok(Explanation {
        benchmark: entry.benchmark,
        allowance,
        reason: entry.reason,
    })
}

/// The entries of `now` that `base` does not hold: those the change adds, the only ones that
/// explain it.
#[must_use]
pub fn new_explanations(now: &[Explanation], base: &[Explanation]) -> Vec<Explanation> {
    now.iter()
        .filter(|entry| !base.contains(entry))
        .cloned()
        .collect()
}
