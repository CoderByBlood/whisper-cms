//! The integration tests of `adapter-policy`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
mod support;

mod cedar_files;
mod conformance;
mod invariants;
mod properties;
mod role_matrix;
mod signers;
mod timing;
mod translate;
