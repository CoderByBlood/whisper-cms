//! Plugins and themes, and the tests written for them.

use std::ffi::OsStr;
use std::fmt::{Display, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::process::{Error, Whisper, failed};
use crate::report::{Level, Outcome, Report};
use crate::service::Service;
use crate::toml::{object, quoted, table};

/// A built plugin or theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    whisper: Whisper,
    package: PathBuf,
}

impl Plugin {
    /// Builds the project at `project` with `whisper extension build`, into its folder `package`,
    /// with the `whisper` of [`Whisper::from_env`].
    ///
    /// # Errors
    ///
    /// [`Error::WhisperNotFound`], or [`Error::Failed`] with what the build wrote.
    pub fn build(project: impl AsRef<Path>) -> Result<Self, Error> {
        Self::build_with(Whisper::from_env(), project)
    }

    /// As [`Plugin::build`], with `whisper`.
    ///
    /// # Errors
    ///
    /// As [`Plugin::build`].
    pub fn build_with(whisper: Whisper, project: impl AsRef<Path>) -> Result<Self, Error> {
        let project = project.as_ref();
        let args = [
            OsStr::new("extension"),
            OsStr::new("build"),
            project.as_os_str(),
        ];
        let output = whisper.run(&args, "")?;
        if output.status.success() {
            Ok(Self {
                whisper,
                package: project.join("package"),
            })
        } else {
            Err(failed(&output))
        }
    }

    /// The package already built at `package`, tested with the `whisper` of
    /// [`Whisper::from_env`].
    #[must_use]
    pub fn at(package: impl AsRef<Path>) -> Self {
        Self::at_with(Whisper::from_env(), package)
    }

    /// As [`Plugin::at`], with `whisper`.
    #[must_use]
    pub fn at_with(whisper: Whisper, package: impl AsRef<Path>) -> Self {
        Self {
            whisper,
            package: package.as_ref().to_path_buf(),
        }
    }

    /// The package folder.
    #[must_use]
    pub fn package(&self) -> &Path {
        &self.package
    }

    /// A test named `name`.
    #[must_use]
    pub fn test(&self, name: &str) -> Test {
        Test {
            plugin: self.clone(),
            name: name.to_owned(),
            site: None,
            moment: None,
            kept_out: false,
            secrets: Vec::new(),
            grants: None,
            scripts: Vec::new(),
            settings: String::new(),
            refused_settings: Vec::new(),
            start: None,
            steps: Vec::new(),
        }
    }
}

/// One test: what the site grants, and the events sent or the addresses asked for, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    plugin: Plugin,
    name: String,
    site: Option<PathBuf>,
    moment: Option<String>,
    kept_out: bool,
    secrets: Vec<(String, String)>,
    grants: Option<Vec<String>>,
    scripts: Vec<String>,
    settings: String,
    refused_settings: Vec<String>,
    start: Option<Expect>,
    steps: Vec<Step>,
}

impl Test {
    /// Shows the site in the folder `site`, which has a `site.toml` and perhaps `content/` and `media/`:
    /// a theme needs one to be asked for an address. It is relative to the current folder, which is the
    /// project's in `cargo test`.
    #[must_use]
    pub fn site(mut self, site: impl AsRef<Path>) -> Self {
        self.site = Some(site.as_ref().to_path_buf());
        self
    }

    /// Asks for every address and calls every endpoint at `moment`, a date and a time in UTC, such as
    /// `2026-12-21T09:00:00Z`: content that is dated later is not there yet.
    #[must_use]
    pub fn moment(mut self, moment: &str) -> Self {
        self.moment = Some(moment.to_owned());
        self
    }

    /// Shows the site as one that keeps search engines out, such as a preview: a theme finds that in
    /// `discovery.robots`.
    #[must_use]
    pub const fn kept_out(mut self) -> Self {
        self.kept_out = true;
        self
    }

    /// Gives the plugin the secret that it calls `name`, such as `signing`. Make one up: never write a real
    /// secret into a test.
    #[must_use]
    pub fn secret(mut self, name: &str, value: &str) -> Self {
        self.secrets.push((name.to_owned(), quoted(value)));
        self
    }

