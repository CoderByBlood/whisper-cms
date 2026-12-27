//! What crawlers are told of a site: its sitemap and the files beside it (specs/038-sitemaps-discovery
//! data-model.md).

mod answered;
mod entry;
mod file;
mod icon;
mod not_added;
mod page;
mod robots;
mod xml;

pub use answered::{Addition, Answered, AnsweredProblem};
pub use entry::{Entry, EntryKind, MAX_ENTRY_ADDRESS};
pub use file::{DiscoveryFile, DiscoveryFiles, Section, SitemapFile};
pub use icon::{IconSize, SiteIcon};
pub use not_added::NotAdded;
pub use page::{PageMetadata, RobotsRule};
pub use robots::{Robots, RuleLeftOut, WhyLeftOut, robots};
pub use xml::{MAX_FILE_BYTES, MAX_FILE_ENTRIES, SitemapWriter, sitemap_index};
