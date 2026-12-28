//! Tests of an extension, run as a server would run it: the test files of `whisper extension test`,
//! what each step expects, and how what happened compares
//! (specs/024-extension-sdk/data-model.md, *Tests*; contracts/test-file.md;
//! specs/025-theme-runtime/contracts/test-file.md; specs/026-plugin-response-proposals/contracts/test-file.md;
//! specs/081-plugin-events/contracts/test-file.md; specs/027-plugin-endpoints/contracts/test-file.md;
//! specs/028-outbound-network/contracts/test-file.md; specs/029-extension-configuration/contracts/test-file.md).

mod component;
mod request;
mod service;
mod settings;
mod sitemap;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use jiff::Timestamp;

use super::{Capability, Ending, Event, EventName, HostCall, Requests};
use crate::address::Address;
use crate::content::{ContentChange, ContentKind};
use crate::feed::FeedFormat;
use crate::plugin_event::{Emission, EmitRefusal, PluginEvent};
use crate::policy::ExtensionId;
use crate::proof::SecretLabel;
use crate::proposal::{Decision, Proposal, ProposalRefusal, ScriptSources};
use crate::repository::CommitId;
use crate::service::CallRefusal;
use crate::template::Value;

pub use component::ComponentUse;
pub use request::{EndpointSent, ExpectedReply, MadeUpSecret, Replied, SignedBy};
pub use service::{MadeCall, MadeUpAnswer};
pub use settings::{GivenSettings, RefusedSetting, Unsettled};
pub use sitemap::{ExpectedSitemap, SitemapChanges};

/// A file of tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestFile {
    /// The folder of the site that a theme shows, or that a plugin reads, from the folder of the file; every file
    /// that asks for an address has it.
    pub site: Option<String>,
    /// The tests, in the order of the file, with unique names.
    pub tests: Vec<Trial>,
}

impl TestFile {
    /// The only format there is.
    pub const FORMAT: i64 = 1;

    /// Where the site of a plugin's tests is, if the file names none.
    pub const BASE: &'static str = "https://example.com/";

    /// Whether a test of this asks for an address.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.tests.iter().any(Trial::asks)
    }
}

/// One test: what the site grants, and what is sent to the extension, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trial {
    /// Its name, unique in its file.
    pub name: String,
    /// The moment of every request; every test that asks for an address or an endpoint has it.
    pub moment: Option<Timestamp>,
    /// Whether search engines are kept out of the site that a theme shows.
    pub kept_out: bool,
    /// The secrets that the plugin has, by what it calls them.
    pub secrets: BTreeMap<SecretLabel, MadeUpSecret>,
    /// What the site grants; `None` grants everything the manifest requests.
    pub grants: Option<BTreeSet<Capability>>,
    /// The addresses that the site lets scripts come from; `None` for those the manifest wants.
    pub scripts: Option<ScriptSources>,
    /// The settings that the site gives, those for every test of the file among them.
    pub settings: GivenSettings,
    /// The settings that must be refused, by their places, such as `rates[1].country`; a test with any has
    /// no steps.
    pub refused_settings: BTreeSet<String>,
    /// What the start invocation must give, for a module that has one.
    pub start: Option<Expectation>,
    /// The steps, in order.
    pub steps: Vec<Step>,
    /// A use of the plugin's components, instead of steps (specs/036-content-components contracts/sdk.md).
    pub component: Option<ComponentUse>,
}

impl Trial {
    /// Whether a step of this asks for an address.
    #[must_use]
    pub fn asks(&self) -> bool {
        let asks = |step: &Step| matches!(step.sent, Sent::Get(_));
        self.steps.iter().any(asks)
    }

    /// Whether a step of this writes the sitemap.
    #[must_use]
    pub fn writes_sitemap(&self) -> bool {
        self.steps.iter().any(|step| step.sent == Sent::Sitemap)
    }

    /// Whether a step of this is a request to an endpoint.
    #[must_use]
    pub fn calls(&self) -> bool {
        let calls = |step: &Step| matches!(step.sent, Sent::Endpoint(_));
        self.steps.iter().any(calls)
    }

