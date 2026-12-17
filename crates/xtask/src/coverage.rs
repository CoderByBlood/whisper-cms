//! Coverage merged across platforms (Principle XVII.4, research R4, data-model.md "Coverage
//! export" and "Merged coverage").
//!
//! Each platform exports its code regions by source location; the merge counts a region as
//! covered when any platform, through any instantiation, executed it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::runner::{ToolError, ToolOutput, ToolRunner};
use crate::tools::failure_message;

const FORMAT: u32 = 1;
/// LLVM's kind for a code region; gap, skipped, expansion, and branch regions are not counted.
const CODE_REGION: u32 = 0;

/// One platform's coverage: every code region of the workspace's `crates/*/src/` files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageExport {
    /// The operating system that measured it: `linux`, `macos`, or `windows`.
    pub platform: String,
    /// The regions, sorted by path and position.
    pub regions: Vec<CoverageRegion>,
}

/// A code region and how often it ran.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoverageRegion {
    /// Workspace-relative path with `/` separators, under `crates/*/src/`.
    pub path: String,
    /// 1-based `(line, column)` where the region starts.
    pub start: (u32, u32),
    /// 1-based `(line, column)` where the region ends.
    pub end: (u32, u32),
    /// Execution count, summed over the instantiations in one export.
    pub count: u64,
    /// True when the region is the first region of a function.
    pub function_entry: bool,
}

#[derive(Serialize, Deserialize)]
struct ExportFile {
    format: u32,
    platform: String,
    regions: Vec<CoverageRegion>,
}

#[derive(Deserialize)]
struct LlvmExport {
    #[serde(rename = "type")]
    kind: String,
    data: Vec<LlvmData>,
}

#[derive(Deserialize)]
struct LlvmData {
    functions: Vec<LlvmFunction>,
}

/// `[line start, column start, line end, column end, count, file id, expanded file id, kind]`.
type LlvmRegion = (u32, u32, u32, u32, u64, usize, usize, u32);

#[derive(Deserialize)]
struct LlvmFunction {
    filenames: Vec<String>,
    regions: Vec<LlvmRegion>,
}

type Span = (String, (u32, u32), (u32, u32));
/// A region of one file: start, end, and whether it ran.
type LineSpan = ((u32, u32), (u32, u32), bool);

/// Converts `cargo llvm-cov report --json` output into an export: keeps the code regions of files
/// under `<root>/crates/*/src/`, rewrites their paths relative to `root` with `/`, and sums the
/// counts of each region over its instantiations.
///
/// # Errors
///
/// A message when `json` is not an LLVM coverage export.
pub fn export_from_llvm_json(
    json: &str,
    root: &Path,
    platform: &str,
) -> Result<CoverageExport, String> {
    let export: LlvmExport = serde_json::from_str(json)
        .map_err(|error| format!("is not an LLVM coverage export: {error}"))?;
    if export.kind != "llvm.coverage.json.export" {
        return Err(format!(
            "is not an LLVM coverage export: its type is `{}`",
            export.kind
        ));
    }
    let root = normalized_root(root);
    let mut regions: BTreeMap<Span, (u64, bool)> = BTreeMap::new();
    let workspace_regions = export
        .data
        .iter()
        .flat_map(|data| &data.functions)
        .flat_map(|function| {
            function
                .regions
                .iter()
                .enumerate()
                .filter(|(_, region)| region.7 == CODE_REGION)
                .filter_map(|(index, region)| {
                    function
                        .filenames
                        .get(region.5)
                        .and_then(|file| workspace_path(file, &root))
                        .map(|path| {
                            let span = (path, (region.0, region.1), (region.2, region.3));
                            (span, region.4, index == 0)
                        })
                })
        });
    for (span, count, entry) in workspace_regions {
        let merged = regions.entry(span).or_insert((0, false));
        merged.0 = merged.0.saturating_add(count);
        merged.1 |= entry;
    }
    Ok(CoverageExport {
        platform: platform.to_owned(),
        regions: regions
            .into_iter()
            .map(
                |((path, start, end), (count, function_entry))| CoverageRegion {
                    path,
                    start,
                    end,
                    count,
                    function_entry,
                },
            )
            .collect(),
    })
}

/// `root` with `/` separators, without a Windows verbatim prefix or a trailing `/`.
fn normalized_root(root: &Path) -> String {
    let text = root.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    text.trim_end_matches('/').to_owned()
}

