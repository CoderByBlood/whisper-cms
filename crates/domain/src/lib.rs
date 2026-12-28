//! The domain circle of WhisperCMS: entities, value objects, and domain rules.
//!
//! This crate is pure (Principle I): it performs no I/O, uses no async runtime, and depends on no
//! framework, storage-engine, or other workspace crate. It compiles for every supported platform
//! without target-specific code (Principle XVIII). Later features add the entities and rules.

pub mod address;
pub mod certificate;
pub mod component;
pub mod composed;
pub mod configuration;
pub mod content;
pub mod discovery;
pub mod endpoint;
pub mod extension;
pub mod feed;
pub mod html;
pub mod ingress;
pub mod media;
pub mod menu;
pub mod notice;
pub mod plugin_event;
pub mod policy;
pub mod proof;
pub mod proposal;
pub mod redirect;
pub mod repository;
pub mod search;
pub mod secrets;
mod sensitive;
pub mod service;
pub mod serving_way;
pub mod setting;
pub mod template;
pub mod theme;
pub mod widget;

pub use sensitive::{REDACTED, Sensitive};
