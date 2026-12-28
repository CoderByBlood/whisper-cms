//! Showing a site through its theme (specs/025-theme-runtime): which route answers, what its handler
//! is given, what is made of its answer, and the built-in pages that are shown when there is none.
//!
//! Nothing here, and nothing it uses, may reach a model (Principle VI): the guardrails follow its
//! imports (`crates/xtask/request-path.toml`).

mod active;
mod answer;
mod author;
mod built_in;
mod check;
mod compose;
mod counted;
pub(crate) mod facts;
mod inherit;
mod lookup;

pub use active::{ActiveTheme, Themes};
pub use answer::{Chosen, Shown, SitePage, Suggested, Wanted, WithoutTheme, answer};
pub(crate) use answer::{answer_watched, step_of};
pub use author::{Part, Share, TakeError, listed, taken};
pub use built_in::{Beside, BuiltInPages};
pub use check::{
    NotShown, check_addresses, check_order, check_site, media_not_shown, never_accepted,
    unused_forms,
};
pub(crate) use check::{Showing, hidden_routes};
pub use inherit::{Parts, ResolvedTheme, Unfit, inherit, named_parent, parent_of, without_parent};
