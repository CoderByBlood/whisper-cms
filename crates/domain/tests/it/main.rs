//! The integration tests of `domain`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).
//!
//! A release build, which only the tests in modules named after their type need (constitution, Types of tests), leaves
//! out the modules that none of these uses: each is under `cfg(debug_assertions)`, as building them takes long.

#[cfg(debug_assertions)]
mod address_pattern;
#[cfg(debug_assertions)]
mod addresses;
#[cfg(debug_assertions)]
mod anchors;
#[cfg(debug_assertions)]
mod certificate;
#[cfg(debug_assertions)]
mod component;
#[cfg(debug_assertions)]
mod component_form;
#[cfg(debug_assertions)]
mod configuration;
#[cfg(debug_assertions)]
mod content_change;
#[cfg(debug_assertions)]
mod content_dates;
#[cfg(debug_assertions)]
mod content_properties;
#[cfg(debug_assertions)]
mod content_set;
#[cfg(debug_assertions)]
mod content_types;
#[cfg(debug_assertions)]
mod content_values;
#[cfg(debug_assertions)]
mod cors_rules;
#[cfg(debug_assertions)]
mod discovery_files;
#[cfg(debug_assertions)]
mod endpoint_declared;
#[cfg(debug_assertions)]
mod endpoint_exchange;
#[cfg(debug_assertions)]
mod endpoint_table;
#[cfg(debug_assertions)]
mod extension_access;
#[cfg(debug_assertions)]
mod extension_events;
#[cfg(debug_assertions)]
mod extension_files;
#[cfg(debug_assertions)]
mod extension_health;
#[cfg(debug_assertions)]
mod extension_manifest;
#[cfg(debug_assertions)]
mod extension_project;
#[cfg(debug_assertions)]
mod extension_starter;
#[cfg(debug_assertions)]
mod extension_trial;
#[cfg(debug_assertions)]
mod extension_voice;
#[cfg(debug_assertions)]
mod feed_elements;
#[cfg(debug_assertions)]
mod feed_identity;
#[cfg(debug_assertions)]
mod feed_path;
#[cfg(debug_assertions)]
mod feed_values;
#[cfg(debug_assertions)]
mod field_values;
#[cfg(debug_assertions)]
mod fields;
#[cfg(debug_assertions)]
mod html;
#[cfg(debug_assertions)]
mod html_identifiers;
#[cfg(debug_assertions)]
mod html_text;
#[cfg(debug_assertions)]
mod html_whole;
#[cfg(debug_assertions)]
mod library;
#[cfg(debug_assertions)]
mod links;
#[cfg(debug_assertions)]
mod media;
#[cfg(debug_assertions)]
mod media_references;
#[cfg(debug_assertions)]
mod menu;
#[cfg(debug_assertions)]
mod notice;
#[cfg(debug_assertions)]
mod outbound_proxy;
mod path_pattern;
#[cfg(debug_assertions)]
mod plain_text;
#[cfg(debug_assertions)]
mod plugin_event_emission;
#[cfg(debug_assertions)]
mod plugin_event_shape;
#[cfg(debug_assertions)]
mod policy;
#[cfg(debug_assertions)]
mod proof;
#[cfg(debug_assertions)]
mod proposal_insertion;
#[cfg(debug_assertions)]
mod proposal_kinds;
#[cfg(debug_assertions)]
mod proposal_menus;
#[cfg(debug_assertions)]
mod proposal_rules;
#[cfg(debug_assertions)]
mod proposal_widgets;
#[cfg(debug_assertions)]
mod public_environment;
mod random_answers;
mod random_calls;
mod random_media;
mod random_media_functional;
mod random_proofs;
#[cfg(debug_assertions)]
mod random_settings;
#[cfg(debug_assertions)]
mod rate_limit;
#[cfg(debug_assertions)]
mod redirect_chains;
#[cfg(debug_assertions)]
mod redirects;
#[cfg(debug_assertions)]
mod repository;
#[cfg(debug_assertions)]
mod repository_properties;
#[cfg(debug_assertions)]
mod request_path;
#[cfg(debug_assertions)]
mod robots;
#[cfg(debug_assertions)]
mod search_languages;
#[cfg(debug_assertions)]
mod search_rank;
#[cfg(debug_assertions)]
mod search_terms;
#[cfg(debug_assertions)]
mod search_words;
#[cfg(debug_assertions)]
mod secrets;
#[cfg(debug_assertions)]
mod sensitive;
#[cfg(debug_assertions)]
mod service_address;
#[cfg(debug_assertions)]
mod service_breaker;
#[cfg(debug_assertions)]
mod service_call;
#[cfg(debug_assertions)]
mod service_declared;
#[cfg(debug_assertions)]
mod service_key;
#[cfg(debug_assertions)]
mod serving_way;
#[cfg(debug_assertions)]
mod setting_declared;
#[cfg(debug_assertions)]
mod setting_place;
#[cfg(debug_assertions)]
mod setting_values;
#[cfg(debug_assertions)]
mod signing_key;
#[cfg(debug_assertions)]
mod sitemap_answers;
#[cfg(debug_assertions)]
mod structure;
#[cfg(debug_assertions)]
mod taxonomy;
#[cfg(debug_assertions)]
mod template;
#[cfg(debug_assertions)]
mod term_set;
#[cfg(debug_assertions)]
mod theme_answer;
#[cfg(debug_assertions)]
mod theme_assets;
#[cfg(debug_assertions)]
mod theme_hierarchy;
#[cfg(debug_assertions)]
mod theme_inheritance;
#[cfg(debug_assertions)]
mod theme_json;
#[cfg(debug_assertions)]
mod theme_lookup;
#[cfg(debug_assertions)]
mod theme_request;
#[cfg(debug_assertions)]
mod theme_routes;
#[cfg(debug_assertions)]
mod trial_sitemap;
#[cfg(debug_assertions)]
mod turned;
#[cfg(debug_assertions)]
mod verdict;
#[cfg(debug_assertions)]
mod visibility;
#[cfg(debug_assertions)]
mod visitor_address;
#[cfg(debug_assertions)]
mod widget;
