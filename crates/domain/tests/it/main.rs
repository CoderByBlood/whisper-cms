//! The integration tests of `domain`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod configuration;
mod content_dates;
mod content_properties;
mod content_set;
mod content_types;
mod content_values;
mod field_values;
mod fields;
mod path_pattern;
mod policy;
mod repository;
mod repository_properties;
mod secrets;
mod sensitive;
mod signing_key;
mod taxonomy;
mod term_set;
mod verdict;
mod visibility;
