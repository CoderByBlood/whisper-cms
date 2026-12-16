//! In-memory fakes of the application ports, one module per port (`fakes/<port>.rs`).
//!
//! Each fake implements its port trait and honors the port's documented contract; the matching
//! conformance suite proves it. The first fake arrives with the first port.
