//! In-memory fakes of the application ports, one module per port (`fakes/<port>.rs`).
//!
//! Each fake implements its port trait and honors the port's documented contract; the matching
//! conformance suite proves it.

mod configuration_files;
mod metrics;
mod policy_engine;
mod repository_initializer;

pub use configuration_files::{
    FakeConfigurationFiles, Step, identities_document, roles_document, settings_document,
    site_document,
};
pub use metrics::{FakeMetrics, Recorded};
pub use policy_engine::FakePolicyEngine;
pub use repository_initializer::FakeRepositoryInitializer;
