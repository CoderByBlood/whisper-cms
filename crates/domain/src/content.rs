//! Posts, pages, and custom content types: their values, their dates, and the rules about the whole site
//! (specs/009-posts-and-pages data-model.md `domain::content`).

mod change;
mod date;
mod field;
mod id;
mod item;
mod kind;
mod link;
mod pattern;
mod set;
mod slug;
mod taxonomy;
mod term;
mod terms;
mod text;
mod value;
mod visibility;
mod written;

pub use change::ContentChange;
pub use date::{ContentDate, Dates, WrittenDate};
pub use field::{FieldDeclaration, FieldName, FieldOptions, FieldProblem, FieldRules, FieldType};
pub use id::{ContentId, ContentKind, ContentPath};
pub use item::{ContentItem, ContentStatus, Details, Page, Post};
pub use kind::{ContentType, ContentTypes, TypeSlug};
pub use link::{LinkError, LinkTarget};
pub use pattern::PatternName;
pub use set::{Conflict, ContentConflict, ContentSet, MAX_PAGE_LEVELS};
pub use slug::Slug;
pub use taxonomy::{RESERVED_FIELDS, Taxonomies, Taxonomy, TaxonomySlug};
pub use term::{Assignments, Term, TermDescription, TermId, TermName, TermPath};
pub use terms::{TermConflict, TermCounts, TermPlace, TermReason, TermSet};
pub use text::{ContentTitle, Excerpt};
pub use value::{Decimal, FieldText, FieldValue, Fields};
pub use visibility::{Sticky, VisibleFrom};
pub use written::{NotOfType, Written};