/// The workspace-relative path of `file` when it is under `<root>/crates/<name>/src/`. Drive
/// letters and separators are compared without regard to case or style.
fn workspace_path(file: &str, root: &str) -> Option<String> {
    let file = file.replace('\\', "/");
    let file = file.strip_prefix("//?/").unwrap_or(&file);
    let (prefix, rest) = file.split_at_checked(root.len())?;
    let relative = rest
        .strip_prefix('/')
        .filter(|_| prefix.eq_ignore_ascii_case(root))?;
    let mut parts = relative.split('/');
    let in_src = parts.next() == Some("crates")
        && parts.next().is_some_and(|name| !name.is_empty())
        && parts.next() == Some("src");
    in_src.then(|| relative.to_owned())
}

/// The export as JSON (data-model.md "Coverage export").
#[must_use]
pub fn export_to_json(export: &CoverageExport) -> String {
    let file = ExportFile {
        format: FORMAT,
        platform: export.platform.clone(),
        regions: export.regions.clone(),
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Reads an export written by [`export_to_json`].
///
/// # Errors
///
/// A message when `json` is not an export or its `format` is not 1.
pub fn export_from_json(json: &str) -> Result<CoverageExport, String> {
    let file: ExportFile =
        serde_json::from_str(json).map_err(|error| format!("is not a coverage export: {error}"))?;
    if file.format == FORMAT {
        Ok(CoverageExport {
            platform: file.platform,
            regions: file.regions,
        })
    } else {
        Err(format!(
            "has export format {}, but this version of xtask reads format {FORMAT}",
            file.format
        ))
    }
}

/// Covered and total units of one metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metric {
    /// Units that ran.
    pub covered: usize,
    /// Units that exist.
    pub total: usize,
}

impl Metric {
    fn of(units: impl Iterator<Item = bool>) -> Self {
        units.fold(Self::default(), |metric, covered| Self {
            covered: metric.covered + usize::from(covered),
            total: metric.total + 1,
        })
    }

    const fn complete(self) -> bool {
        self.covered == self.total
    }

    /// `covered/total p.pp %`, where an empty metric is 100.00 %.
    fn render(self) -> String {
        let hundredths = (self.covered * 10_000)
            .checked_div(self.total)
            .unwrap_or(10_000);
        format!(
            "{}/{} {}.{:02} %",
            self.covered,
            self.total,
            hundredths / 100,
            hundredths % 100
        )
    }
}

/// Coverage merged across platforms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedCoverage {
    /// Lines that some code region spans.
    pub lines: Metric,
    /// Code regions, identified by path and span.
    pub regions: Metric,
    /// Functions, identified by their first region.
    pub functions: Metric,
    /// Every uncovered region as `path:line:column`, sorted.
    pub uncovered: Vec<String>,
}

impl MergedCoverage {
    /// True when every line, region, and function is covered.
    #[must_use]
    pub const fn complete(&self) -> bool {
        self.lines.complete() && self.regions.complete() && self.functions.complete()
    }

    /// One line per metric, then each uncovered location.
    #[must_use]
    pub fn render(&self) -> String {
        let metrics = format!(
            "lines      {}\nregions    {}\nfunctions  {}\n",
            self.lines.render(),
            self.regions.render(),
            self.functions.render()
        );
        let uncovered = self
            .uncovered
            .iter()
            .map(|location| format!("uncovered  {location}\n"))
            .collect::<Vec<_>>()
            .concat();
        metrics + &uncovered
    }
}

/// Merges exports (data-model.md "Merged coverage"): a region is covered when any export ran it;
/// a function when its first region is covered; a line when a region starting on it is covered,
/// or, when none starts on it, the innermost region spanning it is.
#[must_use]
pub fn merge_coverage(exports: &[CoverageExport]) -> MergedCoverage {
    let mut regions: BTreeMap<Span, (bool, bool)> = BTreeMap::new();
    for region in exports.iter().flat_map(|export| &export.regions) {
        let merged = regions
            .entry((region.path.clone(), region.start, region.end))
            .or_insert((false, false));
        merged.0 |= region.count > 0;
        merged.1 |= region.function_entry;
    }
    let mut by_file: BTreeMap<&str, Vec<LineSpan>> = BTreeMap::new();
    for ((path, start, end), (covered, _)) in &regions {
        by_file
            .entry(path.as_str())
            .or_default()
            .push((*start, *end, *covered));
    }
    let lines = Metric::of(by_file.values().flat_map(|spans| line_coverage(spans)));
    MergedCoverage {
        lines,
        regions: Metric::of(regions.values().map(|(covered, _)| *covered)),
        functions: Metric::of(
            regions
                .values()
                .filter(|(_, entry)| *entry)
                .map(|(covered, _)| *covered),
        ),
        uncovered: regions
            .iter()
            .filter(|(_, (covered, _))| !covered)
            .map(|((path, start, _), _)| format!("{path}:{}:{}", start.0, start.1))
            .collect(),
    }
}

