//! Tests of a plugin, run as a server would run it: the test files of `whisper extension test`,
//! what each step expects, and how what happened compares
//! (specs/024-extension-sdk/data-model.md, *Tests*; contracts/test-file.md).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{Capability, Ending, Event, EventName, HostCall, Requests};
use crate::content::ContentKind;
use crate::repository::CommitId;

/// A file of tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFile {
    /// The tests, in the order of the file, with unique names.
    pub tests: Vec<Trial>,
}

impl TestFile {
    /// The only format there is.
    pub const FORMAT: i64 = 1;
}

/// One test: what the site grants, and the events sent to the plugin, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trial {
    /// Its name, unique in its file.
    pub name: String,
    /// What the site grants; `None` grants everything the manifest requests.
    pub grants: Option<BTreeSet<Capability>>,
    /// What the start invocation must give, for a module that has one.
    pub start: Option<Expectation>,
    /// The events, in order.
    pub steps: Vec<Step>,
}

impl Trial {
    /// What the site grants, when the manifest requests `requests`.
    #[must_use]
    pub fn granted(&self, requests: &Requests) -> BTreeSet<Capability> {
        self.grants
            .clone()
            .unwrap_or_else(|| requests.keys().copied().collect())
    }
}

/// An event sent to the plugin, and what it must give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The event's inputs, which also name it.
    pub inputs: Inputs,
    /// What it must give.
    pub expect: Expectation,
}

/// The inputs of an event: those that a server takes from a request, a response, or itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inputs {
    /// `request.received`.
    Request {
        /// The method, such as `GET`.
        method: String,
        /// The path.
        path: String,
        /// The query, without its `?`.
        query: Option<String>,
        /// The headers, any of them; the host passes only its own list.
        headers: BTreeMap<String, String>,
    },
    /// `content.resolved`.
    Content {
        /// The kind of the item.
        kind: ContentKind,
        /// Its address.
        address: String,
    },
    /// `response.answering`.
    Answering {
        /// The status.
        status: u16,
        /// The headers, any of them; the host passes only its own list.
        headers: BTreeMap<String, String>,
    },
    /// `response.sent`.
    Sent {
        /// The status.
        status: u16,
        /// The bytes of the body that were sent.
        bytes: u64,
        /// Whether all of them were.
        complete: bool,
        /// How long it took.
        milliseconds: u64,
    },
    /// `system.started`.
    Started {
        /// The commit that is served.
        commit: CommitId,
    },
    /// `system.stopping`.
    Stopping {
        /// The commit that was served.
        commit: CommitId,
    },
}

impl Inputs {
    /// The status of a response when a test does not give one.
    pub const STATUS: u16 = 200;

    /// The inputs of `name` when a test gives none (contracts/test-file.md).
    ///
    /// ```
    /// use domain::extension::EventName;
    /// use domain::extension::trial::Inputs;
    ///
    /// let inputs = Inputs::defaults(EventName::RequestReceived);
    /// assert_eq!(inputs.name(), EventName::RequestReceived);
    /// ```
    #[must_use]
    pub fn defaults(name: EventName) -> Self {
        let commit = CommitId::from_bytes([0; 20]);
        match name {
            EventName::RequestReceived => Self::Request {
                method: "GET".to_owned(),
                path: "/".to_owned(),
                query: None,
                headers: BTreeMap::new(),
            },
            EventName::ContentResolved => Self::Content {
                kind: ContentKind::Post,
                address: "/".to_owned(),
            },
            EventName::ResponseAnswering => Self::Answering {
                status: Self::STATUS,
                headers: BTreeMap::new(),
            },
            EventName::ResponseSent => Self::Sent {
                status: Self::STATUS,
                bytes: 0,
                complete: true,
                milliseconds: 0,
            },
            EventName::SystemStarted => Self::Started { commit },
            EventName::SystemStopping => Self::Stopping { commit },
        }
    }

    /// The event that these are the inputs of.
    #[must_use]
    pub const fn name(&self) -> EventName {
        match self {
            Self::Request { .. } => EventName::RequestReceived,
            Self::Content { .. } => EventName::ContentResolved,
            Self::Answering { .. } => EventName::ResponseAnswering,
            Self::Sent { .. } => EventName::ResponseSent,
            Self::Started { .. } => EventName::SystemStarted,
            Self::Stopping { .. } => EventName::SystemStopping,
        }
    }

