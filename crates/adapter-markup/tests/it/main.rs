//! The integration tests of `adapter-markup`, built as one test binary.

mod agreement;
mod attacks;
mod complexity_performance;
mod complexity_reference;
mod components;
mod conformance;
mod examples;
mod insertion;
mod limits;
mod markdown;
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only Linux has the tests of pages")
)]
mod patterns;
mod plain_text;
mod proposals_functional;
mod random_components;
mod random_components_functional;
mod random_feed_answers;
mod random_feeds_functional;
mod random_proposals;
mod reader;
mod schema_version;
mod whole;
