//! Shared test support for WhisperCMS: in-memory fakes of the application ports and the
//! conformance suites every implementation of a port must pass (Principle XVI, AD-035).
//!
//! Other crates use this crate only as a dev-dependency, so it is never part of a shipped binary.

pub mod conformance;
pub mod fakes;