    /// The event, as a server builds it from the same inputs: its data and what is cut of it are
    /// what a server would send.
    #[must_use]
    pub fn event(&self) -> Event {
        match self {
            Self::Request {
                method,
                path,
                query,
                headers,
            } => Event::request(method, path, query.as_deref(), &pairs(headers)),
            Self::Content { kind, address } => Event::content(kind, address),
            Self::Answering { status, headers } => Event::answering(*status, &pairs(headers)),
            Self::Sent {
                status,
                bytes,
                complete,
                milliseconds,
            } => Event::sent(*status, *bytes, *complete, *milliseconds),
            Self::Started { commit } => Event::started(commit),
            Self::Stopping { commit } => Event::stopping(commit),
        }
    }
}

/// `headers` as events take them.
fn pairs(headers: &BTreeMap<String, String>) -> Vec<(&str, &[u8])> {
    headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .collect()
}

/// How an invocation of a test came out, or why it did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// It came to its end.
    Completed,
    /// It did something that WebAssembly or the host interface does not allow.
    Fault,
    /// It reached the limit of its work.
    OutOfWork,
    /// It reached the limit of its time.
    OutOfTime,
    /// Either limit: only expected, never found, so that a test gives the same result on every
    /// machine (research R13).
    OverBudget,
    /// There was no free place for it.
    Busy,
    /// The extension was not loaded: a required capability is not granted, or its start failed.
    NotLoaded,
    /// The manifest does not subscribe to the event.
    NotSubscribed,
    /// It is in quarantine.
    Quarantined,
}

impl Outcome {
    /// Every outcome.
    pub const ALL: &'static [Self] = &[
        Self::Completed,
        Self::Fault,
        Self::OutOfWork,
        Self::OutOfTime,
        Self::OverBudget,
        Self::Busy,
        Self::NotLoaded,
        Self::NotSubscribed,
        Self::Quarantined,
    ];

    /// The name in test files and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Fault => "fault",
            Self::OutOfWork => "out-of-work",
            Self::OutOfTime => "out-of-time",
            Self::OverBudget => "over-budget",
            Self::Busy => "busy",
            Self::NotLoaded => "not-loaded",
            Self::NotSubscribed => "not-subscribed",
            Self::Quarantined => "quarantined",
        }
    }

    /// The outcome named `name`.
    ///
    /// ```
    /// use domain::extension::trial::Outcome;
    ///
    /// assert_eq!(Outcome::named("over-budget"), Some(Outcome::OverBudget));
    /// assert_eq!(Outcome::named("fine"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }

    /// The outcome of an invocation that ended as `ending`.
    #[must_use]
    pub const fn of(ending: &Ending) -> Self {
        match ending {
            Ending::Completed => Self::Completed,
            Ending::Fault { .. } => Self::Fault,
            Ending::OutOfWork => Self::OutOfWork,
            Ending::OutOfTime => Self::OutOfTime,
            Ending::Busy => Self::Busy,
        }
    }

    /// Whether `found` is what this expects.
    #[must_use]
    pub fn admits(self, found: Self) -> bool {
        self == found
            || (self == Self::OverBudget && matches!(found, Self::OutOfWork | Self::OutOfTime))
    }
}

/// How much a line of the log matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// For the extension's developers.
    Debug,
    /// What happens.
    Info,
    /// What should be looked at.
    Warning,
    /// What went wrong.
    Error,
}

impl Level {
    /// Every level, from the least.
    pub const ALL: &'static [Self] = &[Self::Debug, Self::Info, Self::Warning, Self::Error];

    /// The name in test files and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The level named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }
}

/// A line that the plugin wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// How much it matters.
    pub level: Level,
    /// What it says.
    pub text: String,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:?}", self.level.as_str(), self.text)
    }
}

/// What an invocation must give. Only what is given is compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expectation {
    /// How it ends.
    pub outcome: Option<Outcome>,
    /// Text that the reason of its fault contains.
    pub fault: Option<String>,
    /// Every line it writes, in order.
    pub lines: Option<Vec<Line>>,
    /// How many lines over the limit it wants to write.
    pub lines_left_out: Option<u64>,
    /// How often it is denied each capability; those not named, never.
    pub denied: Option<BTreeMap<Capability, u64>>,
    /// How often it makes each call that its phase does not allow; those not named, never.
    pub out_of_phase: Option<BTreeMap<HostCall, u64>>,
}

