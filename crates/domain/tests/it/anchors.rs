//! Heading anchors (specs/016-content-rendering research R7).

use domain::html::Anchor;

#[test]
fn an_anchor_is_the_headings_words_in_lowercase_with_hyphens() {
    for (heading, anchor) in [
        ("Getting started", "getting-started"),
        ("Überblick & Ziele", "überblick-ziele"),
        ("  --What's new?-- ", "what-s-new"),
        ("Version 2.0", "version-2-0"),
        ("日本語 の 見出し", "日本語-の-見出し"),
        ("हिन्दी", "हिन्दी"),
        ("Cafe\u{301}", "café"),
        ("İ", "i\u{307}"),
        ("", "section"),
        ("!!! …", "section"),
    ] {
        assert_eq!(Anchor::of(heading).as_str(), anchor, "{heading}");
    }
}

#[test]
fn a_repeated_anchor_is_numbered() {
    let anchor = Anchor::of("Example");
    assert_eq!(anchor.numbered(1).as_str(), "example-1");
    assert_eq!(anchor.numbered(12).to_string(), "example-12");
}
