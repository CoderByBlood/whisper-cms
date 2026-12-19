//! The integration tests of `adapter-index`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod archives;
mod conformance;
mod files;
mod resolve;
