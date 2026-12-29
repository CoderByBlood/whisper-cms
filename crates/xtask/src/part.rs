//! A part of a suite of tests, so that machines can share it
//! (specs/002-ci-pipeline/contracts/xtask-cli.md).

use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

/// One of several parts that a suite is split into: every test is in exactly one of them.
///
/// ```
/// use xtask::Part;
///
/// let part: Part = "2/3".parse().unwrap();
/// assert_eq!(part.to_string(), "2/3");
/// assert!("4/3".parse::<Part>().is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    number: u16,
    of: u16,
}

impl Part {
    /// What `cargo nextest` is told, to run this part alone. A test's name decides its part, so that it
    /// stays there when others are added.
    pub(crate) fn argument(self) -> String {
        format!("--partition=hash:{self}")
    }

    /// What `cargo mutants` is told, which counts from 0.
    pub(crate) fn shard(self) -> String {
        format!("{}/{}", self.number.saturating_sub(1), self.of)
    }

    /// Every part of `of`.
    pub(crate) fn all(of: NonZeroU16) -> impl Iterator<Item = Self> {
        let of = of.get();
        (1..=of).map(move |number| Self { number, of })
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.number, self.of)
    }
}

impl FromStr for Part {
    type Err = String;

    /// Reads `<number>/<of>`, such as `2/3`.
    fn from_str(text: &str) -> Result<Self, String> {
        text.split_once('/')
            .and_then(|(number, of)| Some((number.parse().ok()?, of.parse().ok()?)))
            .filter(|(number, of)| (1..=*of).contains(number))
            .map(|(number, of)| Self { number, of })
            .ok_or_else(|| {
                format!(
                    "`{text}` is not a part; write its number and how many there are, as in `2/3`"
                )
            })
    }
}
