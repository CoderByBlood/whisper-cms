//! Test projects of extensions whose handlers never end.

#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use std::time::{Duration, Instant};

use crate::extensions::Shop;
use crate::sdk::{build, fixture, test_report, tests_project};
use crate::site::arg;

const FOREVER: &str = r#"format = 1

[[test]]
name = "is stopped"

[[test.step]]
send = "request.received"
path = "/"
expect = { outcome = "over-budget" }
"#;

/// What a test of a handler in `language` that never ends says of how it ended, and how long the test took.
pub fn stopped(language: &str) -> (String, Duration) {
    let shop = Shop::new();
    let out = format!("forever-{language}");
    build(&shop, &fixture(language, "forever"), &out, 0);
    let package = arg(&shop.work().join(&out));
    let project = tests_project(&shop, "project", &[("a.toml", FOREVER)]);
    let started = Instant::now();
    let report = test_report(&shop, &[&arg(&project), "--package", &package], 0);
    let took = started.elapsed();
    let outcome = &report["files"][0]["tests"][0]["steps"][0]["outcome"];
    (outcome.as_str().unwrap().to_owned(), took)
}
