//! Theme templates as data: the languages a theme can write them in, their names, the values they are
//! rendered with, their limits, and why a rendering fails (specs/023-template-engine/data-model.md).
//! Compiling and rendering is the `TemplateEngine` port of `application`.

mod failure;
mod filters;
mod language;
mod limits;
mod name;
mod value;

pub use failure::{RenderFailure, RenderReason};
pub use filters::{FILTERS, Filter, TESTS};
pub use language::TemplateLanguage;
pub use limits::TemplateLimits;
pub use name::TemplateName;
pub use value::{CleanedHtml, ComponentForm, Decimal, Value};

/// What comes before the name of a template that a child theme's template builds on or includes, to say that it
/// means the parent theme's own, whatever the child has (specs/033-child-themes research R4). No template has a
/// name with it.
pub const PARENT: &str = "parent:";
