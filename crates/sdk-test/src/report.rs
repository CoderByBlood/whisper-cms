//! What `whisper extension test` reported.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::Value;

use crate::process::Error;

/// How a step came out, or what it is expected to (contracts/test-file.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// It came to its end.
    Completed,
    /// It did something that WebAssembly or the host interface does not allow.
    Fault,
    /// It reached the limit of its work.
    OutOfWork,
    /// It reached the limit of its processor time.
    OutOfTime,
    /// It was not done in time by the clock, as the computer was busy.
    Overdue,
    /// Either limit. Only expected, never reported, so that a test gives the same result on every
    /// machine.
    OverBudget,
    /// A theme answered something that is no answer.
    BadAnswer,
    /// There was no free place for it.
    Busy,
    /// It used up what the sender of an event left for it.
    UsedUp,
    /// The plugin was not loaded: a required capability is not granted, or its start failed.
    NotLoaded,
    /// The manifest does not subscribe to the event.
    NotSubscribed,
    /// It is in quarantine.
    Quarantined,
    /// The host answers the address itself, such as a redirect, without the theme, or nothing of the plugin
    /// answers there.
    NotCalled,
    /// The endpoint needs a secret that the test does not give, or that is none of its kind.
    NoSecret,
    /// The message is larger than the endpoint takes.
    TooLarge,
    /// The request has no right proof.
    Unproven,
}

impl Outcome {
    /// The name in test files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Fault => "fault",
            Self::OutOfWork => "out-of-work",
            Self::OutOfTime => "out-of-time",
            Self::Overdue => "overdue",
            Self::OverBudget => "over-budget",
            Self::BadAnswer => "bad-answer",
            Self::Busy => "busy",
            Self::UsedUp => "used-up",
            Self::NotLoaded => "not-loaded",
            Self::NotSubscribed => "not-subscribed",
            Self::Quarantined => "quarantined",
            Self::NotCalled => "not-called",
            Self::NoSecret => "no-secret",
            Self::TooLarge => "too-large",
            Self::Unproven => "unproven",
        }
    }
}

/// How much a line matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// For the plugin's developers.
    Debug,
    /// What happens.
    Info,
    /// What should be looked at.
    Warning,
    /// What went wrong.
    Error,
}

impl Level {
    /// The name in test files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// A line that the plugin wrote.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Line {
    /// How much it matters.
    pub level: Level,
    /// What it says.
    pub text: String,
}

/// Something that a step gave other than expected.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Difference {
    /// What, such as `outcome` or `denied.log`.
    pub field: String,
    /// What was expected.
    pub expected: String,
    /// What was found.
    pub found: String,
}

/// What a theme answered.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Answer {
    /// The target of the route that answered, such as `post`.
    pub route: String,
    /// The status.
    pub status: u16,
    /// The headers of the page, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// The template of the page; `None` for a redirect.
    pub template: Option<String>,
    /// Where it sends the visitor; `None` for a page.
    pub redirect: Option<String>,
    /// Whether it is the built-in feed, as the theme has no route for it.
    pub built_in: bool,
    /// The addresses of the pages of its entries, in order, if it is a feed.
    pub entries: Option<Vec<String>>,
}

/// What a request to an endpoint was answered. A page of the server's own has only its status here.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Reply {
    /// The status.
    pub status: u16,
    /// The type of the content, without its character set.
    #[serde(rename = "type")]
    pub content_type: Option<String>,
    /// The headers, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// Where it sends the caller.
    pub redirect: Option<String>,
    /// The content; `None` when it is no text.
    pub content: Option<String>,
    /// How large the content is.
    pub bytes: u64,
}

/// A call to a service that the plugin made. Nothing of it left the computer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Called {
    /// The service.
    pub host: String,
    /// The method.
    pub method: String,
    /// The path, with the query.
    pub path: String,
    /// Whether the handler of an endpoint waited for it.
    pub waited: bool,
    /// What came of it: `answered`, or how it failed, such as `timed-out`.
    pub outcome: String,
}

/// What the extension decided about the sitemap: addresses from the `/` after the host.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Sitemap {
    /// Those that are in the sitemap because of it.
    pub adds: Vec<String>,
    /// Those that are not in the sitemap because of it.
    pub leaves_out: Vec<String>,
    /// Those that it adds and that are not in the sitemap.
    pub not_added: Vec<NotAdded>,
}

/// An address that the extension adds and that is not in the sitemap.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NotAdded {
    /// The address, as the extension wrote it.
    pub address: String,
    /// Why, such as `nothing`, when visitors find nothing there.
    pub reason: String,
}