    /// Grants `capability`, such as `log`. A test that grants nothing this way grants everything
    /// the manifest requests.
    #[must_use]
    pub fn grant(mut self, capability: &str) -> Self {
        self.grants
            .get_or_insert_with(Vec::new)
            .push(capability.to_owned());
        self
    }

    /// Grants nothing.
    #[must_use]
    pub fn grant_nothing(mut self) -> Self {
        self.grants = Some(Vec::new());
        self
    }

    /// Lets scripts come from `address`, such as `https://stats.example/js/`. A test that says no address
    /// this way grants those that the manifest wants.
    #[must_use]
    pub fn scripts(mut self, address: &str) -> Self {
        self.scripts.push(quoted(address));
        self
    }

    /// Gives the extension the values `settings`, written as in the table `[settings]` of a settings file, such
    /// as `currency = "EUR"`, one on each line; a group is an array of inline tables. A setting that is not
    /// here has its default.
    #[must_use]
    pub fn settings(mut self, settings: &str) -> Self {
        self.settings.push_str(settings.trim_end());
        self.settings.push('\n');
        self
    }

    /// Expects that the setting at `place`, such as `days` or `rates[1].country`, is refused, or needs a value
    /// and has none. A server would not load the extension, so such a test has no steps.
    #[must_use]
    pub fn refuses_setting(mut self, place: &str) -> Self {
        self.refused_settings.push(quoted(place));
        self
    }

    /// Expects `expect` of the start, for a module that has one.
    #[must_use]
    pub fn start(mut self, expect: Expect) -> Self {
        self.start = Some(expect);
        self
    }

    /// Sends `step`.
    #[must_use]
    pub fn send(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    /// The test as a test file (contracts/test-file.md).
    #[must_use]
    pub fn to_file(&self) -> String {
        let mut text = "format = 1\n".to_owned();
        if let Some(site) = &self.site {
            let _ = writeln!(text, "site = {}", quoted(&site.to_string_lossy()));
        }
        let _ = write!(text, "\n[[test]]\nname = {}\n", quoted(&self.name));
        if let Some(moment) = &self.moment {
            let _ = writeln!(text, "moment = {moment}");
        }
        if self.kept_out {
            text.push_str("kept_out = true\n");
        }
        if !self.secrets.is_empty() {
            let _ = writeln!(text, "secrets = {}", table(&self.secrets));
        }
        if let Some(grants) = &self.grants {
            let grants: Vec<String> = grants.iter().map(|grant| quoted(grant)).collect();
            let _ = writeln!(text, "grants = [{}]", grants.join(", "));
        }
        if !self.scripts.is_empty() {
            let _ = writeln!(text, "scripts = [{}]", self.scripts.join(", "));
        }
        if !self.refused_settings.is_empty() {
            let _ = writeln!(
                text,
                "refused_settings = [{}]",
                self.refused_settings.join(", ")
            );
        }
        if let Some(start) = &self.start {
            let _ = writeln!(text, "start = {}", start.to_table());
        }
        // What comes after the head of a table is in it.
        if !self.settings.is_empty() {
            let _ = write!(text, "\n[test.settings]\n{}", self.settings);
        }
        for step in &self.steps {
            text.push_str(&step.to_file());
        }
        text
    }

    /// Runs the test with `whisper extension test`, given the test as a file on its standard
    /// input.
    ///
    /// # Errors
    ///
    /// [`Error::WhisperNotFound`]; [`Error::Failed`] when nothing ran, such as for a package that
    /// is not built or a test that is refused; and [`Error::Unreadable`].
    pub fn run(&self) -> Result<Report, Error> {
        let package = self.plugin.package.as_os_str();
        // The project folder only finds test files and the package, and both are given.
        let args = [
            OsStr::new("extension"),
            OsStr::new("test"),
            OsStr::new("."),
            OsStr::new("-"),
            OsStr::new("--package"),
            package,
            OsStr::new("--format"),
            OsStr::new("json"),
        ];
        let output = self.plugin.whisper.run(&args, &self.to_file())?;
        // 0 when the test passed, and 1 when it failed; anything else means nothing ran.
        match output.status.code() {
            Some(0 | 1) => Report::of(&output.stdout),
            _ => Err(failed(&output)),
        }
    }
}

/// An item of published content that visitors find different, for [`Step::changed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change(Vec<(String, String)>);

impl Change {
    fn of(change: &str, kind: &str, address: &str) -> Self {
        let told = [("change", change), ("kind", kind), ("address", address)];
        Self(
            told.map(|(name, value)| (name.to_owned(), quoted(value)))
                .into(),
        )
    }

