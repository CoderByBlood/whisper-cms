//! Posts and pages: reading content files, checking them against their schemas, and the rules
//! about the whole site (specs/009-posts-and-pages).
//!
//! Content files reach this module through the [`ContentFiles`] port and their front matter
//! through the [`FrontMatter`] port, so file access and formats stay in their adapter
//! (research R3). Problems never contain body text (FR-016).

mod addresses;
mod asking;
mod check;
pub(crate) mod fields;
mod front_page;
mod icon;
mod links;
mod media;
mod media_files;
pub(crate) use links::refused_words;
mod patterns;
mod ports;
mod schema;
mod split;
mod templates;
mod terms;
mod validate;
mod write;

pub(crate) use addresses::{Pages, item_context, named_addresses, pages_of, reserved_words};
pub use asking::Asked;
pub(crate) use asking::{Asker, Asking, ShownItems, look_up_for_plugin};
pub use check::{
    CONTENT_DIRECTORY, CheckedContent, Document, FromLibrary, check_changed, check_content,
};
pub(crate) use check::{SiteFile, body_of, site_file};
pub use front_page::review_front_page;
pub use icon::site_icon;
pub(crate) use media::meant;
pub(crate) use media::{Named, Wanted, not_there};
pub use media_files::MediaFiles;
pub(crate) use media_files::MediaFolder;
pub use ports::{ContentEntry, ContentFiles, EntryKind, Formats, FrontMatter, FrontMatterFormat};
pub use schema::{CONTENT_SCHEMA_VERSION, PAGE_SCHEMA, POST_SCHEMA};
pub use split::{MAX_FRONT_MATTER, Split, SplitError, split};
pub use templates::review_templates;
pub(crate) use terms::term_file;
pub use terms::{MAX_TERMS_A_FILE, TAXONOMIES_DIRECTORY, TERM_SCHEMA, TERMS_SCHEMA};
pub use validate::{ContentFile, SiteRules, validate_content_file};
pub(crate) use validate::{inspect, moved};
pub use write::{FieldValue, custom_fields, document, fields, write_content_file};

/// The values of the `kind` label of content metrics: posts, pages, and every declared type
/// together, so no type's slug is recorded (specs/013-custom-content-types research R14).
pub(crate) const KIND_LABELS: [&str; 3] = ["post", "page", "custom"];

/// The `kind` label of an item of `kind`.
pub(crate) const fn kind_label(kind: domain::content::ContentKind) -> &'static str {
    match kind {
        domain::content::ContentKind::Post => "post",
        domain::content::ContentKind::Page => "page",
        domain::content::ContentKind::Custom(_) => "custom",
    }
}
