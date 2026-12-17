//! Contract tests for coverage export and merge (contracts/xtask-lib.md "Coverage", data-model.md
//! "Coverage export" and "Merged coverage").

#[path = "support/temp.rs"]
mod temp;

use std::path::Path;

use xtask::{
    CoverageExport, CoverageRegion, Metric, ToolError, ToolOutput, ToolRunner,
    coverage_export_command, coverage_merge_command, export_from_json, export_from_llvm_json,
    export_to_json, merge_coverage, merge_coverage_files, write_coverage_export,
};

use temp::temp_workspace;

/// An LLVM export with the given functions, each `(filenames, regions)`.
fn llvm(functions: &[(&[&str], &[[u64; 8]])]) -> String {
    let functions: Vec<String> = functions
        .iter()
        .map(|(files, regions)| {
            let files: Vec<String> = files.iter().map(|f| format!("{f:?}")).collect();
            let regions: Vec<String> = regions.iter().map(|r| format!("{r:?}")).collect();
            format!(
                r#"{{"name":"f","count":1,"branches":[],"mcdc_records":[],"filenames":[{}],"regions":[{}]}}"#,
                files.join(","),
                regions.join(",")
            )
        })
        .collect();
    format!(
        r#"{{"type":"llvm.coverage.json.export","version":"3.1.0","data":[{{"files":[],"totals":{{}},"functions":[{}]}}]}}"#,
        functions.join(",")
    )
}

fn region(
    path: &str,
    start: (u32, u32),
    end: (u32, u32),
    count: u64,
    entry: bool,
) -> CoverageRegion {
    CoverageRegion {
        path: path.to_owned(),
        start,
        end,
        count,
        function_entry: entry,
    }
}

const LIB: &str = "crates/xtask/src/lib.rs";

#[test]
fn only_code_regions_of_workspace_sources_are_exported_and_instantiations_are_summed() {
    let json = llvm(&[
        (
            &[
                "/work/ws/crates/xtask/src/lib.rs",
                "/home/u/.cargo/registry/src/serde/src/lib.rs",
            ],
            &[
                [3, 1, 5, 2, 2, 0, 0, 0],  // function entry, code
                [4, 5, 4, 9, 0, 0, 0, 0],  // code, not run
                [4, 9, 4, 10, 0, 0, 0, 3], // gap
                [6, 1, 6, 4, 0, 0, 0, 2],  // skipped
                [7, 1, 7, 9, 5, 0, 1, 1],  // expansion
                [1, 1, 1, 9, 9, 1, 0, 0],  // dependency
            ],
        ),
        // A second instantiation of the same generic function.
        (
            &["/work/ws/crates/xtask/src/lib.rs"],
            &[[3, 1, 5, 2, 1, 0, 0, 0], [4, 5, 4, 9, 4, 0, 0, 0]],
        ),
        (
            &["/work/ws/crates/xtask/tests/it.rs"],
            &[[1, 1, 2, 2, 1, 0, 0, 0]],
        ),
        (
            &["/work/ws/build.rs", "/work/wsx/crates/a/src/lib.rs"],
            &[[1, 1, 2, 2, 1, 0, 0, 0], [1, 1, 2, 2, 1, 1, 0, 0]],
        ),
        (
            &["/work/ws/crates//src/lib.rs"],
            &[[1, 1, 2, 2, 1, 0, 0, 0]],
        ),
    ]);
    let export = export_from_llvm_json(&json, Path::new("/work/ws/"), "linux");
    assert_eq!(
        export,
        Ok(CoverageExport {
            platform: "linux".into(),
            regions: vec![
                region(LIB, (3, 1), (5, 2), 3, true),
                region(LIB, (4, 5), (4, 9), 4, false)
            ],
        })
    );
}

#[test]
fn windows_paths_become_relative_with_forward_slashes() {
    let json = llvm(&[(
        &["c:\\work\\ws\\crates\\xtask\\src\\lib.rs"],
        &[[1, 1, 2, 2, 0, 0, 0, 0]],
    )]);
    for root in ["C:\\work\\ws", "\\\\?\\C:\\work\\ws"] {
        let export = export_from_llvm_json(&json, Path::new(root), "windows");
        assert_eq!(
            export.map(|e| e.regions),
            Ok(vec![region(LIB, (1, 1), (2, 2), 0, true)]),
            "{root}"
        );
    }
}

#[test]
fn input_that_is_not_an_llvm_export_is_rejected() {
    for json in [
        "{",
        r#"{"type":"other","data":[]}"#,
        r#"{"type":"llvm.coverage.json.export","data":[{"functions":[{"filenames":[],"regions":[[1,2]]}]}]}"#,
    ] {
        assert!(
            export_from_llvm_json(json, Path::new("/w"), "linux").is_err(),
            "{json}"
        );
    }
}