    /// An item of `kind`, such as `post`, that is new at `address`.
    #[must_use]
    pub fn published(kind: &str, address: &str) -> Self {
        Self::of("published", kind, address)
    }

    /// An item of `kind` at `address` with something else in it than before.
    #[must_use]
    pub fn changed(kind: &str, address: &str) -> Self {
        Self::of("changed", kind, address)
    }

    /// An item of `kind` that was at `address`.
    #[must_use]
    pub fn removed(kind: &str, address: &str) -> Self {
        Self::of("removed", kind, address)
    }

    /// That a changed item was at the address `former` before.
    #[must_use]
    pub fn from(mut self, former: &str) -> Self {
        self.0.push(("former".to_owned(), quoted(former)));
        self
    }

    fn table(&self) -> String {
        table(&self.0)
    }
}

/// An event sent to a plugin, a request to its endpoint, or an address that a theme is asked for, with its
/// inputs and what it must give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    key: &'static str,
    of: String,
    inputs: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    proposals: Vec<String>,
    services: Vec<Service>,
    expect: Option<Expect>,
}

impl Step {
    fn of(send: &str, inputs: Vec<(&str, String)>) -> Self {
        Self {
            key: "send",
            of: quoted(send),
            inputs: inputs
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
            headers: Vec::new(),
            proposals: Vec::new(),
            services: Vec::new(),
            expect: None,
        }
    }

    /// The event `event` of another plugin, by its full name, such as `acme/shop:product.viewed`, with
    /// `values`, the JSON of an object, such as `{"product":"A-17"}`. The other plugin is not needed.
    ///
    /// # Errors
    ///
    /// [`Error::NoEvent`] when `values` is not the JSON of the values of an event.
    pub fn plugin_event(event: &str, values: impl Display) -> Result<Self, Error> {
        values_table(&values).map(|values| Self::of(event, vec![("values", values)]))
    }

    /// The page of a theme at `address`, a path and perhaps `?` and a query.
    #[must_use]
    pub fn get(address: &str) -> Self {
        Self {
            key: "get",
            ..Self::of(address, Vec::new())
        }
    }

    /// A request with `method` to the endpoint at `address`: its path below the plugin's own address, such as
    /// `/orders/17/paid`, and perhaps `?` and a query.
    #[must_use]
    pub fn call(method: &str, address: &str) -> Self {
        Self {
            key: "call",
            ..Self::of(address, vec![("method", quoted(method))])
        }
    }

    /// The questions about the sitemap of the test's [site](Test::site), as when a server writes it: what the
    /// extension leaves out, and what it adds. For a theme and a plugin.
    #[must_use]
    pub fn sitemap() -> Self {
        Self {
            key: "sitemap",
            of: "true".to_owned(),
            ..Self::of("", Vec::new())
        }
    }

    /// The question what robots.txt says because of what the extension declares about crawlers. The rules of the
    /// owner are those of the test's [site](Test::site), if it has one. For a theme and a plugin.
    #[must_use]
    pub fn robots() -> Self {
        Self {
            key: "robots",
            of: "true".to_owned(),
            ..Self::of("", Vec::new())
        }
    }

    /// With `message`.
    #[must_use]
    pub fn message(self, message: &str) -> Self {
        self.with("message", quoted(message))
    }

    /// With the content of the file at `path` as the message, a path with `/` below the current folder, which
    /// is the project's in `cargo test`.
    #[must_use]
    pub fn message_file(self, path: &str) -> Self {
        self.with("message_file", quoted(path))
    }

    /// With a right proof by the form of the endpoint, made with the secret `name` of the test.
    #[must_use]
    pub fn sign(self, name: &str) -> Self {
        self.with("sign", quoted(name))
    }

