//! The integration tests of `xtask`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/temp.rs"]
mod temp;

mod allowlist;
mod benchmarks;
mod check;
mod cli;
mod coverage;
mod dependency_graph;
mod doc_engine;
mod doc_links;
mod miri;
mod mobile;
mod report;
mod request_path;
mod required_checks;
mod runner;
mod scheduled;
mod settings;
mod source_rules;
