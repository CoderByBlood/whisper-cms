//! Shared test support for WhisperCMS: in-memory fakes of the application ports, the
//! conformance suites every implementation of a port must pass (Principle XVI, AD-035), capture
//! of the telemetry an operation emits, and a test OTLP collector.
//!
//! Other crates use this crate only as a dev-dependency, so it is never part of a shipped binary.

pub mod acme;
pub mod attackers;
pub mod blog;
pub mod certificates;
pub mod collector;
pub mod components;
pub mod conformance;
pub mod content;
pub mod endpoints;
pub mod fakes;
pub mod git;
pub mod http;
pub mod http2;
pub mod packages;
pub mod plain_hierarchy;
pub mod plain_inheritance;
pub mod plain_menus;
pub mod plain_regions;
pub mod plain_search;
pub mod proxy;
pub mod random_answers;
pub mod random_calls;
pub mod random_emissions;
pub mod random_feeds;
pub mod random_modules;
pub mod random_proofs;
pub mod random_proposals;
pub mod random_requests;
pub mod random_searches;
pub mod random_settings;
pub mod random_templates;
pub mod resolution;
pub mod service;
pub mod telemetry;
pub mod tree;
pub mod xml;
