//! The test files of extensions (specs/024-extension-sdk/contracts/test-file.md,
//! specs/025-theme-runtime/contracts/test-file.md,
//! specs/026-plugin-response-proposals/contracts/test-file.md,
//! specs/081-plugin-events/contracts/test-file.md,
//! specs/027-plugin-endpoints/contracts/test-file.md,
//! specs/028-outbound-network/contracts/test-file.md,
//! specs/029-extension-configuration/contracts/test-file.md,
//! specs/036-content-components/contracts/sdk.md,
//! specs/038-sitemaps-discovery/contracts/sdk.md): TOML read into a [`TestFile`], with every problem
//! at its line and column.

mod services;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use application::components::PROBLEMS;
use application::configuration::{Key, Node, Position, ProblemCode, Value};
use application::extensions::trial_settings;
use domain::address::{Address, RequestPath};
use domain::configuration::BaseAddress;
use domain::content::{ContentChange, ContentDate, ContentKind, TypeSlug};
use domain::discovery::NotAdded;
use domain::extension::trial::{
    ComponentUse, EndpointSent, Expectation, ExpectedAnswer, ExpectedReply, ExpectedSitemap, Get,
    GivenSettings, Inputs, Level, Line, MadeUpSecret, Outcome, Sent, SignedBy, Step, TestFile,
    Trial,
};
use domain::extension::{Capability, Event, EventName, ExtensionKind, HostCall, Manifest};
use domain::feed::FeedFormat;
use domain::media::{Library, LibraryName, LibrarySource, SourceValue};
use domain::plugin_event::{
    Declaration, Emission, EmitRefusal, EventShape, LocalEventName, PluginEventName, ValueName,
};
use domain::policy::ExtensionId;
use domain::proof::SecretLabel;
use domain::proposal::{Decision, Proposal, ProposalRefusal, ProposalRules, ScriptSources};
use domain::repository::CommitId;
use domain::service::CallRefusal;
use domain::setting::SettingName;
use domain::template::{Decimal, Value as Shown};
use jiff::Timestamp;
use serde_json::Value as Json;

use crate::parse::parse;

/// What is wrong with a test file, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFileProblem {
    /// Where.
    pub position: Position,
    /// What, for people.
    pub message: String,
}

impl fmt::Display for TestFileProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Position { line, column } = self.position;
        write!(f, "{line}:{column}: {}", self.message)
    }
}

/// What plugins propose for a page of a site, as a test file has it.
#[derive(Clone, Copy, Debug)]
pub struct WrittenProposal<'a> {
    /// The folder of the site, as the file has it.
    pub site: &'a str,
    /// The path that is asked for.
    pub path: &'a str,
    /// Whether the page is already made when it is proposed.
    pub made: bool,
    /// The proposal.
    pub json: &'a Json,
}

/// Reads `text` as a test file of the extension that `manifest` describes. `load` gives the content of a
/// file that a step names, by its path from the folder of the test file, or says why not. `check` reads a proposal for
/// a page of a site with the rules of that site, and gives `None` when that site cannot be read, which
/// is no problem of the file.
///
/// # Errors
///
/// Every problem of the file, in the order of their positions: what is not TOML, a key that is
/// not in the contracts or not valid for its step's event, a value of the wrong type or
/// out of its range, a `format` other than 1, two tests of the same name, an unknown event, a
/// grant that the manifest does not request, and a proposal that a server would refuse.
pub fn test_file(
    text: &str,
    manifest: &Manifest,
    load: impl FnMut(&str) -> Result<Vec<u8>, String>,
    check: impl FnMut(&WrittenProposal<'_>) -> Option<Result<Proposal, ProposalRefusal>>,
) -> Result<TestFile, Vec<TestFileProblem>> {
    let root = parse(text).map_err(|errors| {
        errors
            .into_iter()
            .map(|(position, message)| TestFileProblem { position, message })
            .collect::<Vec<_>>()
    })?;
    let mut reader = Reader {
        manifest,
        load,
        check,
        site: String::new(),
        settings: Vec::new(),
        secrets: BTreeSet::new(),
        observes: false,
        problems: Vec::new(),
    };
    let file = reader.file(&root);
    let mut problems = reader.problems;
    if problems.is_empty() {
        Ok(file)
    } else {
        problems.sort_by_key(|problem| problem.position);
        Err(problems)
    }
}

/// The keys of a test of a component, and what it expects.
const COMPONENT_KEYS: [&str; 4] = ["name", "library", "component", "expect"];
/// The name of the library of a test.
const LIBRARY: &str = "test";
const SHOWN_KEYS: [&str; 2] = ["html", "problems"];

/// The keys of a file, a test, and an expectation.
const FILE_KEYS: [&str; 4] = ["format", "site", "settings", "test"];
const TEST_KEYS: [&str; 11] = [
    "name",
    "moment",
    "kept_out",
    "secrets",
    "grants",
    "scripts",
    "settings",
    "refused_settings",
    "start",
    "step",
    "component",
];
const EXPECT_KEYS: [&str; 6] = [
    "outcome",
    "fault",
    "lines",
    "lines-left-out",
    "denied",
    "out-of-phase",
];
/// What only a step that sends an event expects as well.
const EVENT_KEYS: [&str; 5] = [
    "proposals",
    "refused",
    "emitted",
    "not_emitted",
    "refused_calls",
];
/// What only a step that asks for an address expects as well.
const ANSWER_KEYS: [&str; 13] = [
    "route",
    "status",
    "template",
    "theme",
    "tried",
    "headers",
    "context",
    "page",
    "page-without",
    "redirect",
    "built_in",
    "entries",
    "decisions",
];

/// What a step that calls an endpoint has, and what it expects as well.
const CALL_KEYS: [&str; 9] = [
    "call",
    "method",
    "headers",
    "message",
    "message_file",
    "sign",
    "signed_at",
    "services",
    "expect",
];
const REPLY_KEYS: [&str; 9] = [
    "status",
    "type",
    "headers",
    "redirect",
    "content",
    "content_file",
    "emitted",
    "not_emitted",
    "refused_calls",
];

/// What only a step that writes the sitemap expects as well.
const SITEMAP_KEYS: [&str; 3] = ["adds", "leaves_out", "not_added"];

/// The inputs of `event`.
const fn inputs_of(event: EventName) -> &'static [&'static str] {
    match event {
        EventName::RequestReceived => &["method", "path", "query", "feed", "headers"],
        EventName::ContentResolved => &["kind", "address"],
        EventName::ResponseAnswering => &["status", "feed", "headers"],
        EventName::ResponseSent => &["status", "feed", "bytes", "complete", "milliseconds"],
        // No step sends those about the sitemap, so nobody asks for their inputs.
        EventName::SystemStarted
        | EventName::SystemStopping
        | EventName::SitemapEntries
        | EventName::SitemapAdditions => &["commit"],
        EventName::ContentChanged => &["changes"],
    }
}

/// The event `name`, if a step can send it.
fn sent(name: &str) -> Option<EventName> {
    EventName::named(name).filter(|event| EventName::SENT.contains(event))
}

/// Whether a handler of `event` can know which item the page shows.
const fn shows_a_page(event: EventName) -> bool {
    matches!(
        event,
        EventName::ContentResolved | EventName::ResponseAnswering
    )
}

