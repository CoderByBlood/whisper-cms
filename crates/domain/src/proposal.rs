//! What plugins may suggest for one answer, and how it is checked
//! (specs/026-plugin-response-proposals/data-model.md). Everything here is pure; collecting and
//! applying proposals is the use case `application::proposals`.

mod header;
mod insertion;
mod kind;
mod menu;
mod refusal;
mod rules;
mod script;
mod widget;

pub use header::{AddedHeader, Joining};
pub use insertion::{Condition, Inserted, Insertion, Place};
pub use kind::{Detour, ErrorStatus, Proposal, ProposalKind, ProposalLimits, ProposalRules};
pub use menu::{MenuEnd, MenuProposal};
pub use refusal::ProposalRefusal;
pub use rules::{AcceptanceRule, AcceptanceRules, Decision};
pub use script::{Loading, ScriptSources};
pub use widget::WidgetProposal;