    /// What the site grants, when the manifest requests `requests`.
    #[must_use]
    pub fn granted(&self, requests: &Requests) -> BTreeSet<Capability> {
        self.grants
            .clone()
            .unwrap_or_else(|| requests.keys().copied().collect())
    }
}

/// What is sent to the extension, and what it must give.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The address of the item that the page shows, of a file that names a site.
    pub shows: Option<String>,
    /// What is sent.
    pub sent: Sent,
    /// What services do with the calls that follow from it, in order for each service.
    pub services: Vec<MadeUpAnswer>,
    /// What it must give.
    pub expect: Expectation,
}

impl Step {
    /// What of this does not hold for `found`: what it expects, and that each call has its answer and each
    /// answer its call.
    #[must_use]
    pub fn compare(&self, found: &StepResult) -> Vec<Difference> {
        let mut all = self.expect.compare(found);
        all.extend(service::compare(&self.services, &found.calls));
        all
    }
}

/// What a step sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// An event, with its inputs, which also name it.
    Event(Inputs),
    /// An event of another plugin, which is not there itself.
    PluginEvent {
        /// The event, as the extension is told of it.
        event: PluginEvent,
        /// The event of the host during which it was emitted.
        during: EventName,
    },
    /// A visitor's request for a page, which a theme answers.
    Get(Get),
    /// A request to an endpoint of the plugin.
    Endpoint(EndpointSent),
    /// The questions about the sitemap of the site, as when a server writes it.
    Sitemap,
    /// What the extension says that crawlers may not read, which asks its code nothing.
    Robots,
}

/// A visitor's request for a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Get {
    /// The path, and the query after its `?` if there is one.
    pub address: String,
    /// The headers, any of them; the host passes only its own list.
    pub headers: BTreeMap<String, String>,
    /// What plugins propose for the answer, each with its plugin, in the order of the plugins.
    pub proposals: Vec<(ExtensionId, Proposal)>,
}

impl Get {
    /// The path and the query of the address.
    ///
    /// ```
    /// use domain::extension::trial::Get;
    ///
    /// let get = Get { address: "/about/?q=a".to_owned(), ..Get::default() };
    /// assert_eq!(get.parts(), ("/about/", Some("q=a")));
    /// ```
    #[must_use]
    pub fn parts(&self) -> (&str, Option<&str>) {
        parts(&self.address)
    }
}

/// The path of `address`, and the query after its `?` if there is one.
fn parts(address: &str) -> (&str, Option<&str>) {
    address
        .split_once('?')
        .map_or((address, None), |(path, query)| (path, Some(query)))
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
        /// The format of the feed that it is for, if it is for one.
        feed: Option<FeedFormat>,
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
        /// The format of the feed that it answers for, if it does for one.
        feed: Option<FeedFormat>,
        /// The headers, any of them; the host passes only its own list.
        headers: BTreeMap<String, String>,
    },
    /// `response.sent`.
    Sent {
        /// The status.
        status: u16,
        /// The format of the feed that it answered for, if it did for one.
        feed: Option<FeedFormat>,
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
    /// `content.changed`.
    Changed {
        /// What visitors find different: as many as one event tells, of which a test sends one.
        changes: Vec<ContentChange>,
    },
}

impl Inputs {
    /// The status of a response when a test does not give one.
    pub const STATUS: u16 = 200;

