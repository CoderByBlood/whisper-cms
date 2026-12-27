//! The integration tests of `whisper`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/callers.rs"]
mod callers;
#[path = "support/child.rs"]
mod child;
#[path = "support/crawling.rs"]
mod crawling;
#[path = "support/default_theme.rs"]
mod default_theme;
#[path = "support/extensions.rs"]
mod extensions;
#[path = "support/process.rs"]
mod process;
#[path = "support/proposals.rs"]
mod proposals;
#[path = "support/services.rs"]
mod services;
#[path = "support/serving.rs"]
mod serving;
#[path = "support/settings.rs"]
mod settings;
#[path = "support/site.rs"]
mod site;
#[path = "support/site_repository.rs"]
mod site_repository;
#[path = "support/tellers.rs"]
mod tellers;
#[path = "support/terminal.rs"]
mod terminal;
#[path = "support/themes.rs"]
mod themes;

mod accessibility;
mod address_resolve;
mod canonical;
mod child_theme_commands;
mod child_theme_docs;
mod child_theme_hostile;
mod child_theme_pages;
mod child_theme_reports;
mod child_theme_settings;
mod child_theme_timing;
mod child_theme_unusable;
mod child_theme_update;
mod cli;
mod component_command;
mod component_gone;
mod component_mistakes;
mod component_pages;
mod component_provide;
mod component_themes;
#[path = "support/components.rs"]
mod components;
mod components_docs;
mod components_timing;
mod content_list;
mod content_render;
mod content_timing;
mod default_theme_docs;
mod default_theme_links;
mod default_theme_package;
mod default_theme_pages;
mod default_theme_timing;
mod diagnostics;
mod discovery_docs;
mod discovery_themes;
mod endpoints_docs;
mod endpoints_events;
mod endpoints_grants;
mod endpoints_hostile;
mod endpoints_proofs;
mod endpoints_read;
mod endpoints_sdk;
mod endpoints_serve;
mod endpoints_timing;
mod events;
mod events_timing;
mod export;
mod extension_damage;
mod extension_install;
mod extension_load;
mod extension_seal;
mod extension_timing;
mod extension_validate;
mod feeds_archives;
mod feeds_docs;
mod feeds_hidden;
mod feeds_identity;
mod feeds_page;
mod feeds_plugin;
mod feeds_settings;
mod feeds_theme;
mod feeds_timing;
mod front_page;
mod gallery_pages;
mod hierarchy;
mod https_timing;
mod icon;
mod index_equivalence;
mod index_interrupt;
mod index_timing;
mod init;
mod integrity;
mod kept_out;
#[path = "support/library.rs"]
mod library;
mod library_command;
mod library_pages;
mod media_docs;
mod media_mistakes;
mod media_pages;
mod media_provide;
mod media_timing;
mod menu_changes;
mod menu_command;
mod menu_hidden;
mod menu_levels;
mod menu_locations;
mod menu_none;
mod menu_pages;
mod menu_plugins;
mod menu_reach;
mod menu_validate;
mod menus_docs;
mod menus_timing;
#[path = "support/moment.rs"]
mod moment;
mod pattern_pages;
mod plugin_content;
mod plugin_content_hidden;
mod plugin_content_timing;
mod plugin_events_docs;
mod plugin_events_grants;
mod plugin_events_mismatch;
mod plugin_events_order;
mod plugin_events_proposals;
mod plugin_events_sdk;
mod plugin_events_serve;
mod plugin_events_timing;
mod policy;
mod proposals_detour;
mod proposals_development;
mod proposals_docs;
mod proposals_hidden;
mod proposals_hostile;
mod proposals_order;
mod proposals_sdk;
mod proposals_serve;
mod proposals_theme;
mod proposals_timing;
mod proposals_trial;
mod pull;
mod pull_signers;
mod random_feeds;
mod rebuild_index;
mod redirect_list;
mod region_command;
mod region_hidden;
mod region_none;
mod region_pages;
mod region_plugins;
mod region_themes;
mod region_validate;
mod regions_timing;
mod robots;
mod robots_plugins;
mod sandbox;
mod sandbox_timing;
mod sdk;
mod sdk_parity;
mod sdk_serve;
mod sdk_server;
mod sdk_timing;
mod search_collection;
mod search_command;
mod search_docs;
mod search_hidden;
mod search_languages;
mod search_page;
mod search_private;
mod search_settings;
mod search_theme;
mod search_timing;
#[path = "support/searching.rs"]
mod searching;
mod secret;
mod serve;
mod serve_addresses;
mod serve_automatic;
mod serve_https;
mod serve_ingress;
mod serve_stop;
mod serve_timing;
mod services_docs;
mod services_grants;
mod services_hostile;
mod services_keys;
mod services_models;
mod services_proxy;
mod services_sdk;
mod services_serve;
mod services_timing;
mod services_waiting;
mod settings_docs;
mod settings_environments;
mod settings_hostile;
mod settings_mistakes;
mod settings_reports;
mod settings_sdk;
mod settings_serve;
mod settings_theme;
mod settings_timing;
mod settings_untold;
mod signers_timing;
mod sitemap;
mod sitemap_failures;
mod sitemap_hidden;
mod sitemap_plugins;
mod sitemap_sdk;
mod sitemap_timing;
mod sitemap_written;
mod starter;
#[path = "support/subscribing.rs"]
mod subscribing;
mod taxonomy_list;
mod templates;
mod theme_add;
mod theme_addresses;
mod theme_assets;
mod theme_built_in;
mod theme_docs;
mod theme_failures;
mod theme_names;
mod theme_parity;
mod theme_render;
mod theme_sdk;
mod theme_serve;
mod theme_starter;
mod theme_timing;
mod theme_validate;
mod type_list;
mod validate;
mod validate_content;
mod variant_pages;
mod widgets_docs;
