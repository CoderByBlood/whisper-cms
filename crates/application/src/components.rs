//! Content components: those of a site, how their uses are judged, and what is told of them
//! (specs/036-content-components).

mod judge;
mod list;
mod review;
mod site;
mod words;

pub(crate) use judge::wrong_in_patterns;
pub use list::{ListedComponent, UnknownComponent, list};
pub(crate) use review::first_places;
pub(crate) use review::told;
pub use review::{PROBLEMS, review};
pub use site::{components_of, site_components};
pub use words::allowed;
