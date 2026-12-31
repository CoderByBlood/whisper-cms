//! The integration tests of `adapter-index`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod archives;
mod around;
mod conformance;
mod files;
mod folder;
mod folders;
mod processes;
mod random_searches;
mod random_searches_functional;
mod resolve;
mod same_everywhere;
mod segments;
mod sitemap;
mod update;
