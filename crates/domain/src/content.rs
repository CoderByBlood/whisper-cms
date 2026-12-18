//! Posts and pages: their values, their dates, and the rules about the whole site
//! (specs/009-posts-and-pages data-model.md `domain::content`).

mod date;
mod id;
mod image;
mod item;
mod set;
mod slug;
mod text;
mod visibility;

pub use date::{ContentDate, Dates, WrittenDate};
pub use id::{ContentId, ContentKind, ContentPath};
pub use image::FeaturedImage;
pub use item::{ContentItem, ContentStatus, Details, Page, Post};
pub use set::{Conflict, ContentConflict, ContentSet, MAX_PAGE_LEVELS};
pub use slug::Slug;
pub use text::{ContentTitle, Excerpt};
pub use visibility::{Sticky, VisibleFrom};