    /// The inputs of `name` when a test gives none (contracts/test-file.md). For an event that no step can
    /// send, which is none of [`EventName::SENT`], they are those of `system.started`.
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
                feed: None,
                headers: BTreeMap::new(),
            },
            EventName::ContentResolved => Self::Content {
                kind: ContentKind::Post,
                address: "/".to_owned(),
            },
            EventName::ResponseAnswering => Self::Answering {
                status: Self::STATUS,
                feed: None,
                headers: BTreeMap::new(),
            },
            EventName::ResponseSent => Self::Sent {
                status: Self::STATUS,
                feed: None,
                bytes: 0,
                complete: true,
                milliseconds: 0,
            },
            EventName::SystemStarted | EventName::SitemapEntries | EventName::SitemapAdditions => {
                Self::Started { commit }
            }
            EventName::SystemStopping => Self::Stopping { commit },
            EventName::ContentChanged => Self::Changed {
                changes: vec![ContentChange::published(ContentKind::Post, Address::home())],
            },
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
            Self::Changed { .. } => EventName::ContentChanged,
        }
    }

    /// The path that the visitor asked for, as far as the event tells it.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            Self::Request { path, .. } => path,
            Self::Content { address, .. } => address,
            _ => "",
        }
    }

    /// Whether the page is made when the event comes, so that no plugin can propose another answer.
    #[must_use]
    pub const fn page_is_made(&self) -> bool {
        !matches!(self, Self::Request { .. } | Self::Content { .. })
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
                feed,
                headers,
            } => Event::request(method, path, query.as_deref(), *feed, &pairs(headers)),
            Self::Content { kind, address } => Event::content(kind, address),
            Self::Answering {
                status,
                feed,
                headers,
            } => Event::answering(*status, *feed, &pairs(headers)),
            Self::Sent {
                status,
                feed,
                bytes,
                complete,
                milliseconds,
            } => Event::sent(*status, *feed, *bytes, *complete, *milliseconds),
            Self::Started { commit } => Event::started(commit),
            Self::Stopping { commit } => Event::stopping(commit),
            Self::Changed { changes } => Event::only_part(changes),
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
    /// It reached the limit of its processor time.
    OutOfTime,
    /// It was not done in time by the clock, as the computer was busy.
    Overdue,
    /// Either limit: only expected, never found, so that a test gives the same result on every
    /// machine (research R13).
    OverBudget,
    /// It came to its end, and its answer cannot be used (specs/025-theme-runtime).
    BadAnswer,
    /// There was no free place for it.
    Busy,
    /// It used up what the sender of an event left for it (specs/081-plugin-events FR-019).
    UsedUp,
    /// The extension was not loaded: a required capability is not granted, or its start failed.
    NotLoaded,
    /// The manifest does not subscribe to the event.
    NotSubscribed,
    /// It is in quarantine.
    Quarantined,
    /// The host answers the address itself, such as with a redirect or a file (specs/025-theme-runtime), or
    /// as nothing of the plugin answers there (specs/027-plugin-endpoints).
    NotCalled,
    /// The endpoint needs a secret that is not there.
    NoSecret,
    /// The message is larger than the endpoint takes.
    TooLarge,
    /// The request has no right proof.
    Unproven,
}

impl Outcome {
    /// Every outcome.
    pub const ALL: &'static [Self] = &[
        Self::Completed,
        Self::Fault,
        Self::OutOfWork,
        Self::OutOfTime,
        Self::Overdue,
        Self::OverBudget,
        Self::BadAnswer,
        Self::Busy,
        Self::UsedUp,
        Self::NotLoaded,
        Self::NotSubscribed,
        Self::Quarantined,
        Self::NotCalled,
        Self::NoSecret,
        Self::TooLarge,
        Self::Unproven,
    ];

    /// The name in test files and reports.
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
            Ending::Overdue => Self::Overdue,
            Ending::BadAnswer { .. } => Self::BadAnswer,
            Ending::Busy => Self::Busy,
            Ending::UsedUp => Self::UsedUp,
        }
    }

    /// Whether `found` is what this expects.
    #[must_use]
    pub fn admits(self, found: Self) -> bool {
        self == found
            || (self == Self::OverBudget
                && matches!(found, Self::OutOfWork | Self::OutOfTime | Self::UsedUp))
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

/// A line that the extension wrote.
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
#[derive(Clone, Debug, Default, PartialEq)]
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
    /// Every proposal of it that is taken, in order.
    pub proposals: Option<Vec<Proposal>>,
    /// How often a proposal of it is refused for each reason; those not named, never.
    pub refused: Option<BTreeMap<ProposalRefusal, u64>>,
    /// Every event that it emits and that is taken, in order.
    pub emitted: Option<Vec<Emission>>,
    /// How often an event of it is refused for each reason; those not named, never.
    pub not_emitted: Option<BTreeMap<EmitRefusal, u64>>,
    /// How often a call of it to a service is refused for each reason; those not named, never.
    pub refused_calls: Option<BTreeMap<CallRefusal, u64>>,
    /// What becomes of each proposal that a theme gets, in order.
    pub decisions: Option<Vec<Decision>>,
    /// What a theme answers.
    pub answer: ExpectedAnswer,
    /// What an endpoint answers.
    pub reply: ExpectedReply,
    /// What it decides about the sitemap.
    pub sitemap: ExpectedSitemap,
    /// Every line that robots.txt has because of it, in order.
    pub robots: Option<Vec<String>>,
}

