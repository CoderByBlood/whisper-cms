//! Conformance suites, one module per port (`conformance/<port>.rs`).
//!
//! A suite is a set of public functions that take the implementation under test and assert the
//! port's documented contract. Every adapter's `tests/` directory runs the suites for the ports it
//! implements, and this crate's own tests run each suite against its fake.

pub mod metrics;
