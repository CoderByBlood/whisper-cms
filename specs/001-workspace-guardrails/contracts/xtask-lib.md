# Contract: `xtask` library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

`xtask` is a library plus a thin binary. The library's public items are its contracts; tests in
`crates/xtask/tests/` exercise only these (Principle XVI). Signatures are indicative; the
documented behavior is binding. Every function is pure except where it says it reads files or runs
a tool.

## Reporting

```rust
pub enum GuardrailName { Toolchain, Fmt, Clippy, Tests, Doctests, Coverage, Timing, Mobile,
                         DependencyGraph, Allowlist, SourceRules, Deny, Audit, Miri }
impl GuardrailName {
    pub const ALL: [Self; 14];                 // run order
    pub const fn as_str(self) -> &'static str; // the command-line name; also `Display`
}
pub struct Finding { pub rule: String, pub location: String, pub message: String }
impl Finding { pub fn new(rule, location, message) -> Self; }
/// The findings of a failed guardrail: never empty.
pub struct Findings(/* private */);
impl Findings {
    pub fn new(findings: Vec<Finding>) -> Option<Self>; // None if empty
    pub fn iter(&self) -> impl Iterator<Item = &Finding>;
    pub fn count(&self) -> usize;
}
pub enum Outcome { Passed, PassedWith(Vec<String>), Failed(Findings), NotApplicable(String) }
impl Outcome {
    pub fn from_findings(findings: Vec<Finding>) -> Self; // Passed if empty
    pub fn failed(finding: Finding) -> Self;
}
pub struct GuardrailResult { pub name: GuardrailName, pub outcome: Outcome, pub duration: Duration }
impl GuardrailResult { pub fn render(&self) -> String; } // its lines in the report
pub struct Report { /* results in run order */ }

impl Report {
    pub const fn new(results: Vec<GuardrailResult>) -> Self;
    pub fn results(&self) -> &[GuardrailResult];
    /// True if no guardrail failed.
    pub fn passed(&self) -> bool;
    /// The summary line, e.g. `11 passed, 1 failed, 1 not applicable`.
    pub fn summary(&self) -> String;
    /// Renders the output described in xtask-cli.md.
    pub fn render(&self) -> String;
}
```

## Running tools

```rust
pub struct ToolOutput { pub status: i32, pub stdout: String, pub stderr: String }
impl ToolOutput {
    pub const fn success(&self) -> bool; // status 0
    pub fn combined(&self) -> String;    // stdout then stderr, trimmed
}
pub enum ToolError { NotFound { program: String }, Io { program: String, message: String } }

/// Runs external programs. Consumed through generics (Principle II).
pub trait ToolRunner {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError>;
}

/// The real runner, using operating-system processes.
pub struct ProcessRunner;
impl ToolRunner for ProcessRunner { /* … */ }
```

## Checks

```rust
/// Runs the selected guardrails against the workspace at `root` and returns every result.
/// Never stops at a failure. Reads files under `root`; runs tools through `runner`.
/// Each selected guardrail runs once, in contract order, whatever the order of `selected`.
pub fn check<R: ToolRunner>(root: &Path, selected: &[GuardrailName], runner: &R) -> Report;

/// `check` with the banned core crate list given as text (`check` uses `BANNED_CORE_CRATES`,
/// the shipped `banned-core-crates.toml`), calling `on_result` as each guardrail finishes.
/// `part`, such as `2/3`, is the part of their tests that `tests` and `timing` run; `None` runs them all.
pub fn check_with<R: ToolRunner, F: FnMut(&GuardrailResult)>(
    root: &Path, selected: &[GuardrailName], part: Option<Part>, runner: &R, banned_list: &str, on_result: F,
) -> Report;

/// Parses `banned-core-crates.toml`. Duplicate names, unknown categories, and invalid TOML are
/// findings.
pub fn parse_banned_list(text: &str) -> Result<BannedList, Vec<Finding>>;

/// Disallowed edges and banned crates reachable from the core, from `cargo metadata` output.
pub fn dependency_graph_findings(metadata: &Metadata, banned: &BannedList) -> Vec<Finding>;

/// Parses `allowlist.toml` text. Each `plan` must name an existing file under `root`. Errors name
/// the entry or the parse error.
pub fn parse_allowlist(text: &str, root: &Path) -> Result<Allowlist, Vec<Finding>>;

/// Unlisted `dyn` and `unsafe` uses and stale entries, given the parsed sources of the workspace.
pub fn allowlist_findings(sources: &[SourceFile], allowlist: &Allowlist) -> Vec<Finding>;

/// `cfg(test)` in `src/`, target-specific `cfg` in the core, and coverage exclusions.
pub fn source_rule_findings(sources: &[SourceFile], config_files: &[ConfigFile]) -> Vec<Finding>;
```

`SourceFile` is a workspace-relative path (`/` separators) with its text, built with
`SourceFile::new(path, text)`; `ConfigFile` likewise. `Allowlist` exposes its `dyn_entries` and
`unsafe_entries`; `BannedList::category(name)` says whether and why a crate is banned. Parsing failures
of a source file are findings, not panics.
