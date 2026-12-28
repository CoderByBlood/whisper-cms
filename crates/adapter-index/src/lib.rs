//! The content index adapter: the site's derived content index in one `tantivy` index, behind the
//! application's `IndexStore` port (specs/030-site-search research R7 and R15, docs/arc42 AD-118).
//! It holds nothing that cannot be rebuilt from Git, and a rebuild replaces it in one commit.

mod folder;
mod folders;
mod given;
mod layout;
mod lists;
mod reader;
mod rebuild;
mod search;
mod sitemap;
mod store;

pub use folder::IndexFolder;
pub use folders::SiteIndexes;
pub use reader::SiteReader;
pub use rebuild::SiteRebuild;
pub use sitemap::{SiteSitemap, SiteSitemapWriting};
pub use store::SiteIndex;