    /// That the proof was made at `moment`, in UTC, such as `2026-12-21T09:00:00Z`, and not at that of the test.
    #[must_use]
    pub fn signed_at(self, moment: &str) -> Self {
        self.with("signed_at", moment.to_owned())
    }

    /// `request.received` of `method` and `path`.
    #[must_use]
    pub fn request(method: &str, path: &str) -> Self {
        Self::of(
            "request.received",
            vec![("method", quoted(method)), ("path", quoted(path))],
        )
    }

    /// `content.resolved` of an item of `kind`, such as `post`, at `address`.
    #[must_use]
    pub fn content(kind: &str, address: &str) -> Self {
        Self::of(
            "content.resolved",
            vec![("kind", quoted(kind)), ("address", quoted(address))],
        )
    }

    /// `response.answering` with `status`.
    #[must_use]
    pub fn answering(status: u16) -> Self {
        Self::of("response.answering", vec![("status", status.to_string())])
    }

    /// `response.sent` with `status`, after `bytes` were sent.
    #[must_use]
    pub fn sent(status: u16, bytes: u64) -> Self {
        Self::of(
            "response.sent",
            vec![("status", status.to_string()), ("bytes", bytes.to_string())],
        )
    }

    /// `system.started` of a server that serves `commit`, a full commit id.
    #[must_use]
    pub fn started(commit: &str) -> Self {
        Self::of("system.started", vec![("commit", quoted(commit))])
    }

    /// `system.stopping` of a server that served `commit`.
    #[must_use]
    pub fn stopping(commit: &str) -> Self {
        Self::of("system.stopping", vec![("commit", quoted(commit))])
    }

    /// `content.changed` that tells `changes`, of which there are 1 to 50.
    ///
    /// ```
    /// use whispercms_test::{Change, Step};
    ///
    /// let moved = Change::changed("page", "/about/").from("/about-us/");
    /// let step = Step::changed(&[Change::published("post", "/new/"), moved]);
    /// ```
    #[must_use]
    pub fn changed(changes: &[Change]) -> Self {
        let changes: Vec<String> = changes.iter().map(Change::table).collect();
        let changes = format!("[{}]", changes.join(", "));
        Self::of("content.changed", vec![("changes", changes)])
    }

    /// With the query `query`, without its `?`.
    #[must_use]
    pub fn query(self, query: &str) -> Self {
        self.with("query", quoted(query))
    }

    /// That the request is for a feed of `format`, `rss` or `atom`, for the events of a request or an answer.
    #[must_use]
    pub fn feed(self, format: &str) -> Self {
        self.with("feed", quoted(format))
    }

    /// With the header `name`.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), quoted(value)));
        self
    }

    /// That the plugin `from`, such as `acme/notice`, makes `proposal` for the page of a theme, after those
    /// before it. It is a proposal of the SDK, such as `Proposal::from(Status::GONE)`, or its JSON.
    ///
    /// # Errors
    ///
    /// [`Error::NoProposal`] when it is not the JSON of a proposal.
    pub fn proposal(mut self, from: &str, proposal: impl Display) -> Result<Self, Error> {
        self.proposals.push(proposal_table(Some(from), &proposal)?);
        Ok(self)
    }

    /// That the event of another plugin was emitted during `event`, such as `content.resolved`, which decides
    /// what the handler may do.
    #[must_use]
    pub fn during(self, event: &str) -> Self {
        self.with("during", quoted(event))
    }

    /// That the page shows the item at `address` of the test's [site](Test::site), such as `/soup/`, for
    /// [`Self::content`], [`Self::answering`], and an event of another plugin during these.
    #[must_use]
    pub fn shows(self, address: &str) -> Self {
        self.with("shows", quoted(address))
    }

    /// Whether all of the body was sent.
    #[must_use]
    pub fn complete(self, complete: bool) -> Self {
        self.with("complete", complete.to_string())
    }

    /// How long sending took.
    #[must_use]
    pub fn milliseconds(self, milliseconds: u64) -> Self {
        self.with("milliseconds", milliseconds.to_string())
    }

    /// That `service` does this with the next call to it that follows from the step.
    #[must_use]
    pub fn service(mut self, service: Service) -> Self {
        self.services.push(service);
        self
    }

    /// Expects `expect` of it.
    #[must_use]
    pub fn expect(mut self, expect: Expect) -> Self {
        self.expect = Some(expect);
        self
    }

    fn with(mut self, key: &str, value: String) -> Self {
        self.inputs.push((key.to_owned(), value));
        self
    }

    fn to_file(&self) -> String {
        let mut text = format!("\n[[test.step]]\n{} = {}\n", self.key, self.of);
        for (key, value) in &self.inputs {
            let _ = writeln!(text, "{key} = {value}");
        }
        if !self.headers.is_empty() {
            let _ = writeln!(text, "headers = {}", table(&self.headers));
        }
        if !self.proposals.is_empty() {
            let _ = writeln!(text, "proposals = [{}]", self.proposals.join(", "));
        }
        if !self.services.is_empty() {
            let services: Vec<_> = self.services.iter().map(Service::to_table).collect();
            let _ = writeln!(text, "services = [{}]", services.join(", "));
        }
        if let Some(expect) = &self.expect {
            let _ = writeln!(text, "expect = {}", expect.to_table());
        }
        text
    }
}

