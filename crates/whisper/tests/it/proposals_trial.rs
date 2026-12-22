//! `whisper extension test` of a theme with what plugins propose (specs/026-plugin-response-proposals
//! FR-028, contracts/test-file.md).

use crate::extensions::Shop;
use crate::proposals::page_theme;
use crate::sdk::{test_report, tests_project};
use crate::site::arg;
use crate::theme_parity::example;

/// The report of the test that sends `step` to a theme that accepts no scripts, on the site in the
/// folder `site`, which ends with `status`.
fn tested(site: &str, step: &str, status: i32) -> serde_json::Value {
    let shop = Shop::new();
    let theme = shop.offer("theme", &page_theme("[accepts]\nscripts = false\n"));
    let site = serde_json::Value::from(site);
    let text = format!(
        "format = 1\nsite = {site}\n\n[[test]]\nname = \"proposed\"\nmoment = 2026-12-21T09:00:00Z\n\n\
         [[test.step]]\nget = \"/2026/12/first/\"\n{step}\n"
    );
    let project = tests_project(&shop, "tests", &[("t.toml", &text)]);
    test_report(&shop, &[&arg(&project), "--package", &theme], status)
}

#[test]
fn a_theme_is_tested_with_what_plugins_propose() {
    let step = r#"proposals = [
    { from = "acme/notice", insert = "body-end", html = "<p>Closed.", when = { kinds = ["post"] } },
    { from = "acme/stats", insert = "body-end", script = "https://stats.example/js/s.js" },
    { from = "acme/stats", header = ["x-robots-tag", "noindex"] },
]
expect.decisions = ["applied", "discarded", "applied"]
expect.headers = { x-robots-tag = "noindex" }
expect.page = ["<p>Closed.</p></body>"]
expect.page-without = ["stats.example"]"#;
    let report = tested(&example().display().to_string(), step, 0);
    let found = &report["files"][0]["tests"][0]["steps"];
    let last = found.as_array().and_then(|steps| steps.last());
    let decisions = last.map(|step| step["decisions"].clone());
    let expected = serde_json::json!(["applied", "discarded", "applied"]);
    assert_eq!(decisions, Some(expected));
}

#[test]
fn a_proposal_that_the_site_does_not_permit_is_a_mistake_of_the_file() {
    let step =
        r#"proposals = [{ from = "acme/a", insert = "body-end", html = "<iframe></iframe>" }]"#;
    let report = tested(&example().display().to_string(), step, 65);
    assert_eq!(report["reason"], "invalid-test-file");
    let message = report["message"].to_string();
    assert!(
        message.contains("tests/t.toml:10:14: this proposal would be refused as `markup`"),
        "{message}"
    );
    // A site that cannot be read is what is wrong, and not the proposal.
    let report = tested("no-site", step, 65);
    assert_eq!(report["reason"], "invalid-site");
}
