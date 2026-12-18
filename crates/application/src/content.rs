//! Posts and pages: reading content files, checking them against their schemas, and the rules
//! about the whole site (specs/009-posts-and-pages).
//!
//! Content files reach this module through the [`ContentFiles`] port and their front matter
//! through the [`FrontMatter`] port, so file access and formats stay in their adapter
//! (research R3). Problems never contain body text (FR-016).

mod check;
mod ports;
mod schema;
mod split;
mod terms;
mod validate;
mod write;

pub use check::{CONTENT_DIRECTORY, CheckedContent, check_content};
pub use ports::{ContentEntry, ContentFiles, EntryKind, FrontMatter, FrontMatterFormat};
pub use schema::{CONTENT_SCHEMA_VERSION, PAGE_SCHEMA, POST_SCHEMA};
pub use split::{MAX_FRONT_MATTER, Split, SplitError, split};
pub use terms::{MAX_TERMS_A_FILE, TAXONOMIES_DIRECTORY, TERM_SCHEMA, TERMS_SCHEMA};
pub use validate::{ContentFile, validate_content_file};
pub use write::{FieldValue, document, fields, write_content_file};
