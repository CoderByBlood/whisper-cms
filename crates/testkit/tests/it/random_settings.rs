//! The judge of random settings tells good values from bad ones
//! (specs/029-extension-configuration SC-003).

use testkit::random_settings::{file, problem};

#[test]
fn a_file_is_the_same_for_the_same_seed() {
    assert_eq!(file(7), file(7));
    assert_ne!(file(7), file(8));
}

#[test]
fn values_that_keep_every_rule_are_good() {
    let good = r##"{
        "text": "ab", "long": "a\nb", "whole": 90, "number": 1.5, "yes": true,
        "day": "2026-12-24T08:00:00Z", "pick": ["one", "two"], "color": "#c0ffee",
        "link": "/blog/a", "logo": "/blog/media/a.png",
        "rows": [{ "name": "AT", "price": 0 }]
    }"##;
    assert_eq!(problem(good), None);
    let elsewhere = r#"{"link": "https://example.com/", "logo": "https://example.com/a.png"}"#;
    assert_eq!(problem(elsewhere), None);
}

#[test]
fn every_broken_rule_is_told() {
    for (name, value) in [
        ("text", "\"a\""),
        ("text", "\"a\\nb\""),
        ("long", "\"\""),
        ("whole", "1.5"),
        ("whole", "91"),
        ("number", "\"1\""),
        ("yes", "0"),
        ("day", "\"2026-12-24T08:00:00+02:00\""),
        ("day", "\"2025-12-24T08:00:00Z\""),
        ("pick", "[]"),
        ("pick", "[\"one\",\"one\"]"),
        ("pick", "[\"three\"]"),
        ("color", "\"#C0FFEE\""),
        ("link", "\"javascript:alert(1)\""),
        ("logo", "\"/blog/media/../a.png\""),
        ("rows", "[{\"name\":\"AT\"}]"),
        ("rows", "[]"),
        ("other", "1"),
    ] {
        let said = problem(&format!("{{\"{name}\":{value}}}"));
        assert_eq!(said, Some(format!("{name} is {value}")));
    }
    for text in ["[]", "", "{"] {
        assert_eq!(problem(text), Some(format!("{text:?} is no object")));
    }
}