/// What a theme must answer. Only what is given is compared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExpectedAnswer {
    /// The route, as the manifest has it without its method.
    pub route: Option<String>,
    /// The status.
    pub status: Option<u16>,
    /// The template.
    pub template: Option<String>,
    /// The theme that the template is from, as `publisher/name`: the one that is tested, or its parent.
    pub theme: Option<String>,
    /// The names of templates that are tried, in order, up to the one that is used.
    pub tried: Option<Vec<String>>,
    /// The values of these headers, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// The values at these places in what the template got, such as `post.title`.
    pub context: BTreeMap<String, Value>,
    /// Texts that are in the page.
    pub page: Vec<String>,
    /// Texts that are not in the page.
    pub page_without: Vec<String>,
    /// The address that a redirect leads to.
    pub redirect: Option<String>,
    /// Whether it is the built-in feed.
    pub built_in: Option<bool>,
    /// The addresses of the pages of the entries of a feed, in order.
    pub entries: Option<Vec<String>>,
}

/// What a theme answered: a page, or a redirect.
#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    /// The route, as the manifest has it without its method.
    pub route: String,
    /// The status.
    pub status: u16,
    /// The headers of the page, by their names in lower case, but for those that every answer has.
    pub headers: BTreeMap<String, String>,
    /// The template, and what it got.
    pub template: Option<(String, Value)>,
    /// The theme that the template is from.
    pub theme: Option<String>,
    /// The names of templates that were tried, in order, up to the one that was used; empty without one.
    pub tried: Vec<String>,
    /// The page.
    pub page: Option<String>,
    /// The address that a redirect leads to.
    pub redirect: Option<String>,
    /// Whether it is the built-in feed, as the theme has no route for it.
    pub built_in: bool,
    /// The addresses of the pages of its entries, in order, if it is a feed.
    pub entries: Option<Vec<String>>,
}

