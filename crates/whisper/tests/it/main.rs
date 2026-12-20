//! The integration tests of `whisper`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

// Shared by the test modules below.
#[path = "support/process.rs"]
mod process;
#[path = "support/serving.rs"]
mod serving;
#[path = "support/site.rs"]
mod site;
#[path = "support/site_repository.rs"]
mod site_repository;
#[path = "support/terminal.rs"]
mod terminal;

mod address_resolve;
mod cli;
mod content_list;
mod content_render;
mod content_timing;
mod diagnostics;
mod export;
mod https_timing;
mod index_equivalence;
mod index_interrupt;
mod index_timing;
mod init;
mod integrity;
mod policy;
mod pull;
mod pull_signers;
mod rebuild_index;
mod redirect_list;
mod secret;
mod serve;
mod serve_addresses;
mod serve_automatic;
mod serve_https;
mod serve_ingress;
mod serve_stop;
mod serve_timing;
mod signers_timing;
mod taxonomy_list;
mod type_list;
mod validate;
mod validate_content;
