//! Events that plugins define for each other, and how they are checked
//! (specs/081-plugin-events/data-model.md). Everything here is pure; sending events is the use case
//! `application::extensions`. What WhisperCMS itself tells extensions is in
//! [`extension`](crate::extension).

mod emission;
pub(crate) mod name;
mod refusal;
mod shape;

pub use emission::{Emission, EmitLimits, PluginEvent};
pub use name::{LocalEventName, PluginEventName, ValueName};
pub use refusal::EmitRefusal;
pub use shape::{
    Declaration, EventShape, Mismatch, PluginSubscription, ValueKind, ValueType, ValueUse,
};
