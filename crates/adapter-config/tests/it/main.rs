//! The integration tests of `adapter-config`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod conformance;
mod content;
mod content_defects;
mod content_items;
mod crawler_config;
mod files;
mod fingerprint_properties;
mod front_matter_properties;
mod location;
mod manifest_text;
mod package;
mod parse;
mod policy_fingerprint;
mod random_settings;
mod random_settings_functional;
mod render;
mod template_context;
mod test_file;
mod yaml;
