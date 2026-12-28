//! Site configuration and local instance settings as checked values (Principles X and XI;
//! specs/004-site-configuration/data-model.md).
//!
//! Every type here is built only through a constructor that checks its rules, so an invalid value
//! cannot exist. Constructors fail with [`InvalidValue`], which names the broken rule and never
//! contains the rejected value, so a credential typed into the wrong setting is never echoed.

mod crawlers;
mod discovery;
mod feeds;
mod fingerprint;
mod invalid;
mod outbound;
mod settings;
pub(crate) mod site;
mod state;

pub use crawlers::{CrawlerName, CrawlerPath, CrawlerRules, CrawlerRulesError, Rules};
pub use discovery::{Discovery, KeptOut, NoPublic, SitemapSettings};
pub use feeds::{FeedEntries, FeedSettings, FeedText};
pub use fingerprint::Fingerprint;
pub use invalid::InvalidValue;
pub use outbound::{DirectHosts, OutboundSettings, ProxyAddress, ProxyUser};
pub use settings::{
    InstanceSettings, KeySourceSettings, RemoteAddress, RepositorySource, ServerSettings,
    SiteDirectory,
};
pub(crate) use site::text;
pub use site::{
    BaseAddress, BranchName, EnvironmentName, Environments, SchemaVersion, SiteConfiguration,
    SiteDescription, SiteTitle, TimeZoneName, time_zone_names,
};
pub use state::StateFingerprint;

/// The newest schema version of the site configuration this release reads and writes.
pub const SITE_SCHEMA: u32 = 1;

/// The newest schema version of the local instance settings this release reads and writes.
pub const SETTINGS_SCHEMA: u32 = 1;

/// The name of the site configuration file, at the root of the site repository.
pub const SITE_CONFIGURATION_FILE: &str = "site.toml";

/// The name of the instance's working copy of the site repository, inside the site directory.
pub const REPOSITORY_DIRECTORY: &str = "repository";

/// The folder of the derived content index, in the site directory beside the repository
/// (specs/010-content-index FR-004).
pub const INDEX_DIRECTORY: &str = "index";

/// The folder of what a server has to remember that is not in Git, in the site directory
/// (specs/039-live-content-updates research R14).
pub const OPERATIONS_DIRECTORY: &str = "ops";

/// The folder of copies that are made again when they are gone, in the site directory
/// (specs/018-server-runtime data-model.md).
pub const CACHE_DIRECTORY: &str = "cache";