/// What came of one step, as reports show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResult {
    /// How it came out.
    pub outcome: Outcome,
    /// The reason of a fault.
    pub fault: Option<String>,
    /// The lines that the plugin wrote.
    pub lines: Vec<Line>,
    /// How many more it wanted to write than it may.
    pub lines_left_out: u64,
    /// How often it was denied each capability.
    pub denied: BTreeMap<Capability, u64>,
    /// How often it made each call that its phase does not allow.
    pub out_of_phase: BTreeMap<HostCall, u64>,
    /// The units of work that it did.
    pub work: u64,
}

impl StepResult {
    /// A step that did not run, for the reason of `outcome`.
    #[must_use]
    pub const fn not_run(outcome: Outcome) -> Self {
        Self {
            outcome,
            fault: None,
            lines: Vec::new(),
            lines_left_out: 0,
            denied: BTreeMap::new(),
            out_of_phase: BTreeMap::new(),
            work: 0,
        }
    }
}

/// Something that a step gave other than expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// What, such as `outcome` or `denied.log`.
    pub field: String,
    /// What was expected.
    pub expected: String,
    /// What was found.
    pub found: String,
}

impl Difference {
    fn new(
        field: impl Into<String>,
        expected: &impl fmt::Display,
        found: &impl fmt::Display,
    ) -> Self {
        Self {
            field: field.into(),
            expected: expected.to_string(),
            found: found.to_string(),
        }
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: expected {}, found {}",
            self.field, self.expected, self.found
        )
    }
}

impl Expectation {
    /// What of this does not hold for `found`, in the order of the fields.
    ///
    /// ```
    /// use domain::extension::trial::{Expectation, Outcome, StepResult};
    ///
    /// let expected = Expectation { outcome: Some(Outcome::OverBudget), ..Expectation::default() };
    /// assert!(expected.compare(&StepResult::not_run(Outcome::OutOfTime)).is_empty());
    /// assert_eq!(expected.compare(&StepResult::not_run(Outcome::Completed)).len(), 1);
    /// ```
    #[must_use]
    pub fn compare(&self, found: &StepResult) -> Vec<Difference> {
        let outcome = self
            .outcome
            .filter(|outcome| !outcome.admits(found.outcome))
            .map(|outcome| Difference::new("outcome", &outcome.as_str(), &found.outcome.as_str()));
        let fault = self
            .fault
            .as_ref()
            .filter(|text| {
                found
                    .fault
                    .as_ref()
                    .is_none_or(|reason| !reason.contains(text.as_str()))
            })
            .map(|text| {
                let shown = found
                    .fault
                    .as_ref()
                    .map_or_else(|| "no fault".to_owned(), |reason| format!("{reason:?}"));
                Difference::new("fault", &format!("a reason with {text:?}"), &shown)
            });
        let lines = self
            .lines
            .as_ref()
            .filter(|lines| **lines != found.lines)
            .map(|lines| Difference::new("lines", &listed(lines), &listed(&found.lines)));
        let left_out = self
            .lines_left_out
            .filter(|count| *count != found.lines_left_out)
            .map(|count| Difference::new("lines-left-out", &count, &found.lines_left_out));
        let denied = self.denied.as_ref().map_or_else(Vec::new, |denied| {
            counts("denied", denied, &found.denied, Capability::as_str)
        });
        let out_of_phase = self.out_of_phase.as_ref().map_or_else(Vec::new, |calls| {
            counts("out-of-phase", calls, &found.out_of_phase, HostCall::as_str)
        });
        [outcome, fault, lines, left_out]
            .into_iter()
            .flatten()
            .chain(denied)
            .chain(out_of_phase)
            .collect()
    }
}

/// `lines` as a report shows them.
fn listed(lines: &[Line]) -> String {
    let shown: Vec<String> = lines.iter().map(ToString::to_string).collect();
    format!("[{}]", shown.join(", "))
}

/// The differences between the counts `expected` and `found` of what `field` counts, each named
/// by `name`; what is not named is expected never to happen.
fn counts<K: Ord + Copy>(
    field: &str,
    expected: &BTreeMap<K, u64>,
    found: &BTreeMap<K, u64>,
    name: fn(K) -> &'static str,
) -> Vec<Difference> {
    let keys: BTreeSet<K> = expected.keys().chain(found.keys()).copied().collect();
    keys.into_iter()
        .filter_map(|key| {
            let wanted = expected.get(&key).copied().unwrap_or(0);
            let seen = found.get(&key).copied().unwrap_or(0);
            (wanted != seen)
                .then(|| Difference::new(format!("{field}.{}", name(key)), &wanted, &seen))
        })
        .collect()
}