/// What came of one step, as reports show it.
#[derive(Clone, Debug, PartialEq)]
pub struct StepResult {
    /// How it came out.
    pub outcome: Outcome,
    /// The reason of a fault, why an answer cannot be used, or what is wrong with a proof or a secret.
    pub fault: Option<String>,
    /// The lines that the extension wrote.
    pub lines: Vec<Line>,
    /// How many more it wanted to write than it may.
    pub lines_left_out: u64,
    /// How often it was denied each capability.
    pub denied: BTreeMap<Capability, u64>,
    /// How often it made each call that its phase does not allow.
    pub out_of_phase: BTreeMap<HostCall, u64>,
    /// Its proposals that were taken, in order; none unless it came to its end.
    pub proposals: Vec<Proposal>,
    /// How often a proposal of it was refused for each reason.
    pub refused: BTreeMap<ProposalRefusal, u64>,
    /// The events that it emitted and that were taken, in order; none unless it came to its end. Nobody is
    /// told of them.
    pub emitted: Vec<Emission>,
    /// How often an event of it was refused for each reason.
    pub not_emitted: BTreeMap<EmitRefusal, u64>,
    /// How often a call of it to a service was refused for each reason.
    pub refused_calls: BTreeMap<CallRefusal, u64>,
    /// The calls to services that follow from the step, in order.
    pub calls: Vec<MadeCall>,
    /// What became of each proposal that a theme got, in order.
    pub decisions: Vec<Decision>,
    /// The units of work that it did.
    pub work: u64,
    /// What a theme answered; `None` for an event, and when it gave no answer that can be used.
    pub answer: Option<Answered>,
    /// What a request to an endpoint was answered; `None` for any other step.
    pub reply: Option<Replied>,
    /// What it decided about the sitemap; `None` for any other step.
    pub sitemap: Option<SitemapChanges>,
    /// The lines that robots.txt has because of it: first those for all crawlers, and then for each crawler with a
    /// name its `User-agent` and its own; `None` for any other step.
    pub robots: Option<Vec<String>>,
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
            proposals: Vec::new(),
            refused: BTreeMap::new(),
            emitted: Vec::new(),
            not_emitted: BTreeMap::new(),
            refused_calls: BTreeMap::new(),
            calls: Vec::new(),
            decisions: Vec::new(),
            work: 0,
            answer: None,
            reply: None,
            sitemap: None,
            robots: None,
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
        let proposals = self
            .proposals
            .as_ref()
            .filter(|proposals| **proposals != found.proposals)
            .map(|proposals| {
                let shown =
                    |all: &[Proposal]| in_brackets(all.iter().map(|one| one.to_json().to_string()));
                Difference::new("proposals", &shown(proposals), &shown(&found.proposals))
            });
        let refused = self.refused.as_ref().map_or_else(Vec::new, |reasons| {
            counts("refused", reasons, &found.refused, ProposalRefusal::as_str)
        });
        let events = self.compare_events(found);
        let refused_calls = self
            .refused_calls
            .as_ref()
            .map_or_else(Vec::new, |reasons| {
                let found = &found.refused_calls;
                counts("refused_calls", reasons, found, CallRefusal::as_str)
            });
        let decisions = self
            .decisions
            .as_ref()
            .filter(|decisions| **decisions != found.decisions)
            .map(|decisions| {
                let shown =
                    |all: &[Decision]| in_brackets(all.iter().map(|one| one.as_str().to_owned()));
                Difference::new("decisions", &shown(decisions), &shown(&found.decisions))
            });
        [outcome, fault, lines, left_out]
            .into_iter()
            .flatten()
            .chain(denied)
            .chain(out_of_phase)
            .chain(proposals)
            .chain(refused)
            .chain(events)
            .chain(refused_calls)
            .chain(decisions)
            .chain(self.answer.compare(found.answer.as_ref()))
            .chain(self.reply.compare(found.reply.as_ref()))
            .chain(self.sitemap.compare(found.sitemap.as_ref()))
            .chain(self.compare_robots(found))
            .collect()
    }

    /// What of this does not hold for the lines of robots.txt that `found` has.
    fn compare_robots(&self, found: &StepResult) -> Option<Difference> {
        let found = found.robots.as_deref().unwrap_or_default();
        let expected = self.robots.as_ref().filter(|lines| **lines != found)?;
        let shown = |all: &[String]| in_brackets(all.iter().map(|line| format!("{line:?}")));
        Some(Difference::new("robots", &shown(expected), &shown(found)))
    }

    /// What of this does not hold for the events that `found` emitted.
    fn compare_events(&self, found: &StepResult) -> Vec<Difference> {
        let shown = |all: &[Emission]| in_brackets(all.iter().map(|one| one.to_json().to_string()));
        let emitted = self
            .emitted
            .as_ref()
            .filter(|emitted| **emitted != found.emitted)
            .map(|emitted| Difference::new("emitted", &shown(emitted), &shown(&found.emitted)));
        let not_emitted = self.not_emitted.as_ref().map_or_else(Vec::new, |reasons| {
            counts(
                "not_emitted",
                reasons,
                &found.not_emitted,
                EmitRefusal::as_str,
            )
        });
        emitted.into_iter().chain(not_emitted).collect()
    }
}