#[test]
fn exports_round_trip_and_unknown_formats_are_rejected() {
    let export = CoverageExport {
        platform: "macos".into(),
        regions: vec![region(LIB, (1, 1), (2, 2), 7, true)],
    };
    let json = export_to_json(&export);
    assert!(json.contains("\"format\": 1"), "{json}");
    assert_eq!(export_from_json(&json), Ok(export));
    let future = json.replace("\"format\": 1", "\"format\": 2");
    assert!(export_from_json(&future).is_err_and(|e| e.contains("format 2")));
    assert!(export_from_json("[]").is_err());
}

fn export(platform: &str, regions: Vec<CoverageRegion>) -> CoverageExport {
    CoverageExport {
        platform: platform.into(),
        regions,
    }
}

#[test]
fn a_region_run_on_one_platform_only_counts_as_covered() {
    let linux = export(
        "linux",
        vec![
            region(LIB, (1, 1), (3, 2), 1, true),
            region(LIB, (2, 5), (2, 9), 0, false),
        ],
    );
    let windows = export(
        "windows",
        vec![
            region(LIB, (1, 1), (3, 2), 1, true),
            region(LIB, (2, 5), (2, 9), 2, false),
        ],
    );
    let merged = merge_coverage(&[linux.clone(), windows]);
    assert!(merged.complete(), "{}", merged.render());
    assert_eq!(
        merged.regions,
        Metric {
            covered: 2,
            total: 2
        }
    );
    assert_eq!(
        merged.functions,
        Metric {
            covered: 1,
            total: 1
        }
    );
    assert_eq!(
        merged.lines,
        Metric {
            covered: 3,
            total: 3
        }
    );
    let alone = merge_coverage(&[linux]);
    assert!(!alone.complete());
    assert_eq!(alone.uncovered, vec![format!("{LIB}:2:5")]);
}

#[test]
fn lines_follow_the_regions_that_start_on_them_or_else_the_innermost_spanning_region() {
    // Function body 1–9 runs; an inner block 3–5 never runs; line 7 starts a region that runs
    // and one that does not.
    let merged = merge_coverage(&[export(
        "linux",
        vec![
            region(LIB, (1, 1), (9, 2), 1, true),
            region(LIB, (3, 5), (5, 6), 0, false),
            region(LIB, (7, 5), (7, 9), 1, false),
            region(LIB, (7, 12), (7, 20), 0, false),
            region("crates/xtask/src/other.rs", (1, 1), (1, 9), 0, true),
        ],
    )]);
    // Lines 1–9 of lib.rs: 3, 4, 5 are uncovered (4 lies inside the unrun block); 7 is covered.
    assert_eq!(
        merged.lines,
        Metric {
            covered: 6,
            total: 10
        }
    );
    assert_eq!(
        merged.functions,
        Metric {
            covered: 1,
            total: 2
        }
    );
    assert_eq!(
        merged.regions,
        Metric {
            covered: 2,
            total: 5
        }
    );
    assert_eq!(
        merged.uncovered,
        vec![
            "crates/xtask/src/lib.rs:3:5",
            "crates/xtask/src/lib.rs:7:12",
            "crates/xtask/src/other.rs:1:1",
        ]
    );
    let text = merged.render();
    assert!(text.contains("lines      6/10 60.00 %"), "{text}");
    assert!(text.contains("functions  1/2 50.00 %"), "{text}");
    assert!(
        text.contains("uncovered  crates/xtask/src/lib.rs:7:12"),
        "{text}"
    );
}

#[test]
fn nothing_to_merge_is_complete() {
    let merged = merge_coverage(&[]);
    assert!(merged.complete());
    assert!(merged.render().contains("regions    0/0 100.00 %"));
}

/// Answers `cargo llvm-cov report --json` with a fixed result.
struct Report(Result<ToolOutput, ToolError>);

impl ToolRunner for Report {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        assert_eq!(
            (program, args),
            ("cargo", &["llvm-cov", "report", "--json"][..])
        );
        self.0.clone()
    }
}

fn ok(stdout: String) -> Report {
    Report(Ok(ToolOutput {
        status: 0,
        stdout,
        stderr: String::new(),
    }))
}

