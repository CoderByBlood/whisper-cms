//! What an extension answers when it is asked about a sitemap (specs/038-sitemaps-discovery research R4).

use jiff::Timestamp;
use serde_json::Value as Json;

/// What an extension answered about the entries of a sitemap, or about what to add to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answered {
    /// The numbers of the entries to leave out, of those that it was asked about: from 0, in their order,
    /// each once.
    LeaveOut(Vec<u8>),
    /// Addresses to add.
    Add {
        /// The addresses. Whether each can be used is not checked yet.
        addresses: Vec<Addition>,
        /// Whether it has more, and wants to be asked again.
        more: bool,
    },
}

/// An address that an extension adds to a sitemap.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Addition {
    /// The address, as the extension wrote it. Nothing in it is to be trusted.
    pub address: String,
    /// When what is there was changed last, if the extension knows.
    pub changed: Option<Timestamp>,
}

/// Why an answer about a sitemap is refused. It never has anything of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum AnsweredProblem {
    /// It has more than [`Answered::BYTES`].
    #[error("the answer about the sitemap is larger than 3 MiB")]
    TooLarge,
    /// It is not an object of JSON.
    #[error("the answer about the sitemap is not an object of JSON")]
    NotJson,
    /// It has a field that such answers do not have.
    #[error("the answer about the sitemap has a field that it may not have")]
    UnknownField,
    /// One of its fields is not what it has to be.
    #[error("`{field}` of the answer about the sitemap must be {expected}")]
    Field {
        /// The field.
        field: &'static str,
        /// What it has to be.
        expected: &'static str,
    },
}

impl Answered {
    /// The most bytes of an answer: as many as the most addresses need that are as long as they may be.
    pub const BYTES: usize = 3 << 20;
    /// The most entries that one question is about.
    pub const ENTRIES: usize = 20;
    /// The most addresses of one answer.
    pub const ADDRESSES: usize = 1_000;
    /// The most addresses that an extension adds in all.
    pub const ALL_ADDRESSES: usize = 10_000;

    /// Reads the answer to a question about `asked` entries, of which nothing is to be trusted.
    ///
    /// ```
    /// use domain::discovery::Answered;
    ///
    /// let answered = Answered::about_entries(br#"{"leave_out":[1]}"#, 2);
    /// assert_eq!(answered, Ok(Answered::LeaveOut(vec![1])));
    /// assert!(Answered::about_entries(br#"{"leave_out":[2]}"#, 2).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`AnsweredProblem`].
    pub fn about_entries(answer: &[u8], asked: usize) -> Result<Self, AnsweredProblem> {
        const WRONG: AnsweredProblem = AnsweredProblem::Field {
            field: "leave_out",
            expected: "a list of numbers of entries that were asked about, each once",
        };
        let [numbers] = fields(answer, ["leave_out"])?;
        let Some(Json::Array(numbers)) = numbers else {
            return Err(WRONG);
        };
        let numbers: Option<Vec<u8>> = numbers
            .iter()
            .map(|number| number.as_u64().and_then(|number| u8::try_from(number).ok()))
            .collect();
        let mut numbers = numbers.ok_or(WRONG)?;
        let given = numbers.len();
        numbers.sort_unstable();
        numbers.dedup();
        let known = numbers.last().is_none_or(|last| usize::from(*last) < asked);
        (known && numbers.len() == given)
            .then_some(Self::LeaveOut(numbers))
            .ok_or(WRONG)
    }

    /// The numbers of the entries to leave out, if it is about entries.
    #[must_use]
    pub fn left_out(self) -> Vec<u8> {
        match self {
            Self::LeaveOut(numbers) => numbers,
            Self::Add { .. } => Vec::new(),
        }
    }

    /// The addresses to add, and whether there are more, if it is about that.
    #[must_use]
    pub fn added(self) -> (Vec<Addition>, bool) {
        match self {
            Self::Add { addresses, more } => (addresses, more),
            Self::LeaveOut(_) => (Vec::new(), false),
        }
    }

    /// Reads the answer to the question what to add, of which nothing is to be trusted.
    ///
    /// ```
    /// use domain::discovery::Answered;
    ///
    /// let answer = br#"{"add":[{"address":"/shop/","changed":"2026-12-01T00:00:00Z"}],"more":false}"#;
    /// assert!(Answered::additions(answer).is_ok());
    /// assert!(Answered::additions(br#"{"add":["/shop/"]}"#).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`AnsweredProblem`].
    pub fn additions(answer: &[u8]) -> Result<Self, AnsweredProblem> {
        const WRONG: AnsweredProblem = AnsweredProblem::Field {
            field: "add",
            expected: "a list of at most 1,000 objects, each with an `address` and, if it is known, \
                       `changed`, a moment such as `2026-12-01T00:00:00Z`",
        };
        let [add, more] = fields(answer, ["add", "more"])?;
        let more = match more {
            None => false,
            Some(Json::Bool(more)) => more,
            Some(_) => {
                return Err(AnsweredProblem::Field {
                    field: "more",
                    expected: "`true` or `false`",
                });
            }
        };
        match add {
            Some(Json::Array(add)) if add.len() <= Self::ADDRESSES => {
                let addresses: Option<Vec<_>> = add.into_iter().map(addition).collect();
                let addresses = addresses.ok_or(WRONG)?;
                Ok(Self::Add { addresses, more })
            }
            _ => Err(WRONG),
        }
    }
}

/// The values of the fields `names` of `answer`, which may have no others.
fn fields<const N: usize>(
    answer: &[u8],
    names: [&str; N],
) -> Result<[Option<Json>; N], AnsweredProblem> {
    if answer.len() > Answered::BYTES {
        return Err(AnsweredProblem::TooLarge);
    }
    let Ok(Json::Object(mut fields)) = serde_json::from_slice(answer) else {
        return Err(AnsweredProblem::NotJson);
    };
    let found = names.map(|name| fields.remove(name));
    if fields.is_empty() {
        Ok(found)
    } else {
        Err(AnsweredProblem::UnknownField)
    }
}

/// `written` as an address to add, if it is one.
fn addition(written: Json) -> Option<Addition> {
    let Json::Object(mut fields) = written else {
        return None;
    };
    let address = fields.remove("address");
    let changed = match fields.remove("changed") {
        None | Some(Json::Null) => Some(None),
        Some(Json::String(changed)) => changed.parse().ok().map(Some),
        Some(_) => None,
    };
    match (address, changed) {
        (Some(Json::String(address)), Some(changed)) if fields.is_empty() => {
            Some(Addition { address, changed })
        }
        _ => None,
    }
}
