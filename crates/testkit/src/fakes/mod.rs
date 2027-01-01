//! In-memory fakes of the application ports, one module per port (`fakes/<port>.rs`).
//!
//! Each fake implements its port trait and honors the port's documented contract; the matching
//! conformance suite proves it.

mod answers;
mod certificate_authority;
mod certificate_files;
mod certificate_use;
mod configuration_files;
mod content_files;
mod extension_states;
mod feed_markup;
mod folder;
mod front_matter;
mod handler_place;
mod index_store;
mod insertion_markup;
mod kept_snippets;
mod key_source;
mod markup;
mod metrics;
mod module_reader;
mod notes;
mod package_files;
mod package_place;
mod package_seal;
mod picture_reader;
mod places;
mod policy_engine;
mod proposing;
mod rendered_items;
mod repository;
mod repository_initializer;
mod request_phases;
mod sandbox;
mod secrets_store;
mod service_caller;
mod shared;
mod signatures;
mod site_files;
mod sitemap_filters;
mod sitemap_store;
mod surroundings;
mod templates;
mod theme_setting_file;
mod toolchain;

pub use answers::{FakeAnswers, Gate, menu_entry, page, plugin_widget, served_commit, site_page};
pub use certificate_authority::{Asked, FakeCertificateAuthority};
pub use certificate_files::FakeCertificateFiles;
pub use certificate_use::{FakeCertificateUse, fake_pair};
pub use configuration_files::{
    FakeConfigurationFiles, Step, identities_document, roles_document, settings_document,
    signers_document, site_document,
};
pub use content_files::FakeContentFiles;
pub use extension_states::FakeExtensionStates;
pub use feed_markup::FakeFeedMarkup;
pub use folder::MemoryFolder;
pub use front_matter::FakeFrontMatter;
pub use handler_place::{FakeHandlerPlace, FakeHandlerPlaces};
pub use index_store::{FakeIndex, FakeIndexStore, FakeRebuild};
pub use insertion_markup::FakeInsertionMarkup;
pub use kept_snippets::FakeKeptSnippets;
pub use key_source::{FakeKeySource, KeyStep};
pub use markup::FakeMarkup;
pub use metrics::{FakeMetrics, Recorded};
pub use module_reader::FakeModuleReader;
pub use notes::{FakeNote, FakeServed, FakeTold};
pub use package_files::FakePackageFiles;
pub use package_place::FakePackagePlace;
pub use package_seal::FakePackageSeal;
pub use picture_reader::FakePictureReader;
pub use places::FakePlaces;
pub use policy_engine::FakePolicyEngine;
pub use proposing::{FakeProposing, proposing, written_proposal};
pub use rendered_items::FakeRenderedItems;
pub use repository::{FakeCommit, FakeCredentials, FakeRemote, FakeRepositories, FakeRepository};
pub use repository_initializer::FakeRepositoryInitializer;
pub use request_phases::{Doing, Driven, FakeRequestPhases};
pub use sandbox::FakeSandbox;
pub use secrets_store::{FakeLock, FakeSecretsStore};
pub use service_caller::{Attempted, Called, FakeServiceCaller};
pub use shared::{FakeOutbound, FakeShared};
pub use signatures::FakeSignatures;
pub use site_files::FakeSiteFiles;
pub use sitemap_filters::{FakeFilter, FakeFilters};
pub use sitemap_store::FakeSitemapWriting;
pub use surroundings::FakeSurroundings;
pub use templates::{FakeCompiled, FakeTemplates};
pub use theme_setting_file::FakeThemeSetting;
pub use toolchain::{FakeProject, FakeToolchain};