#[test]
fn the_export_command_writes_the_last_runs_coverage() -> Result<(), String> {
    let root = temp_workspace("coverage-export", &[("Cargo.toml", b"[workspace]\n")])?;
    let root = std::fs::canonicalize(&root).map_err(|e| e.to_string())?;
    let file = root.join("crates/x/src/lib.rs");
    let runner = ok(llvm(&[(
        &[file.to_string_lossy().as_ref()],
        &[[1, 1, 2, 2, 1, 0, 0, 0]],
    )]));
    let output = root.join("coverage-linux.json");
    let export = write_coverage_export(&root, &output, "linux", &runner)?;
    assert_eq!(
        export.regions,
        vec![region("crates/x/src/lib.rs", (1, 1), (2, 2), 1, true)]
    );
    let written = std::fs::read_to_string(&output).map_err(|e| e.to_string())?;
    assert_eq!(export_from_json(&written), Ok(export));
    Ok(())
}

#[test]
fn the_export_command_fails_without_coverage_data_or_with_bad_output() -> Result<(), String> {
    let root = temp_workspace("coverage-export-fail", &[("Cargo.toml", b"[workspace]\n")])?;
    let output = root.join("out.json");
    let failed = Report(Ok(ToolOutput {
        status: 1,
        stdout: String::new(),
        stderr: "error: no profraw files".into(),
    }));
    let error = write_coverage_export(&root, &output, "linux", &failed)
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("cargo xtask check") && error.contains("no profraw"),
        "{error}"
    );
    let missing = Report(Err(ToolError::NotFound {
        program: "cargo".into(),
    }));
    assert!(write_coverage_export(&root, &output, "linux", &missing).is_err());
    let garbage = write_coverage_export(&root, &output, "linux", &ok("nope".into()));
    assert!(garbage.is_err_and(|e| e.contains("coverage report")));
    let unwritable = root.join("no/such/dir/out.json");
    let error = write_coverage_export(&root, &unwritable, "linux", &ok(llvm(&[])));
    assert!(error.is_err_and(|e| e.contains("could not be written")));
    // A root that does not exist is used as given.
    let gone = root.join("gone");
    assert!(write_coverage_export(&gone, &output, "linux", &ok(llvm(&[]))).is_ok());
    Ok(())
}

#[test]
fn merging_files_names_the_first_bad_one() -> Result<(), String> {
    let good = export_to_json(&export("linux", vec![region(LIB, (1, 1), (1, 2), 1, true)]));
    let root = temp_workspace(
        "coverage-merge",
        &[("good.json", good.as_bytes()), ("bad.json", b"{}")],
    )?;
    let merged = merge_coverage_files(&[&root.join("good.json")])?;
    assert!(merged.complete());
    for (name, expected) in [
        ("bad.json", "bad.json"),
        ("missing.json", "could not be read"),
    ] {
        let error = merge_coverage_files(&[&root.join("good.json"), &root.join(name)])
            .err()
            .unwrap_or_default();
        assert!(error.contains(expected), "{error}");
    }
    Ok(())
}

#[test]
fn the_export_command_describes_what_it_wrote() -> Result<(), String> {
    let root = temp_workspace("coverage-export-command", &[])?;
    let output = root.join("c.json");
    let message = coverage_export_command(&root, &output, "windows", &ok(llvm(&[])))?;
    assert!(
        message.contains("wrote 0 regions measured on windows"),
        "{message}"
    );
    assert!(
        coverage_export_command(&root, &root.join("x/y/z.json"), "windows", &ok(llvm(&[])))
            .is_err()
    );
    Ok(())
}

#[test]
fn the_merge_command_fails_below_100_percent_with_the_report() -> Result<(), String> {
    let full = export_to_json(&export("linux", vec![region(LIB, (1, 1), (1, 2), 1, true)]));
    let partial = export_to_json(&export("linux", vec![region(LIB, (1, 1), (1, 2), 0, true)]));
    let root = temp_workspace(
        "coverage-merge-command",
        &[
            ("full.json", full.as_bytes()),
            ("partial.json", partial.as_bytes()),
        ],
    )?;
    let report = coverage_merge_command(&[&root.join("full.json")])?;
    assert!(report.contains("regions    1/1 100.00 %"), "{report}");
    let error = coverage_merge_command(&[&root.join("partial.json")])
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("uncovered  crates/xtask/src/lib.rs:1:1") && error.contains("below 100 %"),
        "{error}"
    );
    Ok(())
}

#[test]
fn files_with_paths_shorter_than_the_root_are_dropped() {
    let json = llvm(&[(&["/w"], &[[1, 1, 2, 2, 1, 0, 0, 0]])]);
    let export = export_from_llvm_json(&json, Path::new("/work/ws"), "linux");
    assert_eq!(export.map(|e| e.regions), Ok(Vec::new()));
}
