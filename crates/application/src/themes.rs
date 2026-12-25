//! Showing a site through its theme (specs/025-theme-runtime): which route answers, what its handler
//! is given, what is made of its answer, and the built-in pages that are shown when there is none.
//!
//! Nothing here, and nothing it uses, may reach a model (Principle VI): the guardrails follow its
//! imports (`crates/xtask/request-path.toml`).

mod active;
mod answer;
mod built_in;
mod check;
pub(crate) mod facts;
mod lookup;

pub use active::{ActiveTheme, Themes};
pub use answer::{Chosen, Shown, SitePage, Wanted, WithoutTheme, answer};
pub(crate) use answer::{answer_watched, step_of};
pub use built_in::BuiltInPages;
pub(crate) use check::hidden_routes;
pub use check::{NotShown, check_addresses, check_order, check_site, never_accepted};
