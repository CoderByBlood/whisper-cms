//! Serving a site to visitors (specs/018-server-runtime): what an address gives them, whatever
//! protocol asks, and the ports for what is served besides the index.
//!
//! Nothing here, and nothing it uses, may reach a model (Principle VI): the guardrails follow its
//! imports (`crates/xtask/request-path.toml`).

mod answer;
mod filtered;
mod former;
mod passing;
mod ports;
mod start;
mod view;

pub(crate) use answer::without_content;
pub use answer::{NextCommit, OpenFile, ServedSite};
pub use filtered::ReadApart;
pub use former::{FormerSite, former_site};
pub use passing::InPassing;
pub use ports::{
    Answer, AnswerError, Answers, Current, Finding, FoundItem, Kept, KeptPrepared, MediaError,
    MediaFile, Place, Prepared, RenderedItems, SiteFiles, TextFile, UNTIL_WRITTEN, Validity,
};
pub use start::{
    IndexUse, Ready, ServedState, Settled, StartError, StartPorts, StartStep, StartWarning,
    Started, icon_of, start,
};
pub use view::{AboutSite, Reader, SEARCH_FIELD, Searched, Searching, SiteView};
