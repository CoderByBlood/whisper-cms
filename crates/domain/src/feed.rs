//! Feeds: what one lists, its format, the names of its entries, and its limits
//! (specs/031-feeds data-model.md).
//!
//! A feed is not stored. It exists exactly when the page that it belongs to does, and is made when it
//! is asked for.

mod element;
mod format;
mod identity;
mod limits;
mod values;

pub(crate) use element::RawElement;
pub use element::{AttributeRule, ELEMENTS, Element, ElementRule, FeedPlace, Sort, Writing};
pub use format::{Feed, FeedFormat, FeedOf};
pub use identity::Identity;
pub use limits::FeedLimits;
pub use values::{escape_xml, in_xml, is_whole, is_xml, xml_length};
