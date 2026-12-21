//! How soon the harness stops a handler that never ends: specs/024-extension-sdk US3 scenario 3,
//! within one second in builds without debug assertions and ten times that otherwise.

use std::time::{Duration, Instant};

use crate::extensions::Shop;
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::site::arg;

/// How much longer a build with debug assertions may take: this runs on every platform, unlike
/// `serve_timing`, which has the same.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

const FOREVER: &str = r#"format = 1

[[test]]
name = "is stopped"

[[test.step]]
send = "request.received"
path = "/"
expect = { outcome = "over-budget" }
"#;

#[test]
fn a_handler_that_never_ends_is_stopped_within_one_second() {
    let shop = Shop::new();
    for language in LANGUAGES {
        let out = format!("forever-{language}");
        build(&shop, &fixture(language, "forever"), &out, 0);
        let package = arg(&shop.work().join(&out));
        let project = tests_project(
            &shop,
            &format!("project-{language}"),
            &[("a.toml", FOREVER)],
        );
        let started = Instant::now();
        let report = test_report(&shop, &[&arg(&project), "--package", &package], 0);
        let took = started.elapsed();
        let outcome = &report["files"][0]["tests"][0]["steps"][0]["outcome"];
        assert!(
            outcome == "out-of-work" || outcome == "out-of-time",
            "{language}: {outcome}"
        );
        assert!(
            took < Duration::from_secs(1) * SLACK,
            "{language}: the whole run took {took:?}"
        );
    }
}