/// What came of one step: the start, an event, or an address.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StepResult {
    /// 0 for the start, then the step's number from 1.
    pub step: u32,
    /// The event sent, one of another plugin by its full name, `get` for an address, `call` for a
    /// request to an endpoint, `sitemap`, `robots`, or `start`.
    pub send: String,
    /// How it came out.
    pub outcome: Outcome,
    /// The reason of a fault, or why a request to an endpoint is refused.
    pub fault: Option<String>,
    /// The units of work that it did.
    pub work: u64,
    /// The lines that it wrote.
    pub lines: Vec<Line>,
    /// How many more it wanted to write than it may.
    pub lines_left_out: u64,
    /// How often it was denied each capability.
    pub denied: BTreeMap<String, u64>,
    /// How often it made each host call that its phase does not allow.
    pub out_of_phase: BTreeMap<String, u64>,
    /// Its proposals that were taken, in order, each as JSON.
    pub proposals: Vec<Value>,
    /// How often a proposal of it was refused for each reason.
    pub refused: BTreeMap<String, u64>,
    /// The events that it emitted and that were taken, in order, each as `{"event":…,"values":{…}}`.
    pub emitted: Vec<Value>,
    /// How often an event of it was refused for each reason.
    pub not_emitted: BTreeMap<String, u64>,
    /// What became of each proposal that a theme got, in order.
    pub decisions: Vec<String>,
    /// What differs from what it expects.
    pub differences: Vec<Difference>,
    /// The address that the theme was asked for.
    pub get: Option<String>,
    /// What the theme answered to it, if it did.
    pub answer: Option<Answer>,
    /// The address of the request to an endpoint, below the plugin's own.
    pub call: Option<String>,
    /// What that request was answered.
    pub reply: Option<Reply>,
    /// How often a call of it to a service was refused for each reason.
    pub refused_calls: BTreeMap<String, u64>,
    /// The calls to services that follow from the step, in order.
    pub calls: Vec<Called>,
    /// What it decided about the sitemap, for a step that writes it.
    pub sitemap: Option<Sitemap>,
    /// The lines that robots.txt has because of it, for a step that asks for them.
    pub robots: Option<Vec<String>>,
}

/// A setting of a test for which a server would not load the extension.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RefusedSetting {
    /// Which, and which part of it, such as `rates[1].country`; `*` when the values are too large together.
    pub setting: String,
    /// Why, without its value.
    pub message: String,
}

/// What came of a test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    name: String,
    passed: bool,
    steps: Vec<StepResult>,
    refused_settings: Vec<RefusedSetting>,
    differences: Vec<Difference>,
}

/// A report of `whisper extension test` on one test: one file with one test.
#[derive(Deserialize)]
struct Tested {
    files: [TestedFile; 1],
}

#[derive(Deserialize)]
struct TestedFile {
    tests: [TestedTest; 1],
}

#[derive(Deserialize)]
struct TestedTest {
    name: String,
    passed: bool,
    steps: Vec<StepResult>,
    refused_settings: Vec<RefusedSetting>,
    differences: Vec<Difference>,
}

impl Report {
    /// The report of the one test that `json`, the JSON report of `whisper extension test`, has.
    pub(crate) fn of(json: &[u8]) -> Result<Self, Error> {
        serde_json::from_slice::<Tested>(json)
            .map(
                |Tested {
                     files: [TestedFile { tests: [test] }],
                 }| Self {
                    name: test.name,
                    passed: test.passed,
                    steps: test.steps,
                    refused_settings: test.refused_settings,
                    differences: test.differences,
                },
            )
            .map_err(|error| Error::Unreadable {
                reason: error.to_string(),
            })
    }

    /// The test's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether every expectation held.
    #[must_use]
    pub const fn passed(&self) -> bool {
        self.passed
    }

    /// The steps: the start first, for a module that has one.
    #[must_use]
    pub fn steps(&self) -> &[StepResult] {
        &self.steps
    }

    /// The settings that were refused, for which there are no steps.
    #[must_use]
    pub fn refused_settings(&self) -> &[RefusedSetting] {
        &self.refused_settings
    }

    /// What differs from the settings that the test expects to be refused.
    #[must_use]
    pub fn differences(&self) -> &[Difference] {
        &self.differences
    }

    /// The report for people, as `whisper extension test` writes it.
    #[must_use]
    pub fn human(&self) -> String {
        let mark = if self.passed { "ok  " } else { "FAIL" };
        let mut text = format!("  {mark}  {}\n", self.name);
        let mut differs = |of: &str,
                           Difference {
                               field,
                               expected,
                               found,
                           }: &Difference| {
            let _ = writeln!(
                text,
                "        {of}{field}: expected {expected}, found {found}"
            );
        };
        for difference in &self.differences {
            differs("", difference);
        }
        for step in &self.steps {
            let name = if step.step == 0 {
                "start".to_owned()
            } else {
                let asked = step.get.as_ref().map(|address| format!("GET {address}"));
                format!(
                    "step {} ({})",
                    step.step,
                    asked.as_ref().unwrap_or(&step.send)
                )
            };
            for difference in &step.differences {
                differs(&format!("{name} "), difference);
            }
        }
        text
    }

    /// Panics with the report for people unless every expectation held: for `#[test]`.
    ///
    /// # Panics
    ///
    /// When the test failed.
    pub fn assert_passed(&self) {
        assert!(self.passed, "the test failed:\n{}", self.human());
    }
}
