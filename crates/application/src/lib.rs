//! The application circle of WhisperCMS: use cases and the ports they need.
//!
//! Ports are traits that outer crates implement (Principle I). This crate depends only on
//! `domain`, performs no I/O, and compiles for every supported platform without target-specific
//! code (Principle XVIII). Later features add the use cases and ports.

pub mod telemetry;
