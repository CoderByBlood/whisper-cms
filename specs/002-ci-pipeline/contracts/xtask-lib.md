# Contract: `xtask` library API (additions)

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Extends `specs/001-workspace-guardrails/contracts/xtask-lib.md`. Signatures are indicative; the
documented behavior is binding. Tests in `crates/xtask/tests/` use only these items.

## Reporting

```rust
pub enum GuardrailName { Toolchain, Fmt, Clippy, Tests, Doctests, Coverage, MobileAndroid, MobileIos,
                         DependencyGraph, Allowlist, SourceRules, Deny, Audit, Miri }
impl GuardrailName { pub const ALL: [Self; 13]; /* run order, as in xtask-cli.md */ }
```

## Workspace settings

```rust
pub struct XtaskSettings { pub admin_client_crates: Vec<String>, pub miri_toolchain: Option<String> }
/// Parses `[workspace.metadata.xtask]` from the root manifest text. Missing table → defaults
/// (no crates, no toolchain). Malformed values → Err with a message naming the key.
pub fn parse_settings(manifest: &str) -> Result<XtaskSettings, String>;
/// The `targets` list of `rust-toolchain.toml` text; empty if absent.
pub fn toolchain_targets(toolchain_file: &str) -> Result<Vec<String>, String>;
```

## Coverage

```rust
pub struct CoverageExport { pub platform: String, pub regions: Vec<CoverageRegion> }
pub struct CoverageRegion {
    pub path: String, pub start: (u32, u32), pub end: (u32, u32),
    pub count: u64, pub function_entry: bool,
}
/// Converts `cargo llvm-cov report --json` output into an export: keeps code regions of files
/// under `<root>/crates/*/src/`, rewrites paths relative to `root` with `/`, sums counts per
/// region. Err if the JSON is not an LLVM coverage export.
pub fn export_from_llvm_json(json: &str, root: &Path, platform: &str) -> Result<CoverageExport, String>;
pub fn export_to_json(export: &CoverageExport) -> String;
pub fn export_from_json(json: &str) -> Result<CoverageExport, String>; // rejects unknown format

pub struct Metric { pub covered: usize, pub total: usize }
pub struct MergedCoverage { pub lines: Metric, pub regions: Metric, pub functions: Metric,
                            pub uncovered: Vec<String> /* sorted `path:line:column` */ }
impl MergedCoverage { pub fn complete(&self) -> bool; pub fn render(&self) -> String; }
/// Pure merge per data-model.md.
pub fn merge_coverage(exports: &[CoverageExport]) -> MergedCoverage;
/// Reads exports from files and merges them; Err names the first bad file.
pub fn merge_coverage_files(paths: &[&Path]) -> Result<MergedCoverage, String>;
/// Runs `cargo llvm-cov report --json` through `runner` and writes the export to `output`.
pub fn write_coverage_export<R: ToolRunner>(root: &Path, output: &Path, platform: &str, runner: &R)
    -> Result<CoverageExport, String>;
/// The command-line forms: Ok is printed with exit 0, Err with exit 1.
pub fn coverage_export_command<R: ToolRunner>(root: &Path, output: &Path, platform: &str, runner: &R)
    -> Result<String, String>;
pub fn coverage_merge_command(paths: &[&Path]) -> Result<String, String>; // Err below 100 %
```

## Scheduled jobs and tracking issues

```rust
pub enum ScheduledJob { Audit, Mutants { quarter: Quarter, parts: NonZeroU16 } }
impl ScheduledJob { pub fn label(self) -> String; pub fn title(self) -> String; }
/// Runs the audit through `runner`, or reads what each part of the mutation testing left, and returns the
/// findings (empty when clean). Err when the results of a part are missing.
pub fn run_scheduled<R: ToolRunner>(job: ScheduledJob, root: &Path, runner: &R)
    -> Result<Vec<Finding>, String>;

pub struct OpenIssue { pub number: u64 }
pub enum IssueAction { Open { title: String, body: String },
                       Update { number: u64, body: String, comment: String },
                       Close { number: u64, comment: String },
                       Nothing }
/// Pure decision per the state table in data-model.md (the oldest open issue is updated).
pub fn issue_action(job: ScheduledJob, open: &[OpenIssue], findings: &[Finding], run_url: &str)
    -> IssueAction;
/// Lists open issues with the job's label and applies `action` through `gh`.
pub fn sync_issue<R: ToolRunner>(job: ScheduledJob, findings: &[Finding], run_url: &str,
                                 root: &Path, runner: &R) -> Result<IssueAction, String>;
pub fn describe_action(job: ScheduledJob, action: &IssueAction) -> String;
/// `cargo xtask scheduled`: runs the job, then syncs the issue, or with `dry_run` plans as if no
/// issue were open and calls no `gh`. Err (exit 1) when there are findings or anything fails.
pub fn scheduled_command<R: ToolRunner>(job: ScheduledJob, root: &Path, run_url: &str,
                                        dry_run: bool, runner: &R) -> Result<String, String>;
```

## Mutation testing

```rust
/// One of four quarters of the source files; `FromStr` reads `1` to `4`, `Display` writes it.
pub struct Quarter(..);
impl Quarter { pub fn of(path: &str) -> Self; } // by the FNV-1a hash of the path
/// The quarter's source files, without those left out (research R7). Err when there are none.
pub fn mutated_files(root: &Path, quarter: Quarter) -> Result<Vec<String>, String>;
/// `cargo xtask mutants`. Err when a tool fails; surviving mutants are results.
pub fn mutants_command<R: ToolRunner>(root: &Path, quarter: Quarter, part: Part, runner: &R)
    -> Result<String, String>;
/// Parses cargo-mutants' `missed.txt` / `timeout.txt` lines into findings.
pub fn mutant_findings(missed: &str, timed_out: &str) -> Vec<Finding>;
```

## Required checks

```rust
pub struct RequiredChecks { pub repository: String, pub ruleset: String,
                            pub integration_id: u64, pub checks: Vec<String> }
pub fn parse_required_checks(text: &str) -> Result<RequiredChecks, String>;
/// Pure: the ruleset JSON (as returned by the GitHub API) with its required_status_checks rule
/// replaced or added, every other field kept, read-only fields removed for the update request.
pub fn ruleset_with_checks(ruleset_json: &str, required: &RequiredChecks) -> Result<String, String>;
/// Required check names never reported among `check_runs_json` (GitHub's check-runs response).
pub fn unreported_checks(required: &RequiredChecks, check_runs_json: &str) -> Result<Vec<String>, String>;
/// The check names in a ruleset's required_status_checks rule.
pub fn ruleset_checks(ruleset_json: &str) -> Result<Vec<String>, String>;
pub struct RulesetUpdate { pub id: u64, pub ruleset: String /* request body */,
                           pub current: Vec<String>, pub unreported: Vec<String> }
pub const REQUIRED_CHECKS_FILE: &str = ".github/required-checks.toml";
/// Finds the ruleset by name with `gh api`, writes the update with `gh api --method PUT … --input
/// target/xtask/ruleset.json` unless `dry_run`, and lists the checks that never reported on the
/// latest commit of the default branch.
pub fn apply_required_checks<R: ToolRunner>(required: &RequiredChecks, root: &Path, runner: &R,
                                            dry_run: bool) -> Result<RulesetUpdate, String>;
/// `cargo xtask required-checks apply|show`; `file` is relative to `root`.
pub fn required_checks_command<R: ToolRunner>(root: &Path, file: &Path, apply: bool, dry_run: bool,
                                              runner: &R) -> Result<String, String>;
```
