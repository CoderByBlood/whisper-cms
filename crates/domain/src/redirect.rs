//! Redirects: those a site declares in its configuration, and those that lead from an address an
//! item, archive, or listing used to have (specs/015-redirects). Pure values and functions only.

mod chains;
mod declared;
mod stored;

pub use chains::{MAX_CHAIN, MAX_REDIRECTS, RedirectError, Redirects};
pub(crate) use declared::path_on_site;
pub use declared::{Declared, Destination, MAX_SOURCE_SEGMENTS};
pub use stored::{Holder, RedirectReason, StoredRedirect};
