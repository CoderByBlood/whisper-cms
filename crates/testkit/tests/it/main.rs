//! The integration tests of `testkit`, built as one test binary so that it is compiled
//! and linked once (each `tests/*.rs` file would otherwise be its own binary).

mod acme;
mod answers;
mod attackers;
mod certificates_conformance;
mod collector;
mod configuration_conformance;
mod content_conformance;
mod endpoints;
mod folder;
mod git;
mod git_signed;
mod http2;
mod index_conformance;
mod insertion_conformance;
mod markup_conformance;
mod metrics_conformance;
mod packages;
mod packages_conformance;
mod policy_conformance;
mod proxy;
mod random_requests;
mod random_requests_timing;
mod random_settings;
mod random_templates;
mod rendered_conformance;
mod repository_conformance;
mod repository_line;
mod resolution;
mod sandbox_conformance;
mod secrets_conformance;
mod services_conformance;
mod signatures_conformance;
mod site_files_conformance;
mod templates_conformance;
mod toolchain;
