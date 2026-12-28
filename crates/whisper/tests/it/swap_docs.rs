//! What the guides say of a changed configuration is what the server does (specs/040-blue-green-swaps US5; FR-025). Each line
//! of the log is held against docs/guide/live-content.md by `live_docs`.

use application::live::Step;

use crate::broken::{brought, site, titled};
use crate::living::{failed, living};

const LIVE: &str = include_str!("../../../../docs/guide/live-content.md");
const EXTENSIONS: &str = include_str!("../../../../docs/guide/extensions.md");
const METRICS: &str = include_str!("../../../../docs/contributing/observability.md");
const SCHEMA: &str = include_str!("../../../../docs/schemas/serve.schema.json");

/// What the server says where no table of the log can be made of: texts with a commit or a reason in them.
const SAYING: [&str; 2] = [
    include_str!("../../src/choose.rs"),
    include_str!("../../src/follow.rs"),
];

#[test]
fn each_outcome_of_a_swap_is_explained() {
    let swaps = METRICS
        .lines()
        .find(|line| line.contains("`whisper.instance.swaps`"));
    let swaps = swaps.unwrap_or_default();
    for outcome in Step::ALL.map(Step::as_str).into_iter().chain(["swapped"]) {
        assert!(
            swaps.contains(&format!("`{outcome}`")),
            "{outcome}: {swaps}"
        );
    }
}

#[test]
fn what_is_told_without_a_line_in_the_table_is_in_the_guide_too() {
    let says = |text: &str| SAYING.iter().any(|source| source.contains(text));
    for text in [
        "a start cannot come back to what is served now",
        "is not served: ",
    ] {
        assert!(says(text) && LIVE.contains(text), "{text}");
    }
    for part in [
        "held_back",
        "ops/served.toml",
        "whisper.live.waiting",
        "git revert",
    ] {
        assert!(LIVE.contains(part), "{part}");
    }
    assert!(EXTENSIONS.contains("plugin can exist twice in one server"));
}

/// The warning as the guide shows it, but for the commits and the reason, and `held_back` as the schema has it.
#[test]
fn a_start_after_a_failure_says_what_the_guide_shows() {
    let site = site();
    let server = living(&site);
    let mut files = titled("Another");
    files.insert("site.toml".to_owned(), b"titel = 1\n".to_vec());
    let newest = brought(&site, &files);
    failed(&server, &newest);
    let former = server.report["commit"].as_str().unwrap().to_owned();
    server.stop();
    let server = living(&site);
    let held = server.report["held_back"].clone();
    let reason = held["reason"].as_str().unwrap();
    let block = LIVE
        .split("```text\n")
        .find(|block| block.starts_with("warning: the newest"));
    let shown = block.unwrap().split("```").next().unwrap();
    let mut said = String::new();
    let values = [newest.as_str(), reason, former.as_str()];
    let mut values = values.into_iter();
    for part in shown.split_inclusive('…') {
        said.push_str(part.trim_end_matches('…'));
        if part.ends_with('…') {
            said.push_str(values.next().unwrap());
        }
    }
    server.log_with(&[&said]);
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
    let properties = &schema["$defs"]["serving"]["properties"]["held_back"]["properties"];
    let steps = properties["step"]["enum"].as_array().unwrap();
    assert!(steps.contains(&held["step"]), "{held}");
    server.stop();
}
