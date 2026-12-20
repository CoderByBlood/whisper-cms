//! The integration tests of `domain`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod addresses;
mod anchors;
mod certificate;
mod configuration;
mod content_dates;
mod content_properties;
mod content_set;
mod content_types;
mod content_values;
mod cors_rules;
mod extension_files;
mod extension_manifest;
mod field_values;
mod fields;
mod html;
mod links;
mod media;
mod path_pattern;
mod policy;
mod rate_limit;
mod redirect_chains;
mod redirects;
mod repository;
mod repository_properties;
mod request_path;
mod secrets;
mod sensitive;
mod serving_way;
mod signing_key;
mod structure;
mod taxonomy;
mod term_set;
mod verdict;
mod visibility;
mod visitor_address;
