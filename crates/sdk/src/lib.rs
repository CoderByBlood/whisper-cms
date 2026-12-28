//! The WhisperCMS extension SDK for Rust: the typed events and commands of host interface 0.3.16,
//! [`plugin!`], which registers a plugin's handlers (specs/024-extension-sdk), and [`theme`], with which
//! a theme answers visitors' requests (specs/025-theme-runtime).
//!
//! A plugin is a library crate of type `cdylib`, built for `wasm32-unknown-unknown` by
//! `whisper extension build`, which also writes its manifest from the module:
//!
//! ```
//! use whispercms::{Host, RequestReceived};
//!
//! fn on_request(request: &RequestReceived, host: &impl Host) {
//!     let _ = host.info(&format!("{} {}", request.method, request.path));
//! }
//!
//! whispercms::plugin! {
//!     request_received: on_request,
//! }
//! ```
//!
//! Handlers are ordinary functions, so a native test calls them with a [`Recorder`]. An author's
//! crate may `deny(unsafe_code)`, and may not `forbid` it: the exports of `plugin!` need
//! `#[unsafe(no_mangle)]`, which they allow for themselves.

mod answer;
mod dispatch;
mod element;
mod endpoint;
mod events;
pub mod feed;
mod host;
mod menu_item;
mod plugin;
mod plugin_event;
mod proposal;
#[cfg(not(target_arch = "wasm32"))]
mod recorder;
mod section;
mod service;
mod setting;
pub mod site;
pub mod sitemap;
pub mod theme;
#[cfg(target_arch = "wasm32")]
mod wasm;
mod widget;

pub use answer::{Answer, ContentType, EndpointHeader};
pub use dispatch::{EndpointHandlers, Handler, Handlers, PluginHandlers, SitemapHandler};
pub use element::{Anywhere, Belongs, Element, InEntry, InFeed, OfEntry, OfFeed};
pub use endpoint::{Endpoint, EndpointRequest, Signature};
pub use events::{
    Change, ContentChange, ContentChanged, ContentResolved, Event, RequestHeaders, RequestReceived,
    ResponseAnswering, ResponseHeaders, ResponseSent, SystemStarted, SystemStopping,
};
pub use host::{Host, Level, LogError, ReadError};
pub use menu_item::{MenuInsert, MenuItem};
pub use plugin_event::{EmitError, EmitRefusal, Emits, PluginEvent, PluginValue};
pub use proposal::{
    BodyEntry, Entry, HeadEntry, Header, Html, Insert, Link, Meta, Proposal, Propose, ProposeError,
    Redirect, Refusal, Script, Status,
};
#[cfg(not(target_arch = "wasm32"))]
pub use recorder::Recorder;
#[cfg(not(target_arch = "wasm32"))]
pub use service::RecordedCall;
pub use service::{
    Awaited, CallFailure, CallRefusal, Outcome, Service, ServiceAnswer, ServiceRequest, WaitError,
};
pub use widget::Widget;

/// The versions of the host interface that this SDK works with, which becomes the manifest's
/// `host_interface`. That of a plugin that proposes something is `^0.3.2`, and that of one that emits
/// events or listens to other plugins `^0.3.3`, that of one with endpoints `^0.3.4`, that of one that calls
/// services `^0.3.5`, that of one with settings `^0.3.6`, that of a theme with the route `search` `^0.3.7`,
/// that of a theme with a route for feeds `^0.3.8`, and that of a theme that says something about its templates
/// `^0.3.9`, and about menus `^0.3.11`, that of a plugin that offers widgets and of a theme with
/// regions for them `^0.3.12`, and that of a plugin with components `^0.3.13`, of one that
/// provides media `^0.3.14`, and of one that reads published content or decides about the sitemap `^0.3.15`, and that of one that hears of changed content `^0.3.16`, which
/// `whisper extension build` writes by itself.
/// On a host of before feeds, menus, or widgets, nothing that a plugin adds to them is taken.
///
/// ```
/// assert_eq!(whispercms::HOST_INTERFACE, "^0.3");
/// ```
pub const HOST_INTERFACE: &str = "^0.3";

pub use setting::{Entries, Listed, Setting, SettingError, SettingKey, SettingValue};

/// What the expansion of [`plugin!`] calls. Not for plugins.
#[doc(hidden)]
pub mod __private {
    pub use crate::dispatch::{Failed, answer, dispatch, outcome, panic_line, start};
    pub use crate::endpoint::{DeclaredEndpoint, check_endpoint, endpoint_number};
    pub use crate::plugin_event::{Declared, Values, check, of_another, value_name};
    pub use crate::section::{section, section_len};
    pub use crate::service::{DeclaredService, check_service, check_services};
    pub use crate::setting::{DeclaredSetting, object, types};
    pub use crate::sitemap::{decide, gather};
    #[cfg(target_arch = "wasm32")]
    pub use crate::wasm::{
        Wasm, endpoint_export, event_export, outcome_export, route_export, start_export,
    };
    pub use serde_json::Value as Json;
}
