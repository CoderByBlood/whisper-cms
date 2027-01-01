//! The integration tests of `adapter-secrets`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
mod support;

mod conformance;
mod crash;
mod format;
mod pem_files;
mod reference;
mod rights;
mod standard_keys;
mod store;
mod tamper;
