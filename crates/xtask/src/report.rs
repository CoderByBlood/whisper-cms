//! Guardrail results and the report `cargo xtask check` prints (data-model.md *Finding* and
//! *Guardrail result*, contracts/xtask-cli.md).

use std::fmt;
use std::time::Duration;

/// The guardrails, in the order `check` runs them. On the command line they are the values of
/// `--only`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GuardrailName {
    /// The active compiler is the release pinned in `rust-toolchain.toml`.
    Toolchain,
    /// Every file is formatted to the project's rules.
    Fmt,
    /// The workspace lint table passes.
    Clippy,
    /// Every test passes, measured for coverage.
    Tests,
    /// Every documentation example passes.
    Doctests,
    /// Lines, regions, and functions are all 100 % covered.
    Coverage,
    /// The functional and performance tests that need a release build pass in one.
    Performance,
    /// No benchmark costs more than at the commit the change started from, without an explanation.
    Benchmarks,
    /// The crates used by admin clients build for every Android target.
    MobileAndroid,
    /// The crates used by admin clients build for every iOS target, which cover iPadOS.
    MobileIos,
    /// Only allowed dependency edges exist, and the core reaches no banned crate.
    DependencyGraph,
    /// Every `dyn` and `unsafe` use is listed in `allowlist.toml`, and no entry is stale.
    Allowlist,
    /// No test modules in `src/`, no target-specific code in the core, no coverage exclusions.
    SourceRules,
    /// Advisories, licences, bans, and duplicate versions, through `cargo-deny`.
    Deny,
    /// Known vulnerabilities, through `cargo-audit`.
    Audit,
    /// Undefined-behaviour checks for allowlisted `unsafe` code.
    Miri,
    /// Every page of the default theme meets what a browser and `axe-core` can check of WCAG 2.2 AA.
    Accessibility,
}

impl GuardrailName {
    /// Every guardrail, in run order.
    pub const ALL: [Self; 17] = [
        Self::Toolchain,
        Self::Fmt,
        Self::Clippy,
        Self::Tests,
        Self::Doctests,
        Self::Coverage,
        Self::Performance,
        Self::Benchmarks,
        Self::MobileAndroid,
        Self::MobileIos,
        Self::DependencyGraph,
        Self::Allowlist,
        Self::SourceRules,
        Self::Deny,
        Self::Audit,
        Self::Miri,
        Self::Accessibility,
    ];

    /// The name used on the command line and in the report.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Toolchain => "toolchain",
            Self::Fmt => "fmt",
            Self::Clippy => "clippy",
            Self::Tests => "tests",
            Self::Doctests => "doctests",
            Self::Coverage => "coverage",
            Self::Performance => "performance",
            Self::Benchmarks => "benchmarks",
            Self::MobileAndroid => "mobile-android",
            Self::MobileIos => "mobile-ios",
            Self::DependencyGraph => "dependency-graph",
            Self::Allowlist => "allowlist",
            Self::SourceRules => "source-rules",
            Self::Deny => "deny",
            Self::Audit => "audit",
            Self::Miri => "miri",
            Self::Accessibility => "accessibility",
        }
    }
}

impl clap::ValueEnum for GuardrailName {
    fn value_variants<'a>() -> &'a [Self] {
        &Self::ALL
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(self.as_str()))
    }
}

impl fmt::Display for GuardrailName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One rule violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The guardrail and rule broken, e.g. `dependency-graph: banned core crate`.
    pub rule: String,
    /// Where: `path:line`, a dependency path, a command, or an allowlist entry.
    pub location: String,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl Finding {
    /// Creates a finding.
    #[must_use]
    pub fn new(
        rule: impl Into<String>,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            rule: rule.into(),
            location: location.into(),
            message: message.into(),
        }
    }
}

/// The findings of a failed guardrail: never empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Findings(Vec<Finding>);

