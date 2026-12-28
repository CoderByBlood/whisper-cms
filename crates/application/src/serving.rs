//! Serving a site to visitors (specs/018-server-runtime): what an address gives them, whatever
//! protocol asks, and the ports for what is served besides the index.
//!
//! Nothing here, and nothing it uses, may reach a model (Principle VI): the guardrails follow its
//! imports (`crates/xtask/request-path.toml`).

mod answer;
mod filtered;
mod former;
mod next;
mod passing;
mod ports;
mod sample;
mod served;
mod start;
mod view;

pub(crate) use answer::without_content;
pub use answer::{NextCommit, OpenFile, ServedSite};
pub use filtered::ReadApart;
pub use former::{FormerSite, former_site};
pub use next::{Dropped, Next, dropped, next_to_serve};
pub use passing::InPassing;
pub use ports::{
    Answer, AnswerError, Answers, Current, Finding, FoundItem, Kept, KeptPrepared, MediaError,
    MediaFile, Place, Prepared, RenderedItems, SiteFiles, TextFile, UNTIL_WRITTEN, Validity,
};
pub use sample::{Sample, SampleKind, Unshown, samples, try_pages};
pub use served::{Earlier, Served, ServedStore, may_return};
pub use start::{
    Branches, IndexUse, Ready, ServedState, Settled, StartError, StartPorts, StartStep,
    StartWarning, Started, ToServe, icon_of, start, start_at,
};
pub use view::{AboutSite, Reader, SEARCH_FIELD, Searched, Searching, SiteView};
