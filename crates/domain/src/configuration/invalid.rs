//! Why a configuration value was rejected.

use std::fmt;

use super::EnvironmentName;

/// The rule a configuration value broke. Messages complete the sentence "the value …" and never
/// contain the rejected value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidValue {
    /// Required text is empty.
    #[error("must not be empty")]
    Empty,
    /// Text is longer than allowed.
    #[error("must be at most {max} characters long, but is {found}")]
    TooLong {
        /// The most characters allowed.
        max: usize,
        /// How many characters it has.
        found: usize,
    },
    /// Text contains a control character that is not allowed.
    #[error("must not contain control characters")]
    ControlCharacter,
    /// Text starts or ends with whitespace.
    #[error("must not start or end with whitespace")]
    SurroundingWhitespace,
    /// A path that must be absolute is not.
    #[error("must be an absolute path")]
    NotAbsolute,
    /// Not of the required form.
    #[error("{reason}")]
    Malformed {
        /// The required form, as a sentence ending.
        reason: &'static str,
    },
    /// An address uses a scheme that is not allowed.
    #[error("must use {}", Schemes(allowed))]
    Scheme {
        /// The schemes allowed.
        allowed: &'static [&'static str],
    },
    /// An address contains a password, or an `https` address contains a user name.
    #[error(
        "must not contain a user name or password; credentials are kept out of configuration \
         files"
    )]
    Credentials,
    /// A repository address uses an unencrypted, unauthenticated protocol.
    #[error("must not use `http://` or `git://`, which are unencrypted; use `https://` or SSH")]
    Insecure,
    /// A time zone that is not in the bundled IANA database.
    #[error("is not a time zone in the IANA database")]
    UnknownTimeZone,
    /// More entries than allowed.
    #[error("must have at most {max} entries")]
    TooMany {
        /// The most entries allowed.
        max: usize,
    },
    /// Fewer entries than required.
    #[error("must have at least {min} entry")]
    TooFew {
        /// The fewest entries required.
        min: usize,
    },
    /// Two environments name the same branch.
    #[error("names the same branch as environment `{first}`")]
    DuplicateBranch {
        /// The environment that names the branch again.
        environment: EnvironmentName,
        /// The environment that names it first, in name order.
        first: EnvironmentName,
    },
    /// A schema version this release does not read.
    #[error("{}", Unsupported { found: *found, newest: *newest })]
    Unsupported {
        /// The version found.
        found: i64,
        /// The newest version this release reads.
        newest: u32,
    },
}

/// Formats a list of schemes as `` `a` or `b` ``.
struct Schemes(&'static [&'static str]);

impl fmt::Display for Schemes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self.0.iter().map(|s| format!("`{s}`")).collect();
        f.write_str(&names.join(" or "))
    }
}

/// Explains an unsupported schema version: newer ones need a newer release, older ones a
/// migration.
struct Unsupported {
    found: i64,
    newest: u32,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { found, newest } = self;
        if *found > i64::from(*newest) {
            write!(
                f,
                "schema {found} needs a newer release of WhisperCMS; this release reads schema \
                 {newest}"
            )
        } else {
            write!(
                f,
                "schema {found} is not supported; migrate the file to schema {newest}"
            )
        }
    }
}
