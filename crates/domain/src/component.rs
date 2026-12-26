//! Components: small pieces that an author uses in the text of an item, and a plugin declares
//! (specs/036-content-components data-model.md).
//!
//! A component is data. The host reads the values that an author gives it, by their types, and shows them in
//! the plain form that the plugin declares. No code of the plugin takes part.

mod form;
mod name;
mod offered;
mod site;
mod value;

pub use form::{Form, FormFault, FormProblem, Piece, stands_in};
pub use name::{ComponentName, ComponentTag};
pub use offered::{Component, OfferedComponents, Unfit};
pub use site::{Components, Found};
pub use value::{ComponentValue, ValueFault, ValueProblem, Values};
