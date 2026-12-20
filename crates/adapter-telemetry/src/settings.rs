//! Diagnostic settings: the log filter, the output format, and the colour decision
//! (research R6, data-model.md `LogFilter`, `LogFormat`).

use std::ffi::OsStr;
use std::fmt;
use std::str::FromStr;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;

/// The accepted levels, as listed in error messages.
const LEVELS: &str = "off, error, warn, info, debug, trace";

/// What is not shown unless a directive names its target.
const BY_NAME_ONLY: &str = "h2=off";

/// Which diagnostics are shown: a list of directives, each a level for every target or for one
/// target and the targets below it.
///
/// Parsed from text such as `warn` or `info,whisper=debug`: comma-separated directives, each
/// `<level>` or `<target>=<level>`, where the level is one of `off`, `error`, `warn`, `info`,
/// `debug`, or `trace` (any case) and the target is letters, digits, `_`, `-`, `.`, and `:`.
/// Targets that name no crate are accepted, because later features add crates.
///
/// The HTTP/2 library `h2` is shown only when a directive names it: it warns of what a visitor sent,
/// as often as they send it, so anyone could fill the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogFilter {
    directives: Vec<(Option<String>, LevelFilter)>,
}

impl LogFilter {
    /// The `tracing-subscriber` filter for these directives.
    pub(crate) fn env_filter(&self) -> EnvFilter {
        EnvFilter::builder().parse_lossy(format!("{BY_NAME_ONLY},{self}"))
    }
}

impl Default for LogFilter {
    /// `warn`: warnings and errors only.
    fn default() -> Self {
        Self {
            directives: vec![(None, LevelFilter::WARN)],
        }
    }
}

impl fmt::Display for LogFilter {
    /// The canonical text: lowercase levels, no spaces, directives in their original order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: Vec<String> = self
            .directives
            .iter()
            .map(|(target, level)| {
                let level = level.to_string().to_lowercase();
                target
                    .as_ref()
                    .map_or_else(|| level.clone(), |t| format!("{t}={level}"))
            })
            .collect();
        f.write_str(&text.join(","))
    }
}

/// Why a log filter was rejected. Each message names the directive and the accepted levels.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LogFilterError {
    /// The filter has no directives.
    #[error("the log filter is empty; use one of {LEVELS}, optionally as <target>=<level>")]
    Empty,
    /// A directive's level is not one of the accepted levels.
    #[error(
        "invalid log level in `{directive}`; use one of {LEVELS}, optionally as <target>=<level>"
    )]
    InvalidLevel {
        /// The directive as written.
        directive: String,
    },
    /// A directive's target is empty or has characters a target cannot have.
    #[error(
        "invalid log target in `{directive}`; a target is letters, digits, `_`, `-`, `.`, and `:`"
    )]
    InvalidTarget {
        /// The directive as written.
        directive: String,
    },
}

impl FromStr for LogFilter {
    type Err = LogFilterError;

    /// Parses the filter grammar described on [`LogFilter`].
    ///
    /// # Errors
    ///
    /// [`LogFilterError`] for an empty filter, an unknown level, or an invalid target.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.trim().is_empty() {
            return Err(LogFilterError::Empty);
        }
        let directives = text
            .split(',')
            .map(|d| directive(d.trim()))
            .collect::<Result<_, _>>()?;
        Ok(Self { directives })
    }
}

/// One directive: `<level>` or `<target>=<level>`.
fn directive(text: &str) -> Result<(Option<String>, LevelFilter), LogFilterError> {
    let invalid_level = || LogFilterError::InvalidLevel {
        directive: text.to_owned(),
    };
    match text.split_once('=') {
        None => level(text).map(|l| (None, l)).ok_or_else(invalid_level),
        Some((target, value)) => {
            let target = target.trim();
            if !is_target(target) {
                return Err(LogFilterError::InvalidTarget {
                    directive: text.to_owned(),
                });
            }
            level(value.trim())
                .map(|l| (Some(target.to_owned()), l))
                .ok_or_else(invalid_level)
        }
    }
}

/// The level named by `text`, ignoring case.
fn level(text: &str) -> Option<LevelFilter> {
    [
        LevelFilter::OFF,
        LevelFilter::ERROR,
        LevelFilter::WARN,
        LevelFilter::INFO,
        LevelFilter::DEBUG,
        LevelFilter::TRACE,
    ]
    .into_iter()
    .find(|l| l.to_string().eq_ignore_ascii_case(text))
}

/// Whether `text` is a non-empty target made of the allowed characters.
fn is_target(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// How diagnostics are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogFormat {
    /// Readable lines for a terminal.
    #[default]
    Human,
    /// One JSON object per line, for a log collector.
    Json,
}

impl fmt::Display for LogFormat {
    /// `human` or `json`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Human => "human",
            Self::Json => "json",
        })
    }
}

/// Why a log format was rejected.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LogFormatError {
    /// The text names no format.
    #[error("unknown log format `{value}`; use one of human, json")]
    Unknown {
        /// The text as given.
        value: String,
    },
}

impl FromStr for LogFormat {
    type Err = LogFormatError;

    /// Parses `human` or `json`, exactly.
    ///
    /// # Errors
    ///
    /// [`LogFormatError::Unknown`] for anything else.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "human" => Ok(Self::Human),
            "json" => Ok(Self::Json),
            _ => Err(LogFormatError::Unknown {
                value: text.to_owned(),
            }),
        }
    }
}

/// Whether human-readable diagnostics should be coloured: only on a terminal, and only when the
/// `NO_COLOR` environment variable (whose value is passed as `no_color`) is unset or empty.
#[must_use]
pub fn use_color(is_terminal: bool, no_color: Option<&OsStr>) -> bool {
    is_terminal && no_color.is_none_or(OsStr::is_empty)
}