/// `proposal`, which is the JSON of one, as a table of TOML, with the plugin that it is `from`.
fn proposal_table(from: Option<&str>, proposal: &impl Display) -> Result<String, Error> {
    let text = proposal.to_string();
    let fields = serde_json::from_str(&text).map_err(|error| Error::NoProposal {
        text,
        reason: error.to_string(),
    })?;
    Ok(object(
        from.map(|from| ("from".to_owned(), quoted(from))),
        &fields,
    ))
}

/// `values`, which is the JSON of the values of an event, as a table of TOML.
fn values_table(values: &impl Display) -> Result<String, Error> {
    let text = values.to_string();
    let read = serde_json::from_str(&text).map_err(|error| error.to_string());
    let read = read.and_then(|values: Map<String, Value>| {
        let one = |value: &Value| !(value.is_null() || value.is_array() || value.is_object());
        let fits = |value: &Value| {
            value
                .as_array()
                .map_or_else(|| one(value), |all| all.iter().all(one))
        };
        match values.iter().find(|(_, value)| !fits(value)) {
            Some((name, _)) => Err(format!(
                "`{name}` is no text, number, or boolean, and no list of them"
            )),
            None => Ok(object(None, &values)),
        }
    });
    read.map_err(|reason| Error::NoEvent { text, reason })
}

/// A value that a template gets: `"Soup"`, `4`, `4.5`, or `true`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given(String);

impl From<&str> for Given {
    fn from(text: &str) -> Self {
        Self(quoted(text))
    }
}

impl From<i64> for Given {
    fn from(number: i64) -> Self {
        Self(number.to_string())
    }
}

impl From<f64> for Given {
    fn from(number: f64) -> Self {
        // `4.0`, never `4`, as Rust writes a number to read it again.
        Self(format!("{number:?}"))
    }
}

impl From<bool> for Given {
    fn from(value: bool) -> Self {
        Self(value.to_string())
    }
}

/// What a step must give. Only what is given is compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expect {
    outcome: Option<Outcome>,
    fault: Option<String>,
    lines: Option<Vec<(Level, String)>>,
    lines_left_out: Option<u64>,
    denied: Option<Vec<(String, u64)>>,
    out_of_phase: Option<Vec<(String, u64)>>,
    proposals: Option<Vec<String>>,
    refused: Option<Vec<(String, u64)>>,
    emitted: Option<Vec<String>>,
    not_emitted: Option<Vec<(String, u64)>>,
    refused_calls: Option<Vec<(String, u64)>>,
    decisions: Option<Vec<String>>,
    route: Option<String>,
    status: Option<u16>,
    template: Option<String>,
    tried: Option<Vec<String>>,
    headers: Vec<(String, String)>,
    context: Vec<(String, String)>,
    page: Vec<String>,
    page_without: Vec<String>,
    redirect: Option<String>,
    built_in: Option<bool>,
    entries: Option<Vec<String>>,
    content_type: Option<String>,
    content: Option<String>,
    content_file: Option<String>,
    adds: Option<Vec<String>>,
    leaves_out: Option<Vec<String>>,
    not_added: Option<Vec<(String, u64)>>,
    robots: Option<Vec<String>>,
}

