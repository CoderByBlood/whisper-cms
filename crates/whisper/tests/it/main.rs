//! The integration tests of `whisper`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).
//!
//! A release build, which only the tests in modules named after their type need (constitution, Types of tests), leaves
//! out the modules that none of these uses: each is under `cfg(debug_assertions)`, as building them takes long.
#![cfg_attr(
    not(debug_assertions),
    expect(
        dead_code,
        unused_imports,
        reason = "helpers of the tests that are left out"
    )
)]
// Elsewhere than on Unix, the tests that need its tools are left out.
#![cfg_attr(
    all(debug_assertions, not(unix)),
    expect(dead_code, reason = "helpers of the tests that are left out")
)]

// Shared by the test modules below.
#[path = "support/broken.rs"]
mod broken;
#[path = "support/callers.rs"]
mod callers;
#[path = "support/child.rs"]
mod child;
#[path = "support/crawling.rs"]
mod crawling;
#[path = "support/default_theme.rs"]
mod default_theme;
#[path = "support/encrypted.rs"]
mod encrypted;
#[path = "support/extensions.rs"]
mod extensions;
#[path = "support/forever.rs"]
mod forever;
#[cfg(unix)]
#[path = "support/full_site.rs"]
mod full_site;
#[path = "support/large_theme.rs"]
mod large_theme;
#[cfg(unix)]
#[path = "support/machine.rs"]
mod machine;
#[path = "support/many_extensions.rs"]
mod many_extensions;
#[path = "support/measuring.rs"]
mod measuring;
#[cfg(unix)]
#[path = "support/misbehaving.rs"]
mod misbehaving;
#[path = "support/notices.rs"]
mod notices;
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
#[cfg(unix)]
#[path = "support/wire.rs"]
mod wire;
#[cfg(unix)]
#[path = "support/words.rs"]
mod words;

