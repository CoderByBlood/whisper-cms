//! In-memory fakes of the application ports, one module per port (`fakes/<port>.rs`).
//!
//! Each fake implements its port trait and honors the port's documented contract; the matching
//! conformance suite proves it.

mod configuration_files;
mod key_source;
mod metrics;
mod policy_engine;
mod repository;
mod repository_initializer;
mod secrets_store;

pub use configuration_files::{
    FakeConfigurationFiles, Step, identities_document, roles_document, settings_document,
    site_document,
};
pub use key_source::FakeKeySource;
pub use metrics::{FakeMetrics, Recorded};
pub use policy_engine::FakePolicyEngine;
pub use repository::{FakeCredentials, FakeRemote, FakeRepositories, FakeRepository};
pub use repository_initializer::FakeRepositoryInitializer;
pub use secrets_store::FakeSecretsStore;