/// The entries of `node`'s table, if it has them.
fn get<'n>(entries: &'n [(Key, Node)], name: &str) -> Option<&'n Node> {
    entries
        .iter()
        .find(|(key, _)| key.name == name)
        .map(|(_, node)| node)
}

/// `send` with what it names, if that is an event of a plugin.
fn of_a_plugin(send: &Node) -> Option<(&Node, &str)> {
    match &send.value {
        Value::String(text) if text.contains(':') => Some((send, text)),
        _ => None,
    }
}

/// `names` as a list for people: `a, b, and c`, or `nothing`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => "nothing".to_owned(),
        [one] => format!("`{one}`"),
        [rest @ .., last] => {
            let rest: Vec<String> = rest.iter().map(|one| format!("`{one}`")).collect();
            format!("{}, and `{last}`", rest.join(", "))
        }
    }
}

/// Reads a file, noting every problem.
struct Reader<'m, L, C> {
    manifest: &'m Manifest,
    /// Reads a file that a step names.
    load: L,
    /// Reads a proposal for a page of a theme.
    check: C,
    /// The folder of the site.
    site: String,
    /// The settings for every test.
    settings: Vec<(Key, Node)>,
    /// The secrets that the test gives the plugin.
    secrets: BTreeSet<SecretLabel>,
    /// Whether the site of the test lets the extension observe requests.
    observes: bool,
    problems: Vec<TestFileProblem>,
}

/// `node` as JSON, in which a date is its text.
fn json(node: &Node) -> Json {
    match &node.value {
        Value::String(text) | Value::DateTime(text) => Json::from(text.as_str()),
        Value::Integer(number) => Json::from(*number),
        Value::Float(number) if number.is_finite() => Json::from(*number),
        Value::Boolean(value) => Json::from(*value),
        Value::Array(items) => items.iter().map(json).collect(),
        Value::Table(entries) => {
            let entries = entries.iter();
            entries
                .map(|(key, node)| (key.name.clone(), json(node)))
                .collect()
        }
        // A number that is not finite; TOML has no empty value.
        _ => Json::Null,
    }
}

