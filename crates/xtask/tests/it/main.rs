//! The integration tests of `xtask`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/fake.rs"]
mod fake;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/locked.rs"]
mod locked;
#[path = "support/temp.rs"]
mod temp;

mod accessibility;
mod allowlist;
mod benchmarks;
mod check;
mod cli;
mod coverage;
mod default_theme;
mod dependency_graph;
mod doc_links;
mod miri;
mod mobile;
mod mutants;
mod reference_tests;
mod report;
mod request_path;
mod required_checks;
mod runner;
mod scheduled;
mod settings;
mod source_rules;
