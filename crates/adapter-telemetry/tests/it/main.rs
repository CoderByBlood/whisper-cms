//! The integration tests of `adapter-telemetry`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
mod support;

mod export;
mod metrics_conformance;
mod settings;
mod subscriber;
