//! Serving a site to visitors (specs/018-server-runtime): what an address gives them, whatever
//! protocol asks, and the ports for what is served besides the index.
//!
//! Nothing here, and nothing it uses, may reach a model (Principle VI): the guardrails follow its
//! imports (`crates/xtask/request-path.toml`).

mod answer;
mod ports;
mod start;
mod view;

pub use answer::ServedSite;
pub(crate) use answer::without_content;
pub use ports::{
    Answer, AnswerError, Answers, Finding, FoundItem, Kept, KeptPrepared, MediaError, MediaFile,
    Place, Prepared, RenderedItems, SiteFiles, Validity,
};
pub use start::{
    IndexUse, Ready, ServedState, StartError, StartPorts, StartStep, StartWarning, Started, start,
};
pub use view::{AboutSite, Reader, SEARCH_FIELD, Searched, Searching, SiteView};
