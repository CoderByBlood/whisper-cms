//! Permalinks and addresses: the settings that shape a site's addresses, the canonical address of
//! each item, archive, listing, and numbered page, and request addresses checked and compared with
//! them (specs/014-permalinks-url-resolution). Pure functions only.

mod front;
mod path;
mod pattern;
mod request;
mod servers;
mod site;
mod structure;
mod target;

pub use front::{FrontPage, InForce};
pub use path::{Address, AddressKey, HEALTH_ADDRESS, MAX_REQUEST, NOTICE_ADDRESS};
pub(crate) use path::{checked, encode, fold};
pub use pattern::{Matched, Pattern};
pub(crate) use request::unescape;
pub use request::{Malformed, RequestPath};
pub use servers::{OfPlugin, ServersOwn, servers_own};
pub use site::{AddressContext, Addresses};
pub use structure::{Part, PerPage, Permalinks, Segment, Structure, Token};
pub use target::{ArchiveDate, PageNumber, Paged, Reserved, Resolution, Target};
