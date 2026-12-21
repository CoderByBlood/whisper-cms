//! The integration tests of `application`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/history.rs"]
mod history;
#[path = "support/nth.rs"]
mod nth;
#[path = "support/served.rs"]
mod served;
#[path = "support/signed.rs"]
mod signed;
mod support;

mod address_report;
mod authorize;
mod configuration;
mod configuration_docs;
mod configuration_way;
mod content_check;
mod content_docs;
mod content_list;
mod content_render;
mod content_split;
mod content_validate;
mod extension_build;
mod extension_check;
mod extension_commit;
mod extension_docs;
mod extension_events;
mod extension_install;
mod extension_installed;
mod extension_invoke;
mod extension_load;
mod extension_manifest;
mod extension_review;
mod extension_seal;
mod extension_starter;
mod extension_trial;
mod field_check;
mod field_query;
mod former_addresses;
mod html_config;
mod index_codec;
mod index_commit_content;
mod index_queries;
mod index_rebuild;
mod index_snapshot;
mod ingress_config;
mod init;
mod keep_certificate;
mod link_check;
mod load;
mod permalink_config;
mod policy_docs;
mod policy_grants;
mod policy_load;
mod policy_publishers;
mod policy_signers;
mod policy_validate;
mod redirect_check;
mod redirect_config;
mod redirect_report;
mod redirect_resolve;
mod repository;
mod repository_decide;
mod repository_judge;
mod repository_pull_signed;
mod repository_read;
mod repository_verify;
mod resolve;
mod resolve_reference;
mod secrets;
mod secrets_properties;
mod secrets_settings;
mod server_settings;
mod serving_answer;
mod serving_rendered;
mod serving_start;
mod taxonomy_config;
mod taxonomy_list;
mod telemetry;
mod templates;
mod term_files;
mod type_config;
mod type_list;
mod validate;
mod visibility;
