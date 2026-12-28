//! Conformance suites, one module per port (`conformance/<port>.rs`).
//!
//! A suite is a set of public functions that take the implementation under test and assert the
//! port's documented contract. Every adapter's `tests/` directory runs the suites for the ports it
//! implements, and this crate's own tests run each suite against its fake.

pub mod answering;
pub mod calling;
pub mod certificate_authority;
pub mod certificate_files;
pub mod certificate_use;
pub mod configuration_files;
pub mod configured;
pub mod content_files;
pub mod deciding;
pub mod emitting;
pub mod extension_states;
pub mod feed_markup;
pub mod folder;
pub mod front_matter;
pub mod handler_place;
pub mod index_search;
pub mod index_store;
pub mod index_update;
pub mod insertion_markup;
pub mod kept_snippets;
pub mod key_source;
pub mod markup;
pub mod metrics;
pub mod module_reader;
pub mod package_files;
pub mod package_place;
pub mod package_seal;
pub mod picture_reader;
pub mod places;
pub mod policy_engine;
pub mod proposing;
pub mod rendered_items;
pub mod repository;
pub mod repository_initializer;
pub mod sandbox;
pub mod secrets_store;
pub mod served_store;
pub mod service_caller;
pub mod shared;
pub mod signature_verifier;
pub mod site_files;
pub mod sitemap_store;
pub mod surroundings;
pub mod template_engine;
pub mod theme_setting_file;
pub mod told_store;
pub mod toolchain;

/// `Ok` when every check holds, else a message naming the port and each check that failed.
fn verdict<'a>(
    port: &str,
    checks: impl IntoIterator<Item = (bool, &'a str)>,
) -> Result<(), String> {
    let failed: Vec<&str> = checks
        .into_iter()
        .filter(|(held, _)| !held)
        .map(|(_, rule)| rule)
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the {port} contract does not hold:\n  {}",
            failed.join("\n  ")
        ))
    }
}