/// Whether each line spanned by `spans` (one file's regions) is covered.
fn line_coverage(spans: &[LineSpan]) -> Vec<bool> {
    let lines: BTreeSet<u32> = spans
        .iter()
        .flat_map(|(start, end, _)| start.0..=end.0)
        .collect();
    lines
        .into_iter()
        .map(|line| {
            let starting: Vec<bool> = spans
                .iter()
                .filter(|(start, _, _)| start.0 == line)
                .map(|(_, _, covered)| *covered)
                .collect();
            if starting.is_empty() {
                spans
                    .iter()
                    .filter(|(start, end, _)| start.0 < line && line <= end.0)
                    .min_by_key(|(start, end, _)| (end.0 - start.0, end.1.abs_diff(start.1)))
                    .is_some_and(|(_, _, covered)| *covered)
            } else {
                starting.into_iter().any(|covered| covered)
            }
        })
        .collect()
}

/// Exports the coverage of the last test run in `root` to `output`, measured on `platform`.
///
/// # Errors
///
/// A message when `cargo llvm-cov report --json` fails, its output is not an export, or `output`
/// cannot be written.
pub fn write_coverage_export<R: ToolRunner>(
    root: &Path,
    output: &Path,
    platform: &str,
    runner: &R,
) -> Result<CoverageExport, String> {
    let report = runner.run("cargo", &["llvm-cov", "report", "--json"], root);
    finish_export(root, output, platform, report)
}

fn finish_export(
    root: &Path,
    output: &Path,
    platform: &str,
    report: Result<ToolOutput, ToolError>,
) -> Result<CoverageExport, String> {
    let report = report.map_err(|error| error.to_string())?;
    if !report.success() {
        return Err(format!(
            "`cargo llvm-cov report --json` failed; run `cargo xtask check` first so there is \
             coverage data to export\n{}",
            failure_message(&report)
        ));
    }
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let export = export_from_llvm_json(&report.stdout, &root, platform)
        .map_err(|message| format!("the coverage report {message}"))?;
    fs::write(output, export_to_json(&export))
        .map_err(|error| format!("{} could not be written: {error}", output.display()))?;
    Ok(export)
}

/// Reads the exports at `paths` and merges them.
///
/// # Errors
///
/// A message naming the first file that cannot be read or is not an export.
pub fn merge_coverage_files(paths: &[&Path]) -> Result<MergedCoverage, String> {
    paths
        .iter()
        .map(|path| {
            fs::read_to_string(path)
                .map_err(|error| format!("could not be read: {error}"))
                .and_then(|text| export_from_json(&text))
                .map_err(|message| format!("{} {message}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|exports| merge_coverage(&exports))
}

/// `cargo xtask coverage export`: [`write_coverage_export`], described for the command line.
///
/// # Errors
///
/// As [`write_coverage_export`].
pub fn coverage_export_command<R: ToolRunner>(
    root: &Path,
    output: &Path,
    platform: &str,
    runner: &R,
) -> Result<String, String> {
    describe_export(
        write_coverage_export(root, output, platform, runner),
        output,
    )
}

fn describe_export(
    export: Result<CoverageExport, String>,
    output: &Path,
) -> Result<String, String> {
    export.map(|export| {
        format!(
            "wrote {} regions measured on {} to {}\n",
            export.regions.len(),
            export.platform,
            output.display()
        )
    })
}

/// `cargo xtask coverage merge`: the merged report when coverage is complete.
///
/// # Errors
///
/// The report and the reason when any metric is below 100 %, or the message of
/// [`merge_coverage_files`].
pub fn coverage_merge_command(paths: &[&Path]) -> Result<String, String> {
    merge_coverage_files(paths).and_then(|merged| {
        if merged.complete() {
            Ok(merged.render())
        } else {
            Err(format!(
                "{}merged coverage is below 100 %; cover each location above with a contract \
                 test, or remove the code (Principle XVII)",
                merged.render()
            ))
        }
    })
}