impl Expect {
    /// Nothing yet.
    #[must_use]
    pub fn nothing() -> Self {
        Self::default()
    }

    /// That it ends as `outcome`.
    #[must_use]
    pub fn outcome(outcome: Outcome) -> Self {
        Self::default().and_outcome(outcome)
    }

    /// Also that it ends as `outcome`.
    #[must_use]
    pub fn and_outcome(mut self, outcome: Outcome) -> Self {
        self.outcome = Some(outcome);
        self
    }

    /// That the reason of its fault contains `text`.
    #[must_use]
    pub fn fault(mut self, text: &str) -> Self {
        self.fault = Some(text.to_owned());
        self
    }

    /// That its next line is `text` at `level`; the lines are compared all together, in order.
    #[must_use]
    pub fn line(mut self, level: Level, text: &str) -> Self {
        self.lines
            .get_or_insert_with(Vec::new)
            .push((level, text.to_owned()));
        self
    }

    /// That it writes no lines.
    #[must_use]
    pub fn no_lines(mut self) -> Self {
        self.lines = Some(Vec::new());
        self
    }

    /// That it wants to write `count` lines over the limit.
    #[must_use]
    pub const fn lines_left_out(mut self, count: u64) -> Self {
        self.lines_left_out = Some(count);
        self
    }

    /// That it is denied `capability` `count` times; those not named, never.
    #[must_use]
    pub fn denied(mut self, capability: &str, count: u64) -> Self {
        self.denied
            .get_or_insert_with(Vec::new)
            .push((capability.to_owned(), count));
        self
    }

    /// That it makes the host call `call`, such as `log.write`, out of its phase `count` times;
    /// those not named, never.
    #[must_use]
    pub fn out_of_phase(mut self, call: &str, count: u64) -> Self {
        self.out_of_phase
            .get_or_insert_with(Vec::new)
            .push((call.to_owned(), count));
        self
    }

    /// That its next proposal that is taken is `proposal`, with HTML as the page gets it; they are compared
    /// all together, in order. It is a proposal of the SDK, such as `Proposal::from(Status::GONE)`, or its
    /// JSON.
    ///
    /// # Errors
    ///
    /// [`Error::NoProposal`] when it is not the JSON of a proposal.
    pub fn proposal(mut self, proposal: impl Display) -> Result<Self, Error> {
        let table = proposal_table(None, &proposal)?;
        self.proposals.get_or_insert_with(Vec::new).push(table);
        Ok(self)
    }

    /// That no proposal of it is taken.
    #[must_use]
    pub fn no_proposals(mut self) -> Self {
        self.proposals = Some(Vec::new());
        self
    }

    /// That `count` proposals of it are refused for `reason`, such as `source`; for those not named, none.
    #[must_use]
    pub fn refused(mut self, reason: &str, count: u64) -> Self {
        self.refused
            .get_or_insert_with(Vec::new)
            .push((reason.to_owned(), count));
        self
    }

    /// That the next event that it emits and that is taken is `event`, such as `product.viewed`, with `values`,
    /// the JSON of an object; they are compared all together, in order.
    ///
    /// # Errors
    ///
    /// [`Error::NoEvent`] when `values` is not the JSON of the values of an event.
    pub fn emitted(mut self, event: &str, values: impl Display) -> Result<Self, Error> {
        let pairs = [
            ("event".to_owned(), quoted(event)),
            ("values".to_owned(), values_table(&values)?),
        ];
        self.emitted
            .get_or_insert_with(Vec::new)
            .push(table(&pairs));
        Ok(self)
    }

    /// That no event of it is taken.
    #[must_use]
    pub fn no_events(mut self) -> Self {
        self.emitted = Some(Vec::new());
        self
    }