mod accessibility;
#[cfg(debug_assertions)]
mod address_resolve;
#[cfg(debug_assertions)]
mod canonical;
#[cfg(debug_assertions)]
mod child_theme_commands;
#[cfg(debug_assertions)]
mod child_theme_docs;
#[cfg(debug_assertions)]
mod child_theme_hostile;
#[cfg(debug_assertions)]
mod child_theme_pages;
mod child_theme_reference;
#[cfg(debug_assertions)]
mod child_theme_reports;
#[cfg(debug_assertions)]
mod child_theme_settings;
#[cfg(debug_assertions)]
mod child_theme_unusable;
#[cfg(debug_assertions)]
mod child_theme_update;
#[cfg(debug_assertions)]
mod cli;
#[cfg(debug_assertions)]
mod clock;
#[cfg(debug_assertions)]
mod component_command;
#[cfg(debug_assertions)]
mod component_gone;
#[cfg(debug_assertions)]
mod component_mistakes;
#[cfg(debug_assertions)]
mod component_pages;
#[cfg(debug_assertions)]
mod component_provide;
mod component_themes;
#[path = "support/components.rs"]
mod components;
#[cfg(debug_assertions)]
mod components_docs;
mod components_reference;
#[cfg(debug_assertions)]
mod content_changed;
#[cfg(debug_assertions)]
mod content_changed_sdk;
#[cfg(debug_assertions)]
mod content_list;
mod content_reference;
#[cfg(debug_assertions)]
mod content_render;
#[cfg(debug_assertions)]
mod default_theme_docs;
#[cfg(debug_assertions)]
mod default_theme_links;
#[cfg(debug_assertions)]
mod default_theme_package;
#[cfg(debug_assertions)]
mod default_theme_pages;
mod default_theme_reference;
#[cfg(debug_assertions)]
mod diagnostics;
#[cfg(debug_assertions)]
mod discovery_docs;
#[cfg(debug_assertions)]
mod discovery_themes;
#[cfg(debug_assertions)]
mod endpoints_docs;
#[cfg(debug_assertions)]
mod endpoints_events;
#[cfg(debug_assertions)]
mod endpoints_grants;
#[cfg(debug_assertions)]
mod endpoints_hostile;
#[cfg(debug_assertions)]
mod endpoints_proofs;
#[cfg(debug_assertions)]
mod endpoints_read;
mod endpoints_reference;
#[cfg(debug_assertions)]
mod endpoints_sdk;
#[cfg(debug_assertions)]
mod endpoints_serve;
mod events;
mod events_reference;
#[cfg(debug_assertions)]
mod export;
mod extension_damage;
mod extension_functional;
mod extension_install;
mod extension_load;
mod extension_performance;
mod extension_reference;
#[cfg(debug_assertions)]
mod extension_seal;
#[cfg(debug_assertions)]
mod extension_validate;
#[cfg(debug_assertions)]
mod feeds_archives;
#[cfg(debug_assertions)]
mod feeds_docs;
#[cfg(debug_assertions)]
mod feeds_hidden;
#[cfg(debug_assertions)]
mod feeds_identity;
#[cfg(debug_assertions)]
mod feeds_page;
#[cfg(debug_assertions)]
mod feeds_plugin;
mod feeds_reference;
#[cfg(debug_assertions)]
mod feeds_settings;
#[cfg(debug_assertions)]
mod feeds_theme;
#[cfg(debug_assertions)]
mod follows_docs;
#[cfg(debug_assertions)]
mod front_page;
mod full_site_reference;
#[cfg(debug_assertions)]
mod gallery_pages;
#[cfg(debug_assertions)]
mod hierarchy;
mod https_functional;
mod https_performance;
mod https_reference;
#[cfg(debug_assertions)]
mod icon;
#[cfg(debug_assertions)]
mod index_equivalence;
#[cfg(debug_assertions)]
mod index_interrupt;
mod index_reference;
#[cfg(debug_assertions)]
mod index_renewed;
#[path = "support/indexed.rs"]
mod indexed;
#[cfg(debug_assertions)]
mod init;
#[cfg(debug_assertions)]
mod integrity;
#[cfg(debug_assertions)]
mod kept_out;
#[path = "support/library.rs"]
mod library;
#[cfg(debug_assertions)]
mod library_command;
#[cfg(debug_assertions)]
mod library_pages;
#[cfg(debug_assertions)]
mod live;
#[cfg(debug_assertions)]
mod live_docs;
mod live_functional;
mod live_interrupt;
#[cfg(debug_assertions)]
mod live_invalid;
mod live_notice;
mod live_performance;
mod live_reference;
#[cfg(debug_assertions)]
mod live_refused;
#[cfg(debug_assertions)]
mod live_remote;
#[cfg(debug_assertions)]
mod live_reports;
#[path = "support/living.rs"]
mod living;
#[cfg(debug_assertions)]
mod media_docs;
#[cfg(debug_assertions)]
mod media_mistakes;
#[cfg(debug_assertions)]
mod media_pages;
#[cfg(debug_assertions)]
mod media_provide;
mod media_reference;
#[cfg(debug_assertions)]
mod menu_changes;
#[cfg(debug_assertions)]
mod menu_command;
#[cfg(debug_assertions)]
mod menu_hidden;
#[cfg(debug_assertions)]
mod menu_levels;
#[cfg(debug_assertions)]
mod menu_locations;
#[cfg(debug_assertions)]
mod menu_none;
mod menu_pages;
#[cfg(debug_assertions)]
mod menu_plugins;
#[cfg(debug_assertions)]
mod menu_reach;
#[cfg(debug_assertions)]
mod menu_validate;
#[cfg(debug_assertions)]
mod menus_docs;
mod menus_reference;
#[cfg(debug_assertions)]
#[path = "support/moment.rs"]
mod moment;
mod on_the_machine;
#[cfg(debug_assertions)]
mod pattern_pages;
mod plugin_content;
#[cfg(debug_assertions)]
mod plugin_content_hidden;
mod plugin_content_reference;
#[cfg(debug_assertions)]
mod plugin_events_docs;
#[cfg(debug_assertions)]
mod plugin_events_grants;
#[cfg(debug_assertions)]
mod plugin_events_mismatch;
#[cfg(debug_assertions)]
mod plugin_events_order;
#[cfg(debug_assertions)]
mod plugin_events_proposals;
mod plugin_events_reference;
#[cfg(debug_assertions)]
mod plugin_events_sdk;
#[cfg(debug_assertions)]
mod plugin_events_serve;
#[cfg(debug_assertions)]
mod policy;
#[cfg(debug_assertions)]
mod proposals_detour;
#[cfg(debug_assertions)]
mod proposals_development;
#[cfg(debug_assertions)]
mod proposals_docs;
#[cfg(debug_assertions)]
mod proposals_hidden;
#[cfg(debug_assertions)]
mod proposals_hostile;
#[cfg(debug_assertions)]
mod proposals_order;
mod proposals_reference;
#[cfg(debug_assertions)]
mod proposals_sdk;
#[cfg(debug_assertions)]
mod proposals_serve;
#[cfg(debug_assertions)]
mod proposals_theme;
#[cfg(debug_assertions)]
mod proposals_trial;
#[cfg(debug_assertions)]
mod pull;
#[cfg(debug_assertions)]
mod pull_signers;
#[cfg(debug_assertions)]
mod random_feeds;
mod random_notices_functional;
mod random_notices_performance;
mod random_swaps;
mod random_swaps_functional;
#[cfg(debug_assertions)]
mod rebuild_index;
#[cfg(debug_assertions)]
mod redirect_list;
#[cfg(debug_assertions)]
mod region_command;
#[cfg(debug_assertions)]
mod region_hidden;
#[cfg(debug_assertions)]
mod region_none;
mod region_pages;
#[cfg(debug_assertions)]
mod region_plugins;
#[cfg(debug_assertions)]
mod region_themes;
#[cfg(debug_assertions)]
mod region_validate;
mod regions_reference;
#[cfg(debug_assertions)]
mod robots;
#[cfg(debug_assertions)]
mod robots_plugins;
#[cfg(debug_assertions)]
mod sandbox;
mod sandbox_functional;
mod sandbox_performance;
mod sandbox_reference;
mod sdk;
mod sdk_functional;
#[cfg(debug_assertions)]
mod sdk_parity;
mod sdk_reference;
mod sdk_serve;
#[cfg(debug_assertions)]
mod sdk_server;
#[cfg(debug_assertions)]
mod search_collection;
#[cfg(debug_assertions)]
mod search_command;
#[cfg(debug_assertions)]
mod search_docs;
#[cfg(debug_assertions)]
mod search_hidden;
#[cfg(debug_assertions)]
mod search_languages;
#[cfg(debug_assertions)]
mod search_page;
#[cfg(debug_assertions)]
mod search_private;
mod search_reference;
#[cfg(debug_assertions)]
mod search_settings;
#[cfg(debug_assertions)]
mod search_theme;
#[path = "support/searching.rs"]
mod searching;
#[cfg(debug_assertions)]
mod secret;
mod serve;
#[cfg(debug_assertions)]
mod serve_addresses;
mod serve_automatic;
mod serve_functional;
mod serve_https;
#[cfg(debug_assertions)]
mod serve_ingress;
mod serve_performance;
mod serve_reference;
#[cfg(debug_assertions)]
mod serve_stop;
#[cfg(debug_assertions)]
mod services_docs;
#[cfg(debug_assertions)]
mod services_grants;
#[cfg(debug_assertions)]
mod services_hostile;
#[cfg(debug_assertions)]
mod services_keys;
#[cfg(debug_assertions)]
mod services_models;
mod services_performance;
#[cfg(debug_assertions)]
mod services_proxy;
mod services_reference;
#[cfg(debug_assertions)]
mod services_sdk;
#[cfg(debug_assertions)]
mod services_serve;
#[cfg(debug_assertions)]
mod services_waiting;
#[cfg(debug_assertions)]
mod settings_docs;
#[cfg(debug_assertions)]
mod settings_environments;
#[cfg(debug_assertions)]
mod settings_hostile;
#[cfg(debug_assertions)]
mod settings_mistakes;
mod settings_reference;
#[cfg(debug_assertions)]
mod settings_reports;
#[cfg(debug_assertions)]
mod settings_sdk;
#[cfg(debug_assertions)]
mod settings_serve;
#[cfg(debug_assertions)]
mod settings_theme;
#[cfg(debug_assertions)]
mod settings_untold;
mod signers_reference;
#[cfg(debug_assertions)]
mod sitemap;
#[cfg(debug_assertions)]
mod sitemap_failures;
mod sitemap_functional;
#[cfg(debug_assertions)]
mod sitemap_hidden;
mod sitemap_performance;
#[cfg(debug_assertions)]
mod sitemap_plugins;
mod sitemap_reference;
#[cfg(debug_assertions)]
mod sitemap_sdk;
#[cfg(debug_assertions)]
mod sitemap_written;
#[cfg(debug_assertions)]
mod starter;
#[path = "support/subscribing.rs"]
mod subscribing;
#[cfg(debug_assertions)]
mod swap;
#[cfg(debug_assertions)]
mod swap_docs;
#[cfg(debug_assertions)]
mod swap_failures;
mod swap_functional;
#[cfg(debug_assertions)]
mod swap_https;
mod swap_interrupt;
mod swap_performance;
#[cfg(debug_assertions)]
mod swap_plugins;
mod swap_reference;
#[cfg(debug_assertions)]
mod swap_reports;
#[cfg(debug_assertions)]
mod swap_restart;
#[cfg(debug_assertions)]
mod swap_signers;
#[cfg(debug_assertions)]
mod swap_visitors;
#[cfg(debug_assertions)]
mod swap_withdrawn;
#[cfg(debug_assertions)]
mod taxonomy_list;
#[cfg(debug_assertions)]
mod templates;
#[cfg(debug_assertions)]
mod theme_add;
#[cfg(debug_assertions)]
mod theme_addresses;
#[cfg(debug_assertions)]
mod theme_assets;
#[cfg(debug_assertions)]
mod theme_built_in;
#[cfg(debug_assertions)]
mod theme_docs;
#[cfg(debug_assertions)]
mod theme_failures;
#[cfg(debug_assertions)]
mod theme_names;
mod theme_parity;
mod theme_performance;
mod theme_reference;
#[cfg(debug_assertions)]
mod theme_render;
#[cfg(debug_assertions)]
mod theme_sdk;
#[cfg(debug_assertions)]
mod theme_serve;
#[cfg(debug_assertions)]
mod theme_starter;
#[cfg(debug_assertions)]
mod theme_validate;
mod type_list;
#[cfg(debug_assertions)]
mod validate;
#[cfg(debug_assertions)]
mod validate_content;
mod variant_pages;
#[cfg(debug_assertions)]
mod widgets_docs;
