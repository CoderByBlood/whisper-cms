//! The integration tests of `adapter-git`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/objects.rs"]
mod objects;
mod support;

mod clone;
mod conformance;
mod files;
mod history;
mod https;
mod initialize;
mod package;
mod pull;
mod read;
mod reference;
mod references;
mod time_limits;
mod uncommitted;
mod verify;
mod working_copy;