    /// That `count` events of it are refused for `reason`, such as `values`; for those not named, none.
    #[must_use]
    pub fn not_emitted(mut self, reason: &str, count: u64) -> Self {
        self.not_emitted
            .get_or_insert_with(Vec::new)
            .push((reason.to_owned(), count));
        self
    }

    /// That `count` calls of it to services are refused for `reason`, such as `malformed`; for those not named,
    /// none.
    #[must_use]
    pub fn refused_calls(mut self, reason: &str, count: u64) -> Self {
        self.refused_calls
            .get_or_insert_with(Vec::new)
            .push((reason.to_owned(), count));
        self
    }

    /// That `decision`, such as `applied`, becomes of the next proposal for the page of a theme; they are
    /// compared all together, in order.
    #[must_use]
    pub fn decision(mut self, decision: &str) -> Self {
        self.decisions
            .get_or_insert_with(Vec::new)
            .push(quoted(decision));
        self
    }

    /// That the route of `target` answers, such as `post`, `item:recipes`, or `/recipes/{name}/`.
    #[must_use]
    pub fn route(mut self, target: &str) -> Self {
        self.route = Some(target.to_owned());
        self
    }

    /// That the answer has `status`.
    #[must_use]
    pub const fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// That the page is made by `template`.
    #[must_use]
    pub fn template(mut self, template: &str) -> Self {
        self.template = Some(template.to_owned());
        self
    }

    /// That these names of templates are tried, in this order; the last one is the template that is used.
    #[must_use]
    pub fn tried(mut self, names: &[&str]) -> Self {
        self.tried = Some(names.iter().map(|name| quoted(name)).collect());
        self
    }

