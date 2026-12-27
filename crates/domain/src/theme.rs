//! The rules of themes: which routes one has, what a route's handler may answer, and what it may ask
//! the host for (specs/025-theme-runtime/data-model.md). Everything here is pure; running a handler is
//! the use case `application::themes`.

mod answer;
mod asset;
pub(crate) mod header;
pub mod hierarchy;
pub mod inheritance;
mod json;
mod kind;
mod locations;
mod lookup;
mod offers;
mod pattern;
mod request;
mod route;

pub use answer::{
    AnswerLimits, AnswerProblem, Choice, ContextValue, HeaderProblem, PageStatus, SitePath,
    ThemeAnswer, ValuePath, ValueRoot,
};
pub use asset::{AssetAddresses, AssetPath, Assets};
pub use header::{PAGE_HEADERS, PageHeader, feed_headers};
pub use json::to_json;
pub use kind::PageKind;
pub use locations::Locations;
pub use lookup::{
    Contents, Lookup, LookupCondition, LookupItems, LookupLimits, LookupProblem, LookupTest,
    LookupValue, Selection,
};
pub use offers::{Offer, OfferedFor, Offers};
pub use pattern::RoutePattern;
pub use request::RouteRequest;
pub use route::{Route, RouteMethod, RouteProblem, RouteTarget, Routes, RoutesProblem};
