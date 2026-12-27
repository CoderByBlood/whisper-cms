//! What crawlers are told of a site: the use cases of its sitemap and the ports they need
//! (specs/038-sitemaps-discovery).

mod added;
mod due;
mod entries;
mod files;
mod filter;
mod filters;
mod keep;
mod page;
mod ports;
mod review;
mod served;
mod write;

pub(crate) use added::addable;
pub use due::{Due, Sources, due, pauses};
pub(crate) use entries::Pass;
pub(crate) use filter::decide;
pub use filter::{Decided, SitemapFilters};
pub use filters::{SiteFilters, SitemapContent, resting};
pub use keep::KeptSitemap;
pub use ports::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
pub use review::{review_declared, review_robots};
pub use served::{RobotsFile, ServedDiscovery};
pub use write::{Written, write};