    /// That the page has the header `name` with `value`.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), quoted(value)));
        self
    }

    /// That the template gets `value` at `path`, such as `items.0.title`.
    #[must_use]
    pub fn context(mut self, path: &str, value: impl Into<Given>) -> Self {
        self.context.push((path.to_owned(), value.into().0));
        self
    }

    /// That `text` is in the page, as HTML.
    #[must_use]
    pub fn page(mut self, text: &str) -> Self {
        self.page.push(quoted(text));
        self
    }

    /// That `text` is not in the page.
    #[must_use]
    pub fn page_without(mut self, text: &str) -> Self {
        self.page_without.push(quoted(text));
        self
    }

    /// That the answer sends the visitor to `address`.
    #[must_use]
    pub fn redirect(mut self, address: &str) -> Self {
        self.redirect = Some(address.to_owned());
        self
    }

    /// Whether the answer is the built-in feed, as the theme has no route for it.
    #[must_use]
    pub const fn built_in(mut self, whether: bool) -> Self {
        self.built_in = Some(whether);
        self
    }

    /// That the next entry of the feed is that of the page at `address`, such as `/2026/12/first/`; the entries
    /// are compared all together, in order.
    #[must_use]
    pub fn entry(mut self, address: &str) -> Self {
        self.entries
            .get_or_insert_with(Vec::new)
            .push(quoted(address));
        self
    }

    /// That the feed has no entry.
    #[must_use]
    pub fn no_entries(mut self) -> Self {
        self.entries = Some(Vec::new());
        self
    }

    /// That an endpoint answers content of `content_type`, such as `application/json`.
    #[must_use]
    pub fn content_type(mut self, content_type: &str) -> Self {
        self.content_type = Some(content_type.to_owned());
        self
    }

    /// That an endpoint answers exactly `content`.
    #[must_use]
    pub fn content(mut self, content: &str) -> Self {
        self.content = Some(content.to_owned());
        self
    }

    /// That an endpoint answers exactly what the file at `path` has, a path as for [`Step::message_file`].
    #[must_use]
    pub fn content_file(mut self, path: &str) -> Self {
        self.content_file = Some(path.to_owned());
        self
    }

    /// That `address`, such as `/shop/`, is in the sitemap because of the extension; all such addresses are
    /// compared together, in any order.
    #[must_use]
    pub fn adds(mut self, address: &str) -> Self {
        self.adds.get_or_insert_with(Vec::new).push(quoted(address));
        self
    }

    /// That no address is in the sitemap because of the extension.
    #[must_use]
    pub fn adds_nothing(mut self) -> Self {
        self.adds = Some(Vec::new());
        self
    }

    /// That `address`, such as `/thanks/`, is not in the sitemap because of the extension; all such addresses
    /// are compared together, in any order.
    #[must_use]
    pub fn leaves_out(mut self, address: &str) -> Self {
        self.leaves_out
            .get_or_insert_with(Vec::new)
            .push(quoted(address));
        self
    }

    /// That the extension leaves nothing out of the sitemap.
    #[must_use]
    pub fn leaves_nothing_out(mut self) -> Self {
        self.leaves_out = Some(Vec::new());
        self
    }

    /// That `count` addresses that it adds are not in the sitemap for `reason`, such as `nothing`; for those
    /// not named, none.
    #[must_use]
    pub fn not_added(mut self, reason: &str, count: u64) -> Self {
        self.not_added
            .get_or_insert_with(Vec::new)
            .push((reason.to_owned(), count));
        self
    }

    /// That robots.txt has exactly these `lines` because of the extension: first those for all crawlers, such as
    /// `Disallow: /cart/`, and then for each crawler with a name its `User-agent` and its own.
    #[must_use]
    pub fn robots(mut self, lines: &[&str]) -> Self {
        self.robots = Some(lines.iter().map(|line| quoted(line)).collect());
        self
    }

    fn to_table(&self) -> String {
        let counts = |counts: &[(String, u64)]| {
            let pairs: Vec<(String, String)> = counts
                .iter()
                .map(|(name, count)| (name.clone(), count.to_string()))
                .collect();
            table(&pairs)
        };
        let lines = self.lines.as_ref().map(|lines| {
            let lines: Vec<String> = lines
                .iter()
                .map(|(level, text)| {
                    format!(
                        "{{ level = \"{}\", text = {} }}",
                        level.as_str(),
                        quoted(text)
                    )
                })
                .collect();
            format!("[{}]", lines.join(", "))
        });
        let list = |all: &Vec<String>| format!("[{}]", all.join(", "));
        let texts = |texts: &Vec<String>| (!texts.is_empty()).then(|| list(texts));
        let named = |pairs: &Vec<(String, String)>| (!pairs.is_empty()).then(|| table(pairs));
        let pairs: Vec<(String, String)> = [
            (
                "outcome",
                self.outcome.map(|outcome| quoted(outcome.as_str())),
            ),
            ("fault", self.fault.as_deref().map(quoted)),
            ("lines", lines),
            (
                "lines-left-out",
                self.lines_left_out.map(|count| count.to_string()),
            ),
            ("denied", self.denied.as_deref().map(counts)),
            ("out-of-phase", self.out_of_phase.as_deref().map(counts)),
            ("proposals", self.proposals.as_ref().map(list)),
            ("refused", self.refused.as_deref().map(counts)),
            ("emitted", self.emitted.as_ref().map(list)),
            ("not_emitted", self.not_emitted.as_deref().map(counts)),
            ("refused_calls", self.refused_calls.as_deref().map(counts)),
            ("decisions", self.decisions.as_ref().map(list)),
            ("route", self.route.as_deref().map(quoted)),
            ("status", self.status.map(|status| status.to_string())),
            ("template", self.template.as_deref().map(quoted)),
            ("tried", self.tried.as_ref().map(list)),
            ("headers", named(&self.headers)),
            ("context", named(&self.context)),
            ("page", texts(&self.page)),
            ("page-without", texts(&self.page_without)),
            ("redirect", self.redirect.as_deref().map(quoted)),
            ("built_in", self.built_in.map(|whether| whether.to_string())),
            ("entries", self.entries.as_ref().map(list)),
            ("type", self.content_type.as_deref().map(quoted)),
            ("content", self.content.as_deref().map(quoted)),
            ("content_file", self.content_file.as_deref().map(quoted)),
            ("adds", self.adds.as_ref().map(list)),
            ("leaves_out", self.leaves_out.as_ref().map(list)),
            ("not_added", self.not_added.as_deref().map(counts)),
            ("robots", self.robots.as_ref().map(list)),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value)))
        .collect();
        table(&pairs)
    }
}
