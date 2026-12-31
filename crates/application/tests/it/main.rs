//! The integration tests of `application`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).
//!
//! A release build, which only the tests in modules named after their type need (constitution, Types of tests), leaves
//! out the modules that none of these uses: each is under `cfg(debug_assertions)`, as building them takes long.
#![cfg_attr(
    not(debug_assertions),
    expect(dead_code, reason = "helpers of the tests that are left out")
)]

// Shared by the test modules below.
#[path = "support/history.rs"]
mod history;
#[cfg(debug_assertions)]
#[path = "support/media_site.rs"]
mod media_site;
#[path = "support/nth.rs"]
mod nth;
#[path = "support/served.rs"]
mod served;
#[cfg(debug_assertions)]
#[path = "support/signed.rs"]
mod signed;
mod support;
#[path = "support/themed.rs"]
mod themed;

#[cfg(debug_assertions)]
mod add_theme;
#[cfg(debug_assertions)]
mod address_report;
#[cfg(debug_assertions)]
mod authorize;
#[cfg(debug_assertions)]
mod check_changed;
mod child_theme;
#[cfg(debug_assertions)]
mod child_theme_load;
#[cfg(debug_assertions)]
mod child_theme_project;
#[cfg(debug_assertions)]
mod child_theme_shown;
#[cfg(debug_assertions)]
mod component_list;
#[cfg(debug_assertions)]
mod component_review;
#[cfg(debug_assertions)]
mod component_site;
#[cfg(debug_assertions)]
mod component_theme;
#[cfg(debug_assertions)]
mod configuration;
#[cfg(debug_assertions)]
mod configuration_docs;
#[cfg(debug_assertions)]
mod configuration_way;
#[cfg(debug_assertions)]
mod content_check;
#[cfg(debug_assertions)]
mod content_docs;
#[cfg(debug_assertions)]
mod content_list;
#[cfg(debug_assertions)]
mod content_render;
#[cfg(debug_assertions)]
mod content_split;
#[cfg(debug_assertions)]
mod content_validate;
#[cfg(debug_assertions)]
mod content_write;
#[cfg(debug_assertions)]
mod costly_places;
#[cfg(debug_assertions)]
mod crawler_files;
#[cfg(debug_assertions)]
mod crawlers_declared;
#[cfg(debug_assertions)]
mod discovery_config;
#[cfg(debug_assertions)]
mod endpoints;
#[cfg(debug_assertions)]
mod extension_build;
#[cfg(debug_assertions)]
mod extension_check;
#[cfg(debug_assertions)]
mod extension_commit;
#[cfg(debug_assertions)]
mod extension_docs;
#[cfg(debug_assertions)]
mod extension_dropped;
#[cfg(debug_assertions)]
mod extension_events;
#[cfg(debug_assertions)]
mod extension_install;
#[cfg(debug_assertions)]
mod extension_installed;
#[cfg(debug_assertions)]
mod extension_invoke;
#[cfg(debug_assertions)]
mod extension_lent;
mod extension_load;
#[cfg(debug_assertions)]
mod extension_manifest;
#[cfg(debug_assertions)]
mod extension_review;
#[cfg(debug_assertions)]
mod extension_seal;
#[cfg(debug_assertions)]
mod extension_starter;
#[cfg(debug_assertions)]
mod extension_trial;
#[cfg(debug_assertions)]
mod feed_built_in;
#[cfg(debug_assertions)]
mod feed_entries;
#[cfg(debug_assertions)]
mod feed_proposals;
#[cfg(debug_assertions)]
mod feed_redirects;
#[cfg(debug_assertions)]
mod feed_theme;
#[cfg(debug_assertions)]
mod feeds_config;
#[cfg(debug_assertions)]
mod field_check;
#[cfg(debug_assertions)]
mod field_query;
#[cfg(debug_assertions)]
mod former_addresses;
#[cfg(debug_assertions)]
mod front_page;
#[cfg(debug_assertions)]
mod front_page_config;
#[cfg(debug_assertions)]
mod html_config;
#[cfg(debug_assertions)]
mod icon;
#[cfg(debug_assertions)]
mod in_passing;
#[cfg(debug_assertions)]
mod index_codec;
#[cfg(debug_assertions)]
mod index_commit_content;
#[cfg(debug_assertions)]
mod index_files;
#[cfg(debug_assertions)]
mod index_media;
#[cfg(debug_assertions)]
mod index_queries;
#[cfg(debug_assertions)]
mod index_rebuild;
#[cfg(debug_assertions)]
mod index_snapshot;
#[cfg(debug_assertions)]
mod index_states;
#[cfg(debug_assertions)]
mod index_update;
#[cfg(debug_assertions)]
mod ingress_config;
#[cfg(debug_assertions)]
mod init;
#[cfg(debug_assertions)]
mod keep_certificate;
#[cfg(debug_assertions)]
mod library_config;
#[cfg(debug_assertions)]
mod library_site;
#[cfg(debug_assertions)]
mod link_check;
#[cfg(debug_assertions)]
mod live;
#[cfg(debug_assertions)]
mod live_changes;
#[cfg(debug_assertions)]
mod live_follow;
#[cfg(debug_assertions)]
mod live_look;
#[cfg(debug_assertions)]
mod live_reports;
#[cfg(debug_assertions)]
mod live_swaps;
#[cfg(debug_assertions)]
mod live_told;
#[cfg(debug_assertions)]
mod live_turns;
#[cfg(debug_assertions)]
mod load;
#[cfg(debug_assertions)]
mod located;
#[cfg(debug_assertions)]
mod media_alt;
#[cfg(debug_assertions)]
mod media_check;
#[cfg(debug_assertions)]
mod menu_config;
#[cfg(debug_assertions)]
mod menu_page;
mod menu_prepare;
#[cfg(debug_assertions)]
mod menu_review;
#[cfg(debug_assertions)]
mod outbound;
#[cfg(debug_assertions)]
mod outbound_events;
#[cfg(debug_assertions)]
mod outbound_settings;
#[cfg(debug_assertions)]
mod outbound_waiting;
#[cfg(debug_assertions)]
mod page_metadata;
#[cfg(debug_assertions)]
mod pattern_check;
#[cfg(debug_assertions)]
mod permalink_config;
#[cfg(debug_assertions)]
mod plugin_content;
#[cfg(debug_assertions)]
mod plugin_event_grants;
#[cfg(debug_assertions)]
mod plugin_event_matching;
#[cfg(debug_assertions)]
mod plugin_event_proposals;
#[cfg(debug_assertions)]
mod plugin_events;
#[cfg(debug_assertions)]
mod plugin_trial;
#[cfg(debug_assertions)]
mod policy_docs;
#[cfg(debug_assertions)]
mod policy_grants;
#[cfg(debug_assertions)]
mod policy_load;
#[cfg(debug_assertions)]
mod policy_publishers;
#[cfg(debug_assertions)]
mod policy_signers;
#[cfg(debug_assertions)]
mod policy_validate;
#[cfg(debug_assertions)]
mod proposal_apply;
#[cfg(debug_assertions)]
mod proposal_detour;
#[cfg(debug_assertions)]
mod proposal_events;
#[cfg(debug_assertions)]
mod proposal_trace;
#[cfg(debug_assertions)]
mod provider_manifest;
mod random_emissions;
mod random_emissions_functional;
mod random_hierarchy;
mod random_hierarchy_functional;
mod random_inheritance;
mod random_inheritance_functional;
mod random_menus;
mod random_menus_functional;
mod random_regions;
mod random_regions_functional;
mod random_sitemap;
mod random_sitemap_functional;
mod random_told;
mod random_told_functional;
mod random_updates;
mod random_updates_functional;
#[cfg(debug_assertions)]
mod redirect_check;
#[cfg(debug_assertions)]
mod redirect_config;
#[cfg(debug_assertions)]
mod redirect_report;
#[cfg(debug_assertions)]
mod redirect_resolve;
#[cfg(debug_assertions)]
mod region_config;
#[cfg(debug_assertions)]
mod region_page;
#[cfg(debug_assertions)]
mod region_plugins;
mod region_prepare;
#[cfg(debug_assertions)]
mod region_review;
#[cfg(debug_assertions)]
mod repository;
#[cfg(debug_assertions)]
mod repository_decide;
#[cfg(debug_assertions)]
mod repository_judge;
#[cfg(debug_assertions)]
mod repository_pull_signed;
#[cfg(debug_assertions)]
mod repository_read;
#[cfg(debug_assertions)]
mod repository_verify;
#[cfg(debug_assertions)]
mod resolve;
#[cfg(debug_assertions)]
mod resolve_references;
#[cfg(debug_assertions)]
mod search_config;
#[cfg(debug_assertions)]
mod search_page;
#[cfg(debug_assertions)]
mod search_question;
#[cfg(debug_assertions)]
mod search_site;
#[cfg(debug_assertions)]
mod secrets;
#[cfg(debug_assertions)]
mod secrets_properties;
#[cfg(debug_assertions)]
mod secrets_settings;
#[cfg(debug_assertions)]
mod server_settings;
#[cfg(debug_assertions)]
mod serving_answer;
#[cfg(debug_assertions)]
mod serving_rendered;
#[cfg(debug_assertions)]
mod serving_sample;
#[cfg(debug_assertions)]
mod serving_start;
#[cfg(debug_assertions)]
mod setting_declarations;
#[cfg(debug_assertions)]
mod settings_check;
#[cfg(debug_assertions)]
mod settings_load;
#[cfg(debug_assertions)]
mod sitemap_due;
#[cfg(debug_assertions)]
mod sitemap_filters;
#[cfg(debug_assertions)]
mod sitemap_keep;
#[cfg(debug_assertions)]
mod sitemap_write;
#[cfg(debug_assertions)]
mod stored_content;
#[cfg(debug_assertions)]
mod taxonomy_config;
#[cfg(debug_assertions)]
mod taxonomy_list;
#[cfg(debug_assertions)]
mod telemetry;
#[cfg(debug_assertions)]
mod templates;
#[cfg(debug_assertions)]
mod term_files;
#[cfg(debug_assertions)]
mod theme_answer;
#[cfg(debug_assertions)]
mod theme_assets;
#[cfg(debug_assertions)]
mod theme_built_in;
#[cfg(debug_assertions)]
mod theme_check;
#[cfg(debug_assertions)]
mod theme_config;
#[cfg(debug_assertions)]
mod theme_damaged;
#[cfg(debug_assertions)]
mod theme_facts;
#[cfg(debug_assertions)]
mod theme_failures;
mod theme_functional;
#[cfg(debug_assertions)]
mod theme_hidden;
mod theme_hostile;
#[cfg(debug_assertions)]
mod theme_lookups;
#[cfg(debug_assertions)]
mod theme_names;
#[cfg(debug_assertions)]
mod theme_trial;
#[cfg(debug_assertions)]
mod trial_services;
#[cfg(debug_assertions)]
mod trial_sitemap;
#[cfg(debug_assertions)]
mod type_config;
#[cfg(debug_assertions)]
mod type_list;
#[cfg(debug_assertions)]
mod validate;
#[cfg(debug_assertions)]
mod visibility;
