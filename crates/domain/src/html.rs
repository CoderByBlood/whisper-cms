//! The HTML content may hold, and what rendering content gives (specs/016-content-rendering
//! data-model.md `domain::html`).

mod address;
mod anchor;
mod identifiers;
mod names;
mod permitted;
mod text;
mod whole;

pub use address::{AddressUse, candidates};
pub(crate) use address::{absolute, plain};
pub use anchor::Anchor;
pub use identifiers::has_identifiers;
pub use names::{AttributeName, ElementName};
pub use permitted::{MAX_ADDITIONS, PermittedHtml};
pub use whole::whole;

/// A heading of an item, for a table of contents.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutlineEntry {
    /// Its level, 1 to 6, as the author wrote it.
    pub level: u8,
    /// Its text, without markup.
    pub text: String,
    /// Its anchor: the identifier of its element.
    pub anchor: Anchor,
}

/// The safe HTML of an item's body, with its outline.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RenderedContent {
    /// The HTML, which has been through the sanitizer; nothing may change it afterwards.
    pub html: String,
    /// The item's headings, in order.
    pub outline: Vec<OutlineEntry>,
}