impl<L, C> Reader<'_, L, C>
where
    L: FnMut(&str) -> Result<Vec<u8>, String>,
    C: FnMut(&WrittenProposal<'_>) -> Option<Result<Proposal, ProposalRefusal>>,
{
    fn problem(&mut self, position: Position, message: String) {
        self.problems.push(TestFileProblem { position, message });
    }

    /// The value of `name` in `entries`, noting `missing` at `at` when there is none.
    fn required<'n>(
        &mut self,
        entries: &'n [(Key, Node)],
        name: &str,
        at: Position,
        missing: &str,
    ) -> Option<&'n Node> {
        let found = get(entries, name);
        if found.is_none() {
            self.problem(at, missing.to_owned());
        }
        found
    }

    /// The entries of `node`, which must be a table: `what` names it.
    fn table<'n>(&mut self, node: &'n Node, what: &str) -> &'n [(Key, Node)] {
        if let Value::Table(entries) = &node.value {
            entries
        } else {
            let kind = node.value.kind();
            self.problem(node.position, format!("{what} must be a table, not {kind}"));
            &[]
        }
    }

    /// The items of `node`, which must be an array: `what` names it.
    fn array<'n>(&mut self, node: &'n Node, what: &str) -> &'n [Node] {
        if let Value::Array(items) = &node.value {
            items
        } else {
            let kind = node.value.kind();
            self.problem(
                node.position,
                format!("{what} must be an array, not {kind}"),
            );
            &[]
        }
    }

    /// Notes each key of `entries` that is not one of `keys`: `what` names the table.
    fn keys(&mut self, entries: &[(Key, Node)], keys: &[&str], what: &str) {
        for (key, _) in entries {
            if !keys.contains(&key.name.as_str()) {
                let message = format!(
                    "`{}` is not a key of {what}; its keys are {}",
                    key.name,
                    listed(keys)
                );
                self.problem(key.position, message);
            }
        }
    }

    fn string(&mut self, node: &Node, what: &str) -> Option<String> {
        if let Value::String(text) = &node.value {
            Some(text.clone())
        } else {
            let kind = node.value.kind();
            self.problem(
                node.position,
                format!("{what} must be a string, not {kind}"),
            );
            None
        }
    }

    fn boolean(&mut self, node: &Node, what: &str) -> Option<bool> {
        if let Value::Boolean(value) = node.value {
            Some(value)
        } else {
            let kind = node.value.kind();
            self.problem(
                node.position,
                format!("{what} must be a boolean, not {kind}"),
            );
            None
        }
    }

    /// The integer of `node`, which must be from `least` to `most`.
    fn integer(&mut self, node: &Node, what: &str, least: i64, most: i64) -> Option<i64> {
        let Value::Integer(value) = node.value else {
            let kind = node.value.kind();
            self.problem(
                node.position,
                format!("{what} must be an integer, not {kind}"),
            );
            return None;
        };
        if (least..=most).contains(&value) {
            Some(value)
        } else {
            let range = if most == i64::MAX {
                format!("at least {least}")
            } else {
                format!("from {least} to {most}")
            };
            self.problem(
                node.position,
                format!("{what} must be {range}, not {value}"),
            );
            None
        }
    }

    /// A count, which is never negative.
    fn count(&mut self, node: &Node, what: &str) -> Option<u64> {
        self.integer(node, what, 0, i64::MAX)
            .and_then(|value| u64::try_from(value).ok())
    }

    /// A name of `names`, as `name` gives it.
    fn named<T>(
        &mut self,
        node: &Node,
        what: &str,
        names: &[&str],
        name: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        let text = self.string(node, what)?;
        let found = name(&text);
        if found.is_none() {
            let message = format!("{what} cannot be `{text}`; it is one of {}", listed(names));
            self.problem(node.position, message);
        }
        found
    }

    fn file(&mut self, root: &Node) -> TestFile {
        let entries = self.table(root, "the file");
        self.keys(entries, &FILE_KEYS, "the file");
        match get(entries, "format") {
            Some(node) => {
                let most = TestFile::FORMAT;
                self.integer(node, "`format`", most, most);
            }
            None => self.problem(root.position, "the file must say `format = 1`".to_owned()),
        }
        let Some(tests) = get(entries, "test") else {
            let message = "the file has no tests; add one with `[[test]]`".to_owned();
            self.problem(root.position, message);
            return TestFile::default();
        };
        let site = get(entries, "site").and_then(|node| self.site(node));
        self.site = site.clone().unwrap_or_default();
        if let Some(settings) = get(entries, "settings") {
            self.settings = self.table(settings, "`settings`").to_vec();
        }
        let items = self.array(tests, "`test`");
        let mut names = BTreeSet::new();
        let tests = items
            .iter()
            .map(|item| {
                let trial = self.trial(item);
                if !names.insert(trial.name.clone()) {
                    let message = format!("two tests are named `{}`", trial.name);
                    self.problem(item.position, message);
                }
                trial
            })
            .collect();
        let file = TestFile { site, tests };
        let wants = if file.asks() {
            Some("get")
        } else {
            let writes = file.tests.iter().any(Trial::writes_sitemap);
            writes.then_some("sitemap")
        };
        if let Some(step) = wants.filter(|_| get(entries, "site").is_none()) {
            let message =
                format!("a file with a `{step}` step must name the folder of its site with `site`");
            self.problem(root.position, message);
        }
        file
    }

    /// Whether the extension is a theme.
    fn theme(&self) -> bool {
        self.manifest.kind == ExtensionKind::Theme
    }

    /// The folder of the site that a theme shows, or that a plugin reads.
    fn site(&mut self, node: &Node) -> Option<String> {
        let site = self.string(node, "`site`")?;
        if site.trim().is_empty() {
            self.problem(node.position, "`site` must not be empty".to_owned());
        }
        Some(site)
    }

    /// The moment of `node`, which is `what`: a date and a time in UTC.
    fn moment(&mut self, node: &Node, what: &str) -> Option<Timestamp> {
        let moment = match &node.value {
            Value::DateTime(text) => ContentDate::parse(text).ok(),
            _ => None,
        };
        if moment.is_none() {
            let message =
                format!("`{what}` must be a date and a time in UTC, such as 2026-12-21T09:00:00Z");
            self.problem(node.position, message);
        }
        moment.map(|moment| moment.instant())
    }

    /// Whether search engines are kept out of the site of a test, as `node` says.
    fn kept_out(&mut self, node: &Node) -> bool {
        if !self.theme() {
            let message =
                "`kept_out` is for tests of themes: a plugin is not told of it".to_owned();
            self.problem(node.position, message);
        }
        self.boolean(node, "`kept_out`").unwrap_or_default()
    }

    fn trial(&mut self, node: &Node) -> Trial {
        let entries = self.table(node, "a test");
        let component = get(entries, "component");
        if component.is_some() {
            self.keys(entries, &COMPONENT_KEYS, "a test with `component`");
        } else {
            self.keys(entries, &TEST_KEYS, "a test");
        }
        let missing = "a test must have a `name`";
        let name = self
            .required(entries, "name", node.position, missing)
            .map_or_else(String::new, |name| {
                let text = self.string(name, "`name`").unwrap_or_default();
                if text.trim().is_empty() {
                    self.problem(name.position, "`name` must not be empty".to_owned());
                }
                text
            });
        if let Some(component) = component {
            return Trial {
                name,
                component: Some(ComponentUse {
                    library: get(entries, "library").and_then(|library| self.library(library)),
                    ..self.component(component, get(entries, "expect"))
                }),
                ..Trial::default()
            };
        }
        let grants = get(entries, "grants").map(|grants| self.grants(grants));
        let scripts = get(entries, "scripts").and_then(|scripts| self.scripts(scripts));
        let observing = Capability::ObserveRequests;
        self.observes = grants.as_ref().map_or_else(
            || self.manifest.capabilities.contains_key(&observing),
            |grants| grants.contains(&observing),
        );
        let start = get(entries, "start").map(|start| {
            let nothing = &Inputs::defaults(EventName::SystemStarted);
            self.expectation(start, "`start`", &EXPECT_KEYS, nothing)
        });
        let moment = get(entries, "moment").and_then(|node| self.moment(node, "moment"));
        let kept_out = get(entries, "kept_out").is_some_and(|node| self.kept_out(node));
        let secrets = get(entries, "secrets").map_or_default(|secrets| self.secrets(secrets));
        self.secrets = secrets.keys().cloned().collect();
        let steps = get(entries, "step").map_or_else(Vec::new, |steps| {
            let items = self.array(steps, "`step`");
            items.iter().map(|item| self.step(item)).collect()
        });
        let settings = self.settings(get(entries, "settings"));
        let refused_settings = get(entries, "refused_settings")
            .map_or_default(|refused| self.refused_settings(refused, entries));
        let trial = Trial {
            name,
            moment,
            kept_out,
            secrets,
            grants,
            scripts,
            settings,
            refused_settings,
            start,
            steps,
            component: None,
        };
        let timed = if trial.asks() {
            Some("a test with a `get` step")
        } else if trial.calls() {
            Some("a test with a `call` step")
        } else if trial.writes_sitemap() {
            Some("a test with a `sitemap` step")
        } else if !self.site.is_empty() && !self.theme() {
            // What visitors see of a site depends on when they look.
            Some("a test with a `site`")
        } else {
            None
        };
        if let Some(what) = timed.filter(|_| get(entries, "moment").is_none()) {
            let message = format!(
                "{what} must say when it is asked with `moment`, such as \
                 `moment = 2026-12-21T09:00:00Z`"
            );
            self.problem(node.position, message);
        }
        trial
    }

    /// The Markdown of `node`, which uses components of the plugin, and what must come of it by `expect`.
    fn component(&mut self, node: &Node, expect: Option<&Node>) -> ComponentUse {
        if self.theme() {
            let message = "`component` is only for the tests of a plugin".to_owned();
            self.problem(node.position, message);
        }
        let body = self.string(node, "`component`").unwrap_or_default();
        let entries = expect.map_or_default(|expect| self.table(expect, "`expect`"));
        self.keys(entries, &SHOWN_KEYS, "`expect` of a test with `component`");
        let html = get(entries, "html").and_then(|html| self.string(html, "`html`"));
        let problems = get(entries, "problems").map(|problems| self.component_problems(problems));
        if get(entries, "html").is_none() && problems.is_none() {
            let message = "a test with `component` must say in `expect` what visitors get, as `html`, or which \
                           `problems` there are";
            self.problem(expect.unwrap_or(node).position, message.to_owned());
        }
        ComponentUse {
            body,
            library: None,
            html,
            problems: problems.unwrap_or_default(),
        }
    }

    /// The library of a site that gives the plugin the values of `node`.
    fn library(&mut self, node: &Node) -> Option<Library> {
        let Some(provider) = self.manifest.media.clone() else {
            let message = "`library` is only for the tests of a plugin that provides media";
            self.problem(node.position, message.to_owned());
            return None;
        };
        let mut values = BTreeMap::new();
        for (key, value) in self.table(node, "`library`") {
            let what = format!("the value `{}`", key.name);
            let name = SettingName::new(&key.name)
                .map_err(|error| self.problem(key.position, format!("the name of {what} {error}")));
            let given = { self.string(value, &what) }.and_then(|text| {
                let given = SourceValue::new(&text);
                let given =
                    given.map_err(|error| self.problem(value.position, format!("{what} {error}")));
                given.ok()
            });
            values.extend(name.ok().zip(given));
        }
        let source = LibrarySource {
            plugin: self.manifest.id().clone(),
            values,
        };
        LibraryName::new(LIBRARY).ok().and_then(|name| {
            let library = Library::granted(name, &source, &provider);
            let library =
                library.map_err(|error| self.problem(node.position, format!("`library`: {error}")));
            library.ok()
        })
    }

    /// The codes of `node`, each of something that can be wrong with a use of a component.
    fn component_problems(&mut self, node: &Node) -> Vec<String> {
        let known = PROBLEMS.map(ProblemCode::as_str);
        let items = self.array(node, "`problems`").iter();
        items
            .filter_map(|item| {
                let code = self.string(item, "a problem")?;
                if !known.contains(&code.as_str()) {
                    let message = format!(
                        "`{code}` is nothing that can be wrong with a component; it is one of {}",
                        listed(&known)
                    );
                    self.problem(item.position, message);
                }
                Some(code)
            })
            .collect()
    }

    /// The settings of a test that has those of `own`, setting by setting before those for every test. What
    /// is wrong with a value is told when the test runs.
    fn settings(&mut self, own: Option<&Node>) -> GivenSettings {
        let own = own.map_or(&[][..], |own| self.table(own, "`settings`"));
        let shared = self.settings.iter();
        let shared = shared.filter(|(key, _)| get(own, &key.name).is_none());
        let all: Vec<_> = shared.chain(own).cloned().collect();
        trial_settings(&self.manifest.settings, &all)
    }

    /// The settings of `node` that must be refused, in the test with `entries`.
    fn refused_settings(&mut self, node: &Node, entries: &[(Key, Node)]) -> BTreeSet<String> {
        let items = self.array(node, "`refused_settings`");
        let places: BTreeSet<_> = items
            .iter()
            .filter_map(|item| self.string(item, "a place of `refused_settings`"))
            .collect();
        for key in ["start", "step"] {
            if let Some(steps) = get(entries, key).filter(|_| !items.is_empty()) {
                let message = format!(
                    "a test with `refused_settings` has no `{key}`: a server would not load the extension"
                );
                self.problem(steps.position, message);
            }
        }
        places
    }

    /// The secrets of `node`, which are some of those that the endpoints and the services of the plugin
    /// need. No problem shows a value.
    fn secrets(&mut self, node: &Node) -> BTreeMap<SecretLabel, MadeUpSecret> {
        let endpoints = self.manifest.endpoints.all().values();
        let services = self.manifest.services.all().values();
        let needs: BTreeSet<&SecretLabel> = endpoints
            .filter_map(|endpoint| endpoint.proof().map(|need| &need.secret))
            .chain(services.filter_map(|service| service.key().map(|need| &need.secret)))
            .collect();
        let entries = self.table(node, "`secrets`");
        entries
            .iter()
            .filter_map(|(key, value)| {
                let label = needs.iter().find(|label| label.as_str() == key.name);
                if label.is_none() {
                    let names: Vec<&str> = needs.iter().map(|label| label.as_str()).collect();
                    let message = format!(
                        "the manifest does not declare the secret `{}`; those that it does are {}",
                        key.name,
                        listed(&names)
                    );
                    self.problem(key.position, message);
                }
                let text = self.string(value, "a secret")?;
                let secret = MadeUpSecret::new(&text)
                    .map_err(|error| {
                        self.problem(value.position, format!("the secret `{}` {error}", key.name));
                    })
                    .ok()?;
                Some(((*label?).clone(), secret))
            })
            .collect()
    }

    fn grants(&mut self, node: &Node) -> BTreeSet<Capability> {
        let names: Vec<&str> = Capability::ALL.iter().map(|one| one.as_str()).collect();
        let requested: Vec<&str> = self
            .manifest
            .capabilities
            .keys()
            .map(|one| one.as_str())
            .collect();
        let items = self.array(node, "`grants`");
        items
            .iter()
            .filter_map(|item| {
                let capability = self.named(item, "a grant", &names, Capability::named)?;
                if requested.contains(&capability.as_str()) {
                    Some(capability)
                } else {
                    let message = format!(
                        "the manifest does not request `{capability}`, so it cannot be granted; \
                         it requests {}",
                        listed(&requested)
                    );
                    self.problem(item.position, message);
                    None
                }
            })
            .collect()
    }

    /// The addresses that scripts may come from, for a plugin that may add any.
    fn scripts(&mut self, node: &Node) -> Option<ScriptSources> {
        if !self
            .manifest
            .capabilities
            .contains_key(&Capability::AddScripts)
        {
            let message = "`scripts` is only for a plugin that requests `add-scripts`".to_owned();
            self.problem(node.position, message);
            return None;
        }
        let items = self.array(node, "`scripts`");
        let addresses: Vec<String> = items
            .iter()
            .filter_map(|item| self.string(item, "an address of `scripts`"))
            .collect();
        if addresses.len() < items.len() {
            return None;
        }
        ScriptSources::new(&addresses)
            .map_err(|(at, problem)| {
                let position = items.get(at).map_or(node.position, |item| item.position);
                self.problem(position, format!("`scripts`: {problem}"));
            })
            .ok()
    }

    fn step(&mut self, node: &Node) -> Step {
        let entries = self.table(node, "a step");
        if let Some(address) = get(entries, "get") {
            return self.get(entries, address);
        }
        if let Some(address) = get(entries, "call") {
            return self.call(entries, address);
        }
        if let Some(sitemap) = get(entries, "sitemap") {
            return self.sitemap(entries, sitemap);
        }
        if let Some(robots) = get(entries, "robots") {
            return self.robots(entries, robots);
        }
        let names: Vec<&str> = EventName::SENT.iter().map(|one| one.as_str()).collect();
        let missing = "a step must name the event it sends with `send`, the address that a theme answers \
                       with `get`, or that of an endpoint with `call`, or say `sitemap = true` or \
                       `robots = true`";
        if let Some(send) = get(entries, "send").filter(|_| self.theme()) {
            let message = "a theme handles no events; ask for an address with `get`".to_owned();
            self.problem(send.position, message);
            return Step {
                shows: None,
                sent: Sent::Event(Inputs::defaults(EventName::RequestReceived)),
                services: Vec::new(),
                expect: Expectation::default(),
            };
        }
        if let Some((send, name)) = get(entries, "send").and_then(of_a_plugin) {
            return self.plugin_event(entries, send, name);
        }
        let event = self
            .required(entries, "send", node.position, missing)
            .and_then(|send| self.named(send, "`send`", &names, sent));
        let name = event.unwrap_or(EventName::RequestReceived);
        let inputs = inputs_of(name);
        // The inputs of an unknown event are not checked again.
        let all: Vec<&str> = EventName::SENT
            .iter()
            .flat_map(|one| inputs_of(*one).iter().copied())
            .collect();
        let allowed: Vec<&str> = ["send", "services", "expect"]
            .into_iter()
            .chain(shows_a_page(name).then_some("shows"))
            .chain(if event.is_some() {
                inputs.to_vec()
            } else {
                all
            })
            .collect();
        let what = event.map_or_else(
            || "a step".to_owned(),
            |name| format!("a `{}` step", name.as_str()),
        );
        self.keys(entries, &allowed, &what);
        let inputs = self.inputs(name, entries);
        let expect = get(entries, "expect").map_or_else(Expectation::default, |expect| {
            let keys = [&EXPECT_KEYS[..], &EVENT_KEYS].concat();
            self.expectation(expect, "`expect`", &keys, &inputs)
        });
        Step {
            shows: self.shows(entries, name),
            sent: Sent::Event(inputs),
            services: self.services(entries),
            expect,
        }
    }

    /// The step with `entries` that sends the event `name` of another plugin, which `send` names.
    fn plugin_event(&mut self, entries: &[(Key, Node)], send: &Node, name: &str) -> Step {
        let keys = ["send", "values", "during", "shows", "services", "expect"];
        self.keys(entries, &keys, "a step with an event of another plugin");
        let names: Vec<&str> = EventName::SENT.iter().map(|one| one.as_str()).collect();
        let usual = if self.observes {
            EventName::ContentResolved
        } else {
            EventName::SystemStarted
        };
        let during = get(entries, "during")
            .and_then(|node| self.named(node, "`during`", &names, sent))
            .unwrap_or(usual);
        let expect = get(entries, "expect").map_or_else(Expectation::default, |expect| {
            let keys = [&EXPECT_KEYS[..], &EVENT_KEYS].concat();
            self.expectation(expect, "`expect`", &keys, &Inputs::defaults(during))
        });
        let listens = &self.manifest.listens;
        let known = PluginEventName::parse(name)
            .ok()
            .and_then(|name| listens.get_key_value(&name));
        let event = if let Some((name, subscription)) = known {
            let values = get(entries, "values");
            self.emission(name.event(), &subscription.shape, values, send.position)
                .map(|emission| emission.for_subscriber(name.emitter(), &subscription.shape))
        } else {
            let names: Vec<String> = listens.keys().map(ToString::to_string).collect();
            self.unknown_event(send, "listen to", name, &names);
            None
        };
        Step {
            shows: self.shows(entries, during),
            // Of a file with a problem, nothing is sent.
            sent: event.map_or_else(
                || Sent::Event(Inputs::defaults(during)),
                |event| Sent::PluginEvent { event, during },
            ),
            services: self.services(entries),
            expect,
        }
    }

    /// The address of the item that the page shows during `event`, by the step with `entries`.
    fn shows(&mut self, entries: &[(Key, Node)], event: EventName) -> Option<String> {
        let node = get(entries, "shows")?;
        let address = self.string(node, "`shows`")?;
        let wrong = if !address.starts_with('/') {
            format!("`shows` must be the address of an item that begins with `/`, not `{address}`")
        } else if self.site.is_empty() {
            "a file with `shows` must name the folder of its site with `site`".to_owned()
        } else if !shows_a_page(event) {
            format!(
                "during `{}` nobody can know what the page shows; `shows` is for `content.resolved` and \
                 `response.answering`",
                event.as_str()
            )
        } else {
            return Some(address);
        };
        self.problem(node.position, wrong);
        None
    }

    /// Notes that `node` names an event `name` that the manifest does not `have`, but those of `names`.
    fn unknown_event(&mut self, node: &Node, have: &str, name: &str, names: &[String]) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let message = format!(
            "the manifest does not {have} the event `{name}`; those that it does are {}",
            listed(&names)
        );
        self.problem(node.position, message);
    }

    /// The event `name` with the `values` of a test, which must be those of `shape`; `at` is the place of
    /// one without any.
    fn emission(
        &mut self,
        name: &LocalEventName,
        shape: &EventShape,
        values: Option<&Node>,
        at: Position,
    ) -> Option<Emission> {
        let before = self.problems.len();
        let at = values.map_or(at, |values| values.position);
        let entries = values.map_or(&[][..], |values| self.table(values, "`values`"));
        for (key, node) in entries {
            let of = ValueName::new(&key.name)
                .ok()
                .and_then(|name| shape.values().get(&name));
            match of {
                None => {
                    let known: Vec<&str> = shape.values().keys().map(ValueName::as_str).collect();
                    let message = format!(
                        "`{}` is not a value of `{name}` in the manifest; its values are {}",
                        key.name,
                        listed(&known)
                    );
                    self.problem(key.position, message);
                }
                Some(of) if !of.of.admits(&json(node)) => {
                    let message = format!("`{}` must be `{}`, as in the manifest", key.name, of.of);
                    self.problem(node.position, message);
                }
                Some(_) => {}
            }
        }
        for (value, of) in shape.values() {
            if !of.optional && get(entries, value.as_str()).is_none() {
                let message = format!("`{name}` must have the value `{value}`, of the type `{of}`");
                self.problem(at, message);
            }
        }
        let values: Json = entries
            .iter()
            .map(|(key, node)| (key.name.clone(), json(node)))
            .collect();
        let text = serde_json::json!({ "event": name.as_str(), "data": values }).to_string();
        let declaration = Declaration {
            shape: shape.clone(),
            description: None,
        };
        let declared = BTreeMap::from([(name.clone(), declaration)]);
        match Emission::parse(text.as_bytes(), &declared) {
            Ok(emission) => Some(emission),
            Err(refusal) => {
                // What is wrong with a value is already told, but for how large it is.
                if self.problems.len() == before {
                    self.problem(at, format!("this event cannot be sent: {refusal}"));
                }
                None
            }
        }
    }

    /// The events that a plugin must emit.
    fn expected_events(&mut self, node: &Node) -> Vec<Emission> {
        let items = self.array(node, "`emitted`");
        items
            .iter()
            .filter_map(|item| {
                let entries = self.table(item, "an emitted event");
                self.keys(entries, &["event", "values"], "an emitted event");
                let missing =
                    "an emitted event must have its name, as in `event = \"product.viewed\"`";
                let event = self.required(entries, "event", item.position, missing)?;
                let text = self.string(event, "`event`")?;
                let emits = &self.manifest.emits;
                let known = LocalEventName::new(&text)
                    .ok()
                    .and_then(|name| emits.get_key_value(&name));
                if let Some((name, declared)) = known {
                    let values = get(entries, "values");
                    self.emission(name, &declared.shape, values, item.position)
                } else {
                    let names: Vec<String> = emits.keys().map(ToString::to_string).collect();
                    self.unknown_event(event, "declare", &text, &names);
                    None
                }
            })
            .collect()
    }

    /// The step with `entries` that asks for `address`.
    fn get(&mut self, entries: &[(Key, Node)], address: &Node) -> Step {
        let keys = ["get", "headers", "proposals", "expect"];
        self.keys(entries, &keys, "a `get` step");
        let text = self.string(address, "`get`").unwrap_or_default();
        if !self.theme() {
            let message = "only a theme answers addresses; send an event with `send`".to_owned();
            self.problem(address.position, message);
        } else if !text.starts_with('/') {
            let message = format!("`get` must be a path that begins with `/`, not `{text}`");
            self.problem(address.position, message);
        }
        let headers = get(entries, "headers").map(|headers| self.headers(headers));
        let expect = get(entries, "expect").map_or_else(Expectation::default, |expect| {
            let keys = [&EXPECT_KEYS[..], &ANSWER_KEYS].concat();
            let nothing = &Inputs::defaults(EventName::SystemStarted);
            self.expectation(expect, "`expect`", &keys, nothing)
        });
        let proposals = get(entries, "proposals").map_or_else(Vec::new, |proposals| {
            let items = self.array(proposals, "`proposals`");
            let path = text.split('?').next().unwrap_or_default();
            items
                .iter()
                .filter_map(|item| self.proposal_from(item, path))
                .collect()
        });
        Step {
            shows: None,
            sent: Sent::Get(Get {
                address: text,
                headers: headers.unwrap_or_default(),
                proposals,
            }),
            services: Vec::new(),
            expect,
        }
    }

    /// The step with `entries` that writes the sitemap, as `whether` says.
    fn sitemap(&mut self, entries: &[(Key, Node)], whether: &Node) -> Step {
        self.keys(entries, &["sitemap", "expect"], "a `sitemap` step");
        if self.boolean(whether, "`sitemap`") == Some(false) {
            let message = "`sitemap` must be `true`".to_owned();
            self.problem(whether.position, message);
        }
        let expect = get(entries, "expect").map_or_default(|expect| {
            let keys = [&EXPECT_KEYS[..], &SITEMAP_KEYS].concat();
            let nothing = &Inputs::defaults(EventName::SystemStarted);
            self.expectation(expect, "`expect`", &keys, nothing)
        });
        Step {
            shows: None,
            sent: Sent::Sitemap,
            services: Vec::new(),
            expect,
        }
    }

    /// The step with `entries` that asks what robots.txt says, as `whether` says.
    fn robots(&mut self, entries: &[(Key, Node)], whether: &Node) -> Step {
        self.keys(entries, &["robots", "expect"], "a `robots` step");
        if self.boolean(whether, "`robots`") == Some(false) {
            let message = "`robots` must be `true`".to_owned();
            self.problem(whether.position, message);
        }
        let expect = get(entries, "expect").map_or_default(|expect| {
            let keys = ["outcome", "robots"];
            let nothing = &Inputs::defaults(EventName::SystemStarted);
            self.expectation(expect, "`expect`", &keys, nothing)
        });
        Step {
            shows: None,
            sent: Sent::Robots,
            services: Vec::new(),
            expect,
        }
    }

    /// What `entries` expect of the sitemap.
    fn expected_sitemap(&mut self, entries: &[(Key, Node)]) -> ExpectedSitemap {
        let mut addresses = |name: &str| {
            let node = get(entries, name)?;
            let items = self.array(node, &format!("`{name}`"));
            let mut all = BTreeSet::new();
            for item in items {
                let address = self.string(item, &format!("an address of `{name}`"));
                let address = address.unwrap_or_else(|| "/".to_owned());
                if !address.starts_with('/') {
                    let message =
                        format!("an address of `{name}` must begin with `/`, not `{address}`");
                    self.problem(item.position, message);
                }
                all.insert(address);
            }
            Some(all)
        };
        let (adds, leaves_out) = (addresses("adds"), addresses("leaves_out"));
        let reasons: Vec<&str> = NotAdded::ALL.iter().map(|one| one.as_str()).collect();
        ExpectedSitemap {
            adds,
            leaves_out,
            not_added: get(entries, "not_added")
                .map(|node| self.counts(node, "`not_added`", &reasons, NotAdded::named)),
        }
    }

    /// The step with `entries` that calls the endpoint at `address`, below the plugin's own.
    fn call(&mut self, entries: &[(Key, Node)], address: &Node) -> Step {
        self.keys(entries, &CALL_KEYS, "a `call` step");
        let text = self.string(address, "`call`");
        if self.theme() {
            let message = "a theme has no endpoints; ask for an address with `get`".to_owned();
            self.problem(address.position, message);
        } else if let Some(text) = text.as_ref().filter(|text| !text.starts_with('/')) {
            let message = format!(
                "`call` must be a path below the plugin's own address that begins with `/`, not `{text}`"
            );
            self.problem(address.position, message);
        }
        let method = get(entries, "method").and_then(|node| self.string(node, "`method`"));
        let headers = get(entries, "headers").map_or_default(|node| self.headers(node));
        let message = self.bytes(entries, "message", "message_file");
        let at =
            get(entries, "signed_at").map(|node| (node.position, self.moment(node, "signed_at")));
        let secret = get(entries, "sign").and_then(|node| self.signer(node));
        if let Some((position, _)) = at.filter(|_| get(entries, "sign").is_none()) {
            let message = "`signed_at` is only for a step with `sign`".to_owned();
            self.problem(position, message);
        }
        let at = at.and_then(|(_, moment)| moment);
        let expect =
            get(entries, "expect").map_or_else(Expectation::default, |expect| self.reply(expect));
        Step {
            shows: None,
            sent: Sent::Endpoint(EndpointSent {
                address: text.unwrap_or_default(),
                method: method.unwrap_or_else(|| EndpointSent::METHOD.to_owned()),
                headers,
                message: message.unwrap_or_default(),
                signed: secret.map(|secret| SignedBy { secret, at }),
            }),
            services: self.services(entries),
            expect,
        }
    }

    /// The secret that `node` names, which is one that the test gives.
    fn signer(&mut self, node: &Node) -> Option<SecretLabel> {
        let text = self.string(node, "`sign`")?;
        let secret = self.secrets.iter().find(|label| label.as_str() == text);
        let secret = secret.cloned();
        if secret.is_none() {
            let message =
                format!("the test gives no secret `{text}`; add it to the `secrets` of the test");
            self.problem(node.position, message);
        }
        secret
    }

    /// The bytes that `entries` have as `text`, or in the file that they name as `file`.
    fn bytes(&mut self, entries: &[(Key, Node)], text: &str, file: &str) -> Option<Vec<u8>> {
        let written = get(entries, text).and_then(|node| self.string(node, &format!("`{text}`")));
        let Some(node) = get(entries, file) else {
            return written.map(String::into_bytes);
        };
        let path = self.string(node, &format!("`{file}`"))?;
        let below = path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':']));
        let read = if get(entries, text).is_some() {
            Err(format!("a step has either `{text}` or `{file}`"))
        } else if below {
            (self.load)(&path).map_err(|reason| format!("`{file}` cannot be read: {reason}"))
        } else {
            Err(format!(
                "`{file}` must be the path of a file below the folder of the test file, not `{path}`"
            ))
        };
        read.map_err(|message| self.problem(node.position, message))
            .ok()
    }

    /// The expectation of `node` of what an endpoint answers.
    fn reply(&mut self, node: &Node) -> Expectation {
        let keys = [&EXPECT_KEYS[..], &REPLY_KEYS].concat();
        let nothing = &Inputs::defaults(EventName::SystemStarted);
        let expect = self.expectation(node, "`expect`", &keys, nothing);
        let entries = match &node.value {
            Value::Table(entries) => entries,
            // That it is none was already told.
            _ => &Vec::new(),
        };
        let of = get(entries, "type").and_then(|node| self.string(node, "`type`"));
        let content = self.bytes(entries, "content", "content_file");
        let ExpectedAnswer {
            status,
            headers,
            redirect,
            ..
        } = expect.answer;
        Expectation {
            answer: ExpectedAnswer::default(),
            reply: ExpectedReply {
                status,
                of,
                headers,
                redirect,
                content,
            },
            ..expect
        }
    }

    /// The inputs of `event` that `entries` give, the others as their defaults.
    fn inputs(&mut self, event: EventName, entries: &[(Key, Node)]) -> Inputs {
        let mut inputs = Inputs::defaults(event);
        for (key, node) in entries {
            let what = format!("`{}`", key.name);
            match (&mut inputs, key.name.as_str()) {
                (Inputs::Request { method, .. }, "method") => {
                    *method = self.string(node, &what).unwrap_or_default();
                }
                (Inputs::Request { path, .. }, "path") => {
                    *path = self.string(node, &what).unwrap_or_default();
                }
                (Inputs::Request { query, .. }, "query") => *query = self.string(node, &what),
                (
                    Inputs::Request { feed, .. }
                    | Inputs::Answering { feed, .. }
                    | Inputs::Sent { feed, .. },
                    "feed",
                ) => *feed = self.format(node),
                (
                    Inputs::Request { headers, .. } | Inputs::Answering { headers, .. },
                    "headers",
                ) => *headers = self.headers(node),
                (Inputs::Content { kind, .. }, "kind") => {
                    *kind = self.kind(node).unwrap_or(ContentKind::Post);
                }
                (Inputs::Content { address, .. }, "address") => {
                    *address = self.string(node, &what).unwrap_or_default();
                }
                (Inputs::Answering { status, .. } | Inputs::Sent { status, .. }, "status") => {
                    *status = self.status(node);
                }
                (Inputs::Sent { bytes, .. }, "bytes") => {
                    *bytes = self.count(node, &what).unwrap_or_default();
                }
                (Inputs::Sent { complete, .. }, "complete") => {
                    *complete = self.boolean(node, &what).unwrap_or_default();
                }
                (Inputs::Sent { milliseconds, .. }, "milliseconds") => {
                    *milliseconds = self.count(node, &what).unwrap_or_default();
                }
                (Inputs::Started { commit } | Inputs::Stopping { commit }, "commit") => {
                    if let Some(found) = self.commit(node) {
                        *commit = found;
                    }
                }
                (Inputs::Changed { changes }, "changes") => *changes = self.changes(node),
                // `send` and `expect`, and the keys that were refused.
                _ => {}
            }
        }
        inputs
    }

    /// The changes in the list `node`, of which there are as many as one event tells.
    fn changes(&mut self, node: &Node) -> Vec<ContentChange> {
        let items = self.array(node, "`changes`");
        let number = 1..=Event::CHANGES;
        if matches!(&node.value, Value::Array(all) if !number.contains(&all.len())) {
            let message = format!("`changes` must have 1 to {} changes", Event::CHANGES);
            self.problem(node.position, message);
        }
        { items.iter() }
            .filter_map(|item| self.change(item))
            .collect()
    }

    /// The change `node`; `None` once its problems are told.
    fn change(&mut self, node: &Node) -> Option<ContentChange> {
        let entries = self.table(node, "a change");
        self.keys(
            entries,
            &["change", "kind", "address", "former"],
            "a change",
        );
        for name in ["change", "kind", "address"] {
            if get(entries, name).is_none() {
                self.problem(node.position, format!("a change must have `{name}`"));
            }
        }
        let how = get(entries, "change").and_then(|how| Some((how, self.string(how, "`change`")?)));
        let kind = get(entries, "kind").and_then(|kind| self.kind(kind));
        let address = get(entries, "address").and_then(|node| self.address(node, "`address`"));
        let former = get(entries, "former");
        let was = former.and_then(|node| self.address(node, "`former`"));
        let (how, text) = how?;
        if let Some(former) = former.filter(|_| text != "changed") {
            let message = "only a change that is `changed` has a `former` address".to_owned();
            self.problem(former.position, message);
        }
        let (kind, address) = kind.zip(address)?;
        let change = match text.as_str() {
            "published" => Some(ContentChange::published(kind, address)),
            "changed" => {
                let former = was.unwrap_or_else(|| address.clone());
                Some(ContentChange::changed(kind, address, former))
            }
            "removed" => Some(ContentChange::removed(kind, address)),
            _ => None,
        };
        if change.is_none() {
            let message =
                format!("`change` must be `published`, `changed`, or `removed`, not `{text}`");
            self.problem(how.position, message);
        }
        change
    }

    /// The address below the site's own that `node` has, as a browser asks for it.
    fn address(&mut self, node: &Node, what: &str) -> Option<Address> {
        let text = self.string(node, what)?;
        let base = BaseAddress::parse("https://example.com/").ok();
        let path = base.and_then(|base| RequestPath::parse(&text, &base).ok());
        if path.is_none() {
            let message = format!("{what} must be a path that begins with `/`, not `{text}`");
            self.problem(node.position, message);
        }
        path.map(|path| path.address())
    }

    fn headers(&mut self, node: &Node) -> BTreeMap<String, String> {
        let entries = self.table(node, "`headers`");
        entries
            .iter()
            .filter_map(|(key, value)| {
                let what = format!("the header `{}`", key.name);
                let value = self.string(value, &what)?;
                Some((key.name.to_ascii_lowercase(), value))
            })
            .collect()
    }

    fn kind(&mut self, node: &Node) -> Option<ContentKind> {
        let text = self.string(node, "`kind`")?;
        let kind = match text.as_str() {
            "post" => Some(ContentKind::Post),
            "page" => Some(ContentKind::Page),
            slug => TypeSlug::new(slug).ok().map(ContentKind::Custom),
        };
        if kind.is_none() {
            let message =
                format!("`kind` must be `post`, `page`, or a content type's slug, not `{text}`");
            self.problem(node.position, message);
        }
        kind
    }

    fn format(&mut self, node: &Node) -> Option<FeedFormat> {
        let text = self.string(node, "`feed`")?;
        let format = FeedFormat::parse(&text);
        if format.is_none() {
            let message = format!("`feed` must be `rss` or `atom`, not `{text}`");
            self.problem(node.position, message);
        }
        format
    }

    fn status(&mut self, node: &Node) -> u16 {
        self.integer(node, "`status`", 100, 599)
            .and_then(|status| u16::try_from(status).ok())
            .unwrap_or(Inputs::STATUS)
    }

    fn commit(&mut self, node: &Node) -> Option<CommitId> {
        let text = self.string(node, "`commit`")?;
        let commit = CommitId::parse(&text).ok();
        if commit.is_none() {
            let message =
                format!("`commit` must be a full commit id of 40 hexadecimal digits, not `{text}`");
            self.problem(node.position, message);
        }
        commit
    }

    /// The proposal `item` for a page of a theme at `path`, with the plugin that it is from.
    fn proposal_from(&mut self, item: &Node, path: &str) -> Option<(ExtensionId, Proposal)> {
        let Value::Table(entries) = &item.value else {
            self.table(item, "a proposal");
            return None;
        };
        let missing = "a proposal must name the plugin that it is from with `from`, such as \
                       `from = \"acme/notice\"`";
        let from = self
            .required(entries, "from", item.position, missing)
            .and_then(|from| {
                let text = self.string(from, "`from`")?;
                let id = ExtensionId::parse(&text).ok();
                if id.is_none() {
                    let message = format!("`from` must be the name of a plugin, not `{text}`");
                    self.problem(from.position, message);
                }
                id
            });
        let fields = entries.iter().filter(|(key, _)| key.name != "from");
        let json = fields
            .map(|(key, node)| (key.name.clone(), json(node)))
            .collect();
        let read = (self.check)(&WrittenProposal {
            site: &self.site,
            path,
            made: false,
            json: &json,
        })?;
        from.zip(self.taken(item, read))
    }

    /// The proposal of `item` that was `read`, or that a server refuses it.
    fn taken(&mut self, item: &Node, read: Result<Proposal, ProposalRefusal>) -> Option<Proposal> {
        read.map_err(|refusal| {
            let name = refusal.as_str();
            let message = format!("this proposal would be refused as `{name}`: {refusal}");
            self.problem(item.position, message);
        })
        .ok()
    }

    /// The proposals that a plugin must make of the event of `inputs`, each as the host would have it.
    fn expected_proposals(&mut self, node: &Node, inputs: &Inputs) -> Vec<Proposal> {
        let items = self.array(node, "`proposals`");
        let (path, made) = (inputs.path(), inputs.page_is_made());
        if !self.site.is_empty() {
            let read = |item: &Node| {
                let (site, json) = (&*self.site, &json(item));
                (self.check)(&WrittenProposal {
                    site,
                    path,
                    made,
                    json,
                })
            };
            let read: Vec<_> = items.iter().map(read).collect();
            let read = items.iter().zip(read);
            return read
                .filter_map(|(item, read)| self.taken(item, read?))
                .collect();
        }
        BaseAddress::parse(TestFile::BASE).map_or_default(|base| {
            let rules = ProposalRules {
                base: &base,
                path,
                made,
            };
            // What is inserted is compared as it is: whether a site permits it, the run tells.
            let read =
                |item| Proposal::of_a_test(&json(item), &rules, |html| Some(html.to_owned()));
            items
                .iter()
                .filter_map(|item| self.taken(item, read(item)))
                .collect()
        })
    }

    /// The expectation of `node`, which may have `keys`, of what comes of `inputs`.
    fn expectation(
        &mut self,
        node: &Node,
        what: &str,
        keys: &[&str],
        inputs: &Inputs,
    ) -> Expectation {
        let entries = self.table(node, what);
        self.keys(entries, keys, what);
        let outcomes: Vec<&str> = Outcome::ALL.iter().map(|one| one.as_str()).collect();
        let outcome = get(entries, "outcome")
            .and_then(|node| self.named(node, "`outcome`", &outcomes, Outcome::named));
        let fault = get(entries, "fault").and_then(|fault| {
            let text = self.string(fault, "`fault`");
            let reasons = [Outcome::Fault, Outcome::BadAnswer];
            if outcome.is_some_and(|outcome| !reasons.contains(&outcome)) {
                let message = "`fault` is only for `outcome = \"fault\"` and \
                               `outcome = \"bad-answer\"`"
                    .to_owned();
                self.problem(fault.position, message);
            }
            text
        });
        let lines = get(entries, "lines").map(|lines| {
            let items = self.array(lines, "`lines`");
            items.iter().filter_map(|item| self.line(item)).collect()
        });
        let lines_left_out =
            get(entries, "lines-left-out").and_then(|node| self.count(node, "`lines-left-out`"));
        let capabilities: Vec<&str> = Capability::ALL.iter().map(|one| one.as_str()).collect();
        let denied = get(entries, "denied")
            .map(|node| self.counts(node, "`denied`", &capabilities, Capability::named));
        let calls: Vec<&str> = HostCall::ALL.iter().map(|one| one.as_str()).collect();
        let call = |name: &str| {
            HostCall::ALL
                .iter()
                .copied()
                .find(|one| one.as_str() == name)
        };
        let out_of_phase = get(entries, "out-of-phase")
            .map(|node| self.counts(node, "`out-of-phase`", &calls, call));
        let proposals = get(entries, "proposals").map(|node| self.expected_proposals(node, inputs));
        let reasons: Vec<&str> = ProposalRefusal::ALL
            .iter()
            .map(|one| one.as_str())
            .collect();
        let refused = get(entries, "refused")
            .map(|node| self.counts(node, "`refused`", &reasons, ProposalRefusal::named));
        let emitted = get(entries, "emitted").map(|node| self.expected_events(node));
        let reasons: Vec<&str> = EmitRefusal::ALL.iter().map(|one| one.as_str()).collect();
        let not_emitted = get(entries, "not_emitted")
            .map(|node| self.counts(node, "`not_emitted`", &reasons, EmitRefusal::named));
        let reasons = CallRefusal::ALL.map(CallRefusal::as_str);
        let reason = |name: &str| {
            let mut all = CallRefusal::ALL.into_iter();
            all.find(|one| one.as_str() == name)
        };
        let refused_calls = get(entries, "refused_calls")
            .map(|node| self.counts(node, "`refused_calls`", &reasons, reason));
        let known: Vec<&str> = Decision::ALL.iter().map(|one| one.as_str()).collect();
        let decisions = get(entries, "decisions").map(|node| {
            let items = self.array(node, "`decisions`");
            items
                .iter()
                .filter_map(|item| self.named(item, "a decision", &known, Decision::named))
                .collect()
        });
        Expectation {
            outcome,
            fault,
            lines,
            lines_left_out,
            denied,
            out_of_phase,
            proposals,
            refused,
            emitted,
            not_emitted,
            refused_calls,
            decisions,
            answer: self.answer(entries),
            reply: ExpectedReply::default(),
            sitemap: self.expected_sitemap(entries),
            robots: get(entries, "robots").map(|node| {
                let items = self.array(node, "`robots`");
                let lines = items.iter();
                lines
                    .filter_map(|item| self.string(item, "a line of `robots`"))
                    .collect()
            }),
        }
    }

    /// What `entries` expect of the answer of a theme.
    fn answer(&mut self, entries: &[(Key, Node)]) -> ExpectedAnswer {
        let mut text = |name: &str| {
            get(entries, name).and_then(|node| self.string(node, &format!("`{name}`")))
        };
        let (route, template, redirect) = (text("route"), text("template"), text("redirect"));
        let theme = text("theme");
        let mut texts = |name: &str| {
            let node = get(entries, name);
            node.map_or_else(Vec::new, |node| {
                let items = self.array(node, &format!("`{name}`"));
                let what = format!("a text of `{name}`");
                items
                    .iter()
                    .filter_map(|item| self.string(item, &what))
                    .collect()
            })
        };
        let (page, page_without) = (texts("page"), texts("page-without"));
        let listed = get(entries, "entries").map(|_| texts("entries"));
        let tried = get(entries, "tried").map(|_| texts("tried"));
        ExpectedAnswer {
            route,
            status: get(entries, "status").map(|node| self.status(node)),
            template,
            theme,
            tried,
            headers: get(entries, "headers").map_or_default(|node| self.headers(node)),
            context: get(entries, "context").map_or_default(|node| self.context(node)),
            page,
            page_without,
            redirect,
            built_in: get(entries, "built_in").and_then(|node| self.boolean(node, "`built_in`")),
            entries: listed,
        }
    }

    /// The values that a template must get, by their places.
    fn context(&mut self, node: &Node) -> BTreeMap<String, Shown> {
        let entries = self.table(node, "`context`");
        entries
            .iter()
            .filter_map(|(key, node)| {
                let value = match &node.value {
                    Value::String(text) => Some(Shown::text(text)),
                    Value::Integer(number) => Some(Shown::Integer(*number)),
                    Value::Float(number) => Decimal::new(*number).ok().map(Shown::Decimal),
                    Value::Boolean(value) => Some(Shown::Bool(*value)),
                    _ => None,
                };
                if value.is_none() {
                    let message = format!(
                        "`{}` must be a string, a number, or a boolean, not {}; name a part of it, \
                         such as `\"{}.title\"`",
                        key.name,
                        node.value.kind(),
                        key.name
                    );
                    self.problem(node.position, message);
                }
                value.map(|value| (key.name.clone(), value))
            })
            .collect()
    }

    fn line(&mut self, node: &Node) -> Option<Line> {
        let entries = self.table(node, "a line");
        self.keys(entries, &["level", "text"], "a line");
        let levels: Vec<&str> = Level::ALL.iter().map(|one| one.as_str()).collect();
        let level = self
            .required(
                entries,
                "level",
                node.position,
                "a line must have a `level`",
            )
            .and_then(|level| self.named(level, "`level`", &levels, Level::named));
        let text = self
            .required(entries, "text", node.position, "a line must have a `text`")
            .and_then(|text| self.string(text, "`text`"));
        level.zip(text).map(|(level, text)| Line { level, text })
    }

    /// A table of `names`, each with a count.
    fn counts<K: Ord>(
        &mut self,
        node: &Node,
        what: &str,
        names: &[&str],
        name: impl Fn(&str) -> Option<K>,
    ) -> BTreeMap<K, u64> {
        let entries = self.table(node, what);
        entries
            .iter()
            .filter_map(|(key, value)| {
                let found = name(&key.name);
                if found.is_none() {
                    let message = format!(
                        "`{}` is not a key of {what}; its keys are {}",
                        key.name,
                        listed(names)
                    );
                    self.problem(key.position, message);
                }
                let count = self.count(value, &format!("`{}`", key.name));
                found.zip(count)
            })
            .collect()
    }
}
