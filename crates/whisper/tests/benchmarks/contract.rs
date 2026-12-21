//! Tests that this program keeps its contract
//! (specs/017-performance-benchmarks/contracts/benchmark-program.md), which the gate of
//! `cargo xtask check` relies on, and that every benchmark is registered as it should be. They are in
//! the program because Cargo does not tell one test program where another is.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::BTreeSet;
use std::process::{Command, Output, Stdio};

/// The tests, by name. Each fails by panicking.
pub const TESTS: &[(&str, fn())] = &[
    ("contract/listing", the_listing_is_what_test_runners_read),
    (
        "contract/filters",
        a_run_takes_the_benchmarks_its_filters_name,
    ),
    (
        "contract/registered",
        every_benchmark_is_registered_as_the_gate_needs_it,
    ),
    (
        "contract/prepared",
        work_and_times_come_from_a_prepared_folder,
    ),
    (
        "contract/failures",
        a_failure_is_told_apart_from_wrong_arguments,
    ),
];

/// Runs this program with `args`.
fn run(args: &[&str]) -> Output {
    Command::new(std::env::current_exe().unwrap())
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn printed(output: &Output) -> String {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// Asserts the run ended with `status` and a message that holds `message`.
fn refused(output: &Output, status: i32, message: &str) {
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(status), "{error}");
    assert!(error.contains(message), "{error}");
}

fn described() -> Vec<serde_json::Value> {
    serde_json::from_str(&printed(&run(&["--describe"]))).unwrap()
}

fn the_listing_is_what_test_runners_read() {
    let listed = printed(&run(&["--list", "--format", "terse"]));
    let names: Vec<&str> = listed
        .lines()
        .map(|line| line.strip_suffix(": test").unwrap())
        .collect();
    assert!(names.contains(&"policy/allowed"), "{names:?}");
    let described = described();
    let described: Vec<&str> = described
        .iter()
        .map(|benchmark| benchmark["name"].as_str().unwrap())
        .collect();
    let (contract, benchmarks): (Vec<&str>, Vec<&str>) =
        names.iter().partition(|name| name.starts_with("contract/"));
    assert_eq!(contract.len(), TESTS.len());
    assert_eq!(benchmarks, described);
    let ignored = run(&["--list", "--format", "terse", "--ignored"]);
    assert_eq!(printed(&ignored), "");
}

fn a_run_takes_the_benchmarks_its_filters_name() {
    let exact = printed(&run(&["--exact", "policy/allowed", "--nocapture"]));
    assert_eq!(exact, "policy/allowed ... ok\n");
    let part = printed(&run(&["policy/"]));
    assert_eq!(part, "policy/allowed ... ok\npolicy/denied ... ok\n");
    // A filter for the tests of another program names none here.
    assert_eq!(printed(&run(&["--exact", "policy"])), "");
    assert_eq!(printed(&run(&["no_such_test"])), "");
}

fn every_benchmark_is_registered_as_the_gate_needs_it() {
    let mut names = BTreeSet::new();
    for benchmark in described() {
        let name = benchmark["name"].as_str().unwrap().to_owned();
        let (group, rest) = name.split_once('/').unwrap();
        for part in [group, rest] {
            assert!(!part.is_empty(), "{name}");
            assert!(
                part.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{name}"
            );
        }
        assert!(benchmark["rounds"].as_u64().unwrap() >= 1, "{name}");
        if let Some(tolerance) = benchmark.get("tolerance") {
            let percent = tolerance["percent"].as_f64().unwrap();
            assert!(percent > 0.0 && percent <= 10.0, "{name}");
            assert!(
                !tolerance["reason"].as_str().unwrap().trim().is_empty(),
                "{name}"
            );
        }
        assert!(names.insert(name.clone()), "{name} is registered twice");
    }
    // A bound names another benchmark, and is a number of times over 0.
    for benchmark in described() {
        if let Some(bound) = benchmark.get("at_most") {
            let name = benchmark["name"].as_str().unwrap();
            let times = bound["times"].as_f64().unwrap();
            let of = bound["of"].as_str().unwrap();
            assert!(times.is_finite() && times > 0.0, "{name}");
            assert!(of != name && names.contains(of), "{name}");
        }
    }
}

fn work_and_times_come_from_a_prepared_folder() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().join("sites").display().to_string();
    assert_eq!(printed(&run(&["--prepare", &folder])), "");
    for rounds in ["0", "1"] {
        for name in ["policy/allowed", "resolution/item", "rendering/many-links"] {
            assert_eq!(printed(&run(&["--work", &folder, name, rounds])), "");
        }
    }
    let times = printed(&run(&["--time", &folder, "policy/allowed"]));
    let times: Vec<serde_json::Value> = serde_json::from_str(&times).unwrap();
    assert_eq!(times.len(), 1);
    assert_eq!(times[0]["name"], "policy/allowed");
    assert!(times[0]["nanoseconds"].as_f64().unwrap() > 0.0);
}

fn a_failure_is_told_apart_from_wrong_arguments() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().display().to_string();
    refused(
        &run(&["--work", &folder, "resolution/item", "1"]),
        1,
        "resolution/item",
    );
    refused(
        &run(&["--time", &folder, "resolution/item"]),
        1,
        "resolution/item",
    );
    for (args, message) in [
        (vec!["--work", &folder, "no/such", "1"], "no/such"),
        (vec!["--time", &folder, "no/such"], "no/such"),
        (vec!["--work", &folder, "policy/allowed", "many"], "many"),
        (vec!["--work", &folder], "--work"),
        (vec!["--prepare"], "--prepare"),
        (vec!["--no-such-option"], "--no-such-option"),
    ] {
        refused(&run(&args), 2, message);
    }
}
