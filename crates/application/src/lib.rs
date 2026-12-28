//! The application circle of WhisperCMS: use cases and the ports they need.
//!
//! Ports are traits that outer crates implement (Principle I). This crate depends only on
//! `domain`, performs no I/O, and compiles for every supported platform without target-specific
//! code (Principle XVIII).

pub mod certificates;
pub mod components;
pub mod configuration;
pub mod content;
pub mod discovery;
pub mod extensions;
pub mod feeds;
pub mod index;
pub mod live;
pub mod markup;
pub mod media;
pub mod menus;
pub mod note;
pub mod places;
pub mod policy;
pub mod proposals;
pub mod regions;
pub mod repository;
pub mod search;
pub mod secrets;
pub mod serving;
pub mod shared;
pub mod telemetry;
pub mod templates;
pub mod themes;
pub mod visibility;