impl Findings {
    /// Wraps `findings`, or returns `None` if there are none.
    #[must_use]
    pub fn new(findings: Vec<Finding>) -> Option<Self> {
        (!findings.is_empty()).then_some(Self(findings))
    }

    /// The findings, in the order they were found.
    pub fn iter(&self) -> std::slice::Iter<'_, Finding> {
        self.0.iter()
    }

    /// How many findings there are; at least one.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.len()
    }
}

impl<'a> IntoIterator for &'a Findings {
    type Item = &'a Finding;
    type IntoIter = std::slice::Iter<'a, Finding>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// How a guardrail ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No rule was broken.
    Passed,
    /// No rule was broken, and these lines are worth knowing.
    PassedWith(Vec<String>),
    /// At least one rule was broken, or the guardrail could not run.
    Failed(Findings),
    /// The guardrail does not apply yet, for the reason given.
    NotApplicable(String),
}

impl Outcome {
    /// `Passed` if there are no findings, otherwise `Failed` with all of them.
    #[must_use]
    pub fn from_findings(findings: Vec<Finding>) -> Self {
        Findings::new(findings).map_or(Self::Passed, Self::Failed)
    }

    /// A failure with a single finding.
    #[must_use]
    pub fn failed(finding: Finding) -> Self {
        Self::Failed(Findings(vec![finding]))
    }
}

/// One guardrail's outcome and how long it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardrailResult {
    /// Which guardrail ran.
    pub name: GuardrailName,
    /// How it ended.
    pub outcome: Outcome,
    /// Wall-clock time it took.
    pub duration: Duration,
}

impl GuardrailResult {
    /// The result's lines in the report: its status line, then any findings.
    #[must_use]
    pub fn render(&self) -> String {
        let seconds = self.duration.as_secs_f64();
        let name = self.name.as_str();
        match &self.outcome {
            Outcome::Passed => format!("PASS  {name:<16}  {seconds:.1}s\n"),
            Outcome::PassedWith(notes) => notes.iter().fold(
                format!("PASS  {name:<16}  {seconds:.1}s\n"),
                |text, note| text + "      " + note + "\n",
            ),
            Outcome::NotApplicable(reason) => {
                format!("N/A   {name:<16}  {seconds:.1}s  {reason}\n")
            }
            Outcome::Failed(findings) => findings.into_iter().fold(
                format!("FAIL  {name:<16}  {seconds:.1}s\n"),
                |text, finding| text + &render_finding(finding),
            ),
        }
    }
}

fn render_finding(finding: &Finding) -> String {
    finding.message.lines().fold(
        format!("      {}: {}\n", finding.rule, finding.location),
        |text, line| text + "        " + line + "\n",
    )
}

/// The results of one `check`, in run order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    results: Vec<GuardrailResult>,
}

impl Report {
    /// A report of `results`, which are kept in the order given.
    #[must_use]
    pub const fn new(results: Vec<GuardrailResult>) -> Self {
        Self { results }
    }

    /// Every result, in run order.
    #[must_use]
    pub fn results(&self) -> &[GuardrailResult] {
        &self.results
    }

    /// True if no guardrail failed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.count(|o| matches!(o, Outcome::Failed(_))) == 0
    }

    /// The final line: how many guardrails passed, failed, and were not applicable.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} passed, {} failed, {} not applicable\n",
            self.count(|o| matches!(o, Outcome::Passed | Outcome::PassedWith(_))),
            self.count(|o| matches!(o, Outcome::Failed(_))),
            self.count(|o| matches!(o, Outcome::NotApplicable(_))),
        )
    }

    /// The whole report: every result, then the summary (contracts/xtask-cli.md).
    #[must_use]
    pub fn render(&self) -> String {
        self.results
            .iter()
            .map(GuardrailResult::render)
            .chain(std::iter::once(self.summary()))
            .collect()
    }

    fn count(&self, matches: impl Fn(&Outcome) -> bool) -> usize {
        self.results.iter().filter(|r| matches(&r.outcome)).count()
    }
}
