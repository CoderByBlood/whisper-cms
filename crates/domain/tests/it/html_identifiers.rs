//! Finding identifiers in cleaned HTML (specs/035-theme-regions-widgets contracts/library-api.md).

use domain::html::has_identifiers;
use proptest::prelude::*;

#[test]
fn an_identifier_of_any_element_is_found() {
    for html in [
        "<p id=\"main\">a</p>",
        "a <b>b</b><i class=\"x\" id=\"y\">c</i>",
        "<img alt=\"a > b\" id=\"c\">",
        "<p title=\"&quot;\"><a href=\"/\" id=\"\">a</a>",
    ] {
        assert!(has_identifiers(html), "{html}");
    }
}

#[test]
fn an_identifier_that_is_only_text_or_a_value_does_not_count() {
    for html in [
        "",
        "id=\"main\"",
        "<p>a id=\"main\"</p>",
        "<p title=\" id=\">a</p>",
        "<p title=\"<b id=c>\">a</p>",
        "<p data-id=\"1\" headers=\"id\">a</p>",
        "<p",
        "a < b",
    ] {
        assert!(!has_identifiers(html), "{html}");
    }
}

proptest! {
    #[test]
    fn any_text_is_read(html in "[<>\" a-z=é/]{0,40}") {
        let _ = has_identifiers(&html);
    }
}
