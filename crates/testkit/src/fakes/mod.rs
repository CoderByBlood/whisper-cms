//! In-memory fakes of the application ports, one module per port (`fakes/<port>.rs`).
//!
//! Each fake implements its port trait and honors the port's documented contract; the matching
//! conformance suite proves it.

mod configuration_files;
mod content_files;
mod front_matter;
mod index_store;
mod key_source;
mod markup;
mod metrics;
mod policy_engine;
mod repository;
mod repository_initializer;
mod secrets_store;
mod signatures;

pub use configuration_files::{
    FakeConfigurationFiles, Step, identities_document, roles_document, settings_document,
    signers_document, site_document,
};
pub use content_files::FakeContentFiles;
pub use front_matter::FakeFrontMatter;
pub use index_store::{FakeIndex, FakeIndexStore, FakeRebuild};
pub use key_source::FakeKeySource;
pub use markup::FakeMarkup;
pub use metrics::{FakeMetrics, Recorded};
pub use policy_engine::FakePolicyEngine;
pub use repository::{FakeCommit, FakeCredentials, FakeRemote, FakeRepositories, FakeRepository};
pub use repository_initializer::FakeRepositoryInitializer;
pub use secrets_store::FakeSecretsStore;
pub use signatures::FakeSignatures;
