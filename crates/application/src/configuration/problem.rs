//! Problems found in configuration, and how they are grouped by file (data-model.md).

use std::fmt;
use std::path::{Path, PathBuf};

use super::Position;

/// The most problems kept for one file; the rest are only counted (FR-008).
pub const MAX_PROBLEMS_PER_FILE: usize = 50;

/// The kind of a problem. [`ProblemCode::as_str`] gives the stable kebab-case name used in
/// reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProblemCode {
    /// The file is not valid TOML.
    Syntax,
    /// The file is not UTF-8.
    NotUtf8,
    /// The file starts with a byte-order mark.
    ByteOrderMark,
    /// The file is larger than 1 MiB.
    TooLarge,
    /// The file is a link where links are refused.
    IsLink,
    /// The file does not exist.
    NotFound,
    /// The file cannot be read.
    Unreadable,
    /// The file's schema version is not supported.
    UnsupportedSchema,
    /// A setting the schema does not have.
    UnknownSetting,
    /// A site setting in local instance settings.
    SiteSettingInLocalSettings,
    /// A required setting is missing.
    MissingSetting,
    /// A setting has the wrong kind of value.
    WrongType,
    /// A setting's value breaks its rule.
    InvalidValue,
    /// Two environments name the same branch.
    DuplicateBranch,
    /// A repository address contains credentials.
    CredentialInAddress,
    /// A repository address uses an unencrypted protocol.
    InsecureAddress,
}

impl ProblemCode {
    /// The code's name in reports, such as `unknown-setting`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::NotUtf8 => "not-utf8",
            Self::ByteOrderMark => "byte-order-mark",
            Self::TooLarge => "too-large",
            Self::IsLink => "is-link",
            Self::NotFound => "not-found",
            Self::Unreadable => "unreadable",
            Self::UnsupportedSchema => "unsupported-schema",
            Self::UnknownSetting => "unknown-setting",
            Self::SiteSettingInLocalSettings => "site-setting-in-local-settings",
            Self::MissingSetting => "missing-setting",
            Self::WrongType => "wrong-type",
            Self::InvalidValue => "invalid-value",
            Self::DuplicateBranch => "duplicate-branch",
            Self::CredentialInAddress => "credential-in-address",
            Self::InsecureAddress => "insecure-address",
        }
    }
}

impl fmt::Display for ProblemCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One defect in one file. No field ever contains a setting's value (research R2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// What kind of problem it is.
    pub code: ProblemCode,
    /// The file it is in, or [`COMMAND_LINE`] for a value given as an option or variable.
    pub file: PathBuf,
    /// Where in the file, when known.
    pub position: Option<Position>,
    /// The setting's full dotted name, when the problem is about one setting.
    pub setting: Option<String>,
    /// What is wrong, in one sentence.
    pub message: String,
    /// What was expected, when that helps.
    pub expected: Option<String>,
    /// How to fix it, when there is a specific fix.
    pub help: Option<String>,
}

/// The "file" of problems with values given as command-line options or environment variables.
pub const COMMAND_LINE: &str = "<command line or environment>";

impl Problem {
    /// A problem of kind `code` in `file`, with no position, setting, expectation, or help.
    #[must_use]
    pub fn new(code: ProblemCode, file: &Path, message: impl Into<String>) -> Self {
        Self {
            code,
            file: file.to_path_buf(),
            position: None,
            setting: None,
            message: message.into(),
            expected: None,
            help: None,
        }
    }

    /// This problem at `position`.
    #[must_use]
    pub const fn at(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }

    /// This problem about `setting`.
    #[must_use]
    pub fn setting(mut self, setting: impl Into<String>) -> Self {
        self.setting = Some(setting.into());
        self
    }

    /// This problem, saying what was expected.
    #[must_use]
    pub fn expected(mut self, expected: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self
    }

    /// This problem, with help on fixing it, if any.
    #[must_use]
    pub fn help(mut self, help: Option<String>) -> Self {
        self.help = help;
        self
    }
}

/// The problems of one file, in position order (problems without a position last), at most
/// [`MAX_PROBLEMS_PER_FILE`] of them, with a count of those left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problems {
    kept: Vec<Problem>,
    omitted: usize,
}

impl Problems {
    /// Sorts `problems` and keeps the first [`MAX_PROBLEMS_PER_FILE`].
    #[must_use]
    pub fn new(mut problems: Vec<Problem>) -> Self {
        problems.sort_by_key(|p| (p.position.is_none(), p.position));
        let omitted = problems.len().saturating_sub(MAX_PROBLEMS_PER_FILE);
        problems.truncate(MAX_PROBLEMS_PER_FILE);
        Self {
            kept: problems,
            omitted,
        }
    }

    /// The problems kept, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.kept.iter()
    }

    /// How many problems were found but not kept.
    #[must_use]
    pub const fn omitted(&self) -> usize {
        self.omitted
    }

    /// How many problems were found, kept or not.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.kept.len() + self.omitted
    }
}

/// Configuration that cannot be used: every problem found, grouped by file in the order the files
/// were first named.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}", Summary(self))]
pub struct Invalid {
    /// Each file and its problems.
    pub files: Vec<(PathBuf, Problems)>,
}

impl Invalid {
    /// Groups `problems` by file.
    #[must_use]
    pub fn new(problems: Vec<Problem>) -> Self {
        let mut groups: Vec<(PathBuf, Vec<Problem>)> = Vec::new();
        for problem in problems {
            match groups.iter_mut().find(|(file, _)| *file == problem.file) {
                Some((_, group)) => group.push(problem),
                None => groups.push((problem.file.clone(), vec![problem])),
            }
        }
        Self {
            files: groups
                .into_iter()
                .map(|(file, group)| (file, Problems::new(group)))
                .collect(),
        }
    }

    /// One problem.
    #[must_use]
    pub fn one(problem: Problem) -> Self {
        Self::new(vec![problem])
    }

    /// How many problems were found in all files.
    #[must_use]
    pub fn total(&self) -> usize {
        self.files
            .iter()
            .map(|(_, problems)| problems.total())
            .sum()
    }
}

/// `configuration is invalid (N problems in M files)`.
struct Summary<'a>(&'a Invalid);

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let problems = self.0.total();
        let files = self.0.files.len();
        write!(
            f,
            "configuration is invalid ({problems} {} in {files} {})",
            plural(problems, "problem", "problems"),
            plural(files, "file", "files")
        )
    }
}

/// `one` when `count` is 1, else `many`.
const fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}
