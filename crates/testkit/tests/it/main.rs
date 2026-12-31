//! The integration tests of `testkit`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).
//!
//! A release build, which only the tests in modules named after their type need (constitution, Types of tests), leaves
//! out the modules that none of these uses: each is under `cfg(debug_assertions)`, as building them takes long.

#[cfg(debug_assertions)]
mod acme;
#[cfg(debug_assertions)]
mod answers;
#[cfg(debug_assertions)]
mod attackers;
#[cfg(debug_assertions)]
mod certificates_conformance;
#[cfg(debug_assertions)]
mod collector;
#[cfg(debug_assertions)]
mod configuration_conformance;
#[cfg(debug_assertions)]
mod content_conformance;
#[cfg(debug_assertions)]
mod endpoints;
#[cfg(debug_assertions)]
mod feed_markup_conformance;
#[cfg(debug_assertions)]
mod folder;
#[cfg(debug_assertions)]
mod git;
#[cfg(debug_assertions)]
mod git_signed;
#[cfg(debug_assertions)]
mod http2;
#[cfg(debug_assertions)]
mod index_conformance;
#[cfg(debug_assertions)]
mod index_update_conformance;
#[cfg(debug_assertions)]
mod insertion_conformance;
#[cfg(debug_assertions)]
mod markup_conformance;
#[cfg(debug_assertions)]
mod metrics_conformance;
#[cfg(debug_assertions)]
mod packages;
#[cfg(debug_assertions)]
mod packages_conformance;
#[cfg(debug_assertions)]
mod pictures_conformance;
#[cfg(debug_assertions)]
mod plain_hierarchy;
#[cfg(debug_assertions)]
mod plain_inheritance;
#[cfg(debug_assertions)]
mod plain_menus;
#[cfg(debug_assertions)]
mod plain_regions;
#[cfg(debug_assertions)]
mod plain_search;
#[cfg(debug_assertions)]
mod policy_conformance;
#[cfg(debug_assertions)]
mod proxy;
#[cfg(debug_assertions)]
mod random_feeds;
mod random_requests;
mod random_requests_functional;
#[cfg(debug_assertions)]
mod random_settings;
#[cfg(debug_assertions)]
mod random_templates;
#[cfg(debug_assertions)]
mod rendered_conformance;
#[cfg(debug_assertions)]
mod repository_conformance;
#[cfg(debug_assertions)]
mod repository_line;
#[cfg(debug_assertions)]
mod resolution;
#[cfg(debug_assertions)]
mod sandbox_conformance;
#[cfg(debug_assertions)]
mod secrets_conformance;
#[cfg(debug_assertions)]
mod served_conformance;
#[cfg(debug_assertions)]
mod services_conformance;
#[cfg(debug_assertions)]
mod shared_conformance;
#[cfg(debug_assertions)]
mod signatures_conformance;
#[cfg(debug_assertions)]
mod site_files_conformance;
#[cfg(debug_assertions)]
mod sitemap_conformance;
#[cfg(debug_assertions)]
mod templates_conformance;
#[cfg(debug_assertions)]
mod told_conformance;
#[cfg(debug_assertions)]
mod toolchain;
#[cfg(debug_assertions)]
mod tree;
