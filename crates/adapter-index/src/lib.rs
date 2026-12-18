//! The content index adapter: the site's derived content index in one `redb` database, behind
//! the application's `IndexStore` port (specs/010-content-index, research R1–R3, R7). The index
//! holds nothing that cannot be rebuilt from Git, and a rebuild replaces it in one transaction.

mod reader;
mod rebuild;
mod store;
mod tables;

pub use reader::RedbReader;
pub use rebuild::RedbRebuild;
pub use store::{INDEX_FILE, RedbIndex};
