//! Plugins, and the tests written for them.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::process::{Error, Whisper, failed};
use crate::report::{Level, Outcome, Report};
use crate::toml::{quoted, table};

/// A built plugin.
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
            grants: None,
            start: None,
            steps: Vec::new(),
        }
    }
}

/// One test: what the site grants, and the events sent, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    plugin: Plugin,
    name: String,
    grants: Option<Vec<String>>,
    start: Option<Expect>,
    steps: Vec<Step>,
}

impl Test {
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
        let mut text = format!("format = 1\n\n[[test]]\nname = {}\n", quoted(&self.name));
        if let Some(grants) = &self.grants {
            let grants: Vec<String> = grants.iter().map(|grant| quoted(grant)).collect();
            let _ = writeln!(text, "grants = [{}]", grants.join(", "));
        }
        if let Some(start) = &self.start {
            let _ = writeln!(text, "start = {}", start.to_table());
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

/// An event sent to the plugin, with its inputs and what it must give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    send: &'static str,
    inputs: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    expect: Option<Expect>,
}

impl Step {
    fn of(send: &'static str, inputs: Vec<(&str, String)>) -> Self {
        Self {
            send,
            inputs: inputs
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
            headers: Vec::new(),
            expect: None,
        }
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

    /// With the query `query`, without its `?`.
    #[must_use]
    pub fn query(self, query: &str) -> Self {
        self.with("query", quoted(query))
    }

    /// With the header `name`.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), quoted(value)));
        self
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
        let mut text = format!("\n[[test.step]]\nsend = {}\n", quoted(self.send));
        for (key, value) in &self.inputs {
            let _ = writeln!(text, "{key} = {value}");
        }
        if !self.headers.is_empty() {
            let _ = writeln!(text, "headers = {}", table(&self.headers));
        }
        if let Some(expect) = &self.expect {
            let _ = writeln!(text, "expect = {}", expect.to_table());
        }
        text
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
        ]
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value)))
        .collect();
        table(&pairs)
    }
}