impl ExpectedAnswer {
    /// What of this does not hold for `found`, in the order of the fields.
    fn compare(&self, found: Option<&Answered>) -> Vec<Difference> {
        let route = found.map(|found| found.route.clone());
        let status = found.map(|found| found.status);
        let template = found.and_then(|found| found.template.as_ref());
        let redirect = found.and_then(|found| found.redirect.clone());
        let page = found.and_then(|found| found.page.as_deref());
        let headers = self.headers.iter().filter_map(|(name, expected)| {
            let value = found.and_then(|found| found.headers.get(name));
            differs(format!("headers.{name}"), Some(expected), value)
        });
        let context = self.context.iter().filter_map(|(path, expected)| {
            let value = template.and_then(|(_, context)| at(context, path));
            let field = format!("context.{path}");
            differs(field, Some(&shown(expected)), value.map(shown).as_ref())
        });
        let there = self
            .page
            .iter()
            .filter(|text| page.is_none_or(|page| !page.contains(text.as_str())))
            .map(|text| {
                let near = page.map_or_else(|| NO_PAGE.to_owned(), |page| nearest(page, text));
                Difference::new("page", &format!("a page with {text:?}"), &near)
            });
        let not_there = self
            .page_without
            .iter()
            .filter(|text| page.is_none_or(|page| page.contains(text.as_str())))
            .map(|text| {
                let near = page.map_or_else(|| NO_PAGE.to_owned(), |page| nearest(page, text));
                Difference::new("page-without", &format!("a page without {text:?}"), &near)
            });
        [
            differs("route", self.route.as_ref(), route.as_ref()),
            differs("status", self.status.as_ref(), status.as_ref()),
            differs(
                "template",
                self.template.as_ref(),
                template.map(|(name, _)| name),
            ),
            differs(
                "theme",
                self.theme.as_ref(),
                found.and_then(|found| found.theme.as_ref()),
            ),
            differs(
                "tried",
                self.tried.as_deref().map(texts).as_ref(),
                found.map(|found| texts(&found.tried)).as_ref(),
            ),
        ]
        .into_iter()
        .flatten()
        .chain(headers)
        .chain(context)
        .chain(there)
        .chain(not_there)
        .chain(differs(
            "redirect",
            self.redirect.as_ref(),
            redirect.as_ref(),
        ))
        .chain(differs(
            "built_in",
            self.built_in.as_ref(),
            found.map(|found| &found.built_in),
        ))
        .chain(differs(
            "entries",
            self.entries.as_deref().map(texts).as_ref(),
            found
                .and_then(|found| found.entries.as_deref())
                .map(texts)
                .as_ref(),
        ))
        .collect()
    }
}

/// What a difference shows when there is no page.
const NO_PAGE: &str = "no page";

/// The difference of `field`, when something is `expected` and is not what was `found`.
fn differs<T: fmt::Display + PartialEq>(
    field: impl Into<String>,
    expected: Option<&T>,
    found: Option<&T>,
) -> Option<Difference> {
    expected
        .filter(|expected| found != Some(expected))
        .map(|expected| match found {
            Some(found) => Difference::new(field, expected, found),
            None => Difference::new(field, expected, &"nothing"),
        })
}

/// The value at `path` in `context`: names of fields and positions in lists, joined by `.`.
fn at<'a>(context: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(context, Value::part)
}

/// `value` as a difference shows it: HTML as its text.
fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("{text:?}"),
        Value::Html(html) => format!("{:?}", html.as_str()),
        Value::Integer(number) => number.to_string(),
        Value::Decimal(number) => number.get().to_string(),
        Value::Bool(whether) => whether.to_string(),
        Value::List(items) => format!("a list of {}", items.len()),
        Value::Fields(_) => "named values".to_owned(),
    }
}

/// The most characters of a page that a difference shows.
const NEAR: usize = 200;

/// The part of `page` around the longest beginning of `text` that is in it, or its own beginning.
fn nearest(page: &str, text: &str) -> String {
    let ends = text.char_indices().map(|(at, _)| at).rev();
    let place = std::iter::once(text.len())
        .chain(ends)
        .find_map(|end| text.get(..end).and_then(|start| page.find(start)))
        .unwrap_or_default();
    let before = page.get(..place).map_or(0, |before| before.chars().count());
    let skipped = before.saturating_sub(NEAR / 4);
    let part: String = page.chars().skip(skipped).take(NEAR).collect();
    format!("{part:?}")
}

/// `lines` as a report shows them.
fn listed(lines: &[Line]) -> String {
    in_brackets(lines.iter().map(ToString::to_string))
}

/// `all` as a report shows them.
fn texts(all: &[String]) -> String {
    in_brackets(all.iter().map(|one| format!("{one:?}")))
}

/// `items` as a list.
fn in_brackets(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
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
