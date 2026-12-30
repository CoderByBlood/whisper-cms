//! What is reported is what would be removed, and where it is (FR-010, research R5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_markup::Markdown;
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupReport, MarkupRules, Refused};
use domain::html::{AddressUse, AttributeName, ElementName, PermittedHtml};
use proptest::prelude::*;

use crate::reader::{Piece, most_attributes, pieces};

/// The built-in list with frames, text areas, and styles.
fn more() -> PermittedHtml {
    let names = |names: &[&str]| {
        names
            .iter()
            .map(|name| AttributeName::parse(name).unwrap())
            .collect()
    };
    PermittedHtml::built_in()
        .with(
            names(&["style"]),
            [
                (ElementName::parse("iframe").unwrap(), names(&["src"])),
                (ElementName::parse("textarea").unwrap(), names(&[])),
                (ElementName::parse("input").unwrap(), names(&["type"])),
            ]
            .into(),
        )
        .unwrap()
}

/// What is refused in `body`, as kind, line, and column.
fn refused(body: &str, permitted: &PermittedHtml) -> Vec<(Refused, u32, u32)> {
    Markdown
        .inspect(body, MarkupRules::html(permitted))
        .refused
        .into_iter()
        .map(|found| (found.what, found.position.line, found.position.column))
        .collect()
}

/// Where the first refused thing in `body` is.
fn first(body: &str) -> Option<(u32, u32)> {
    refused(body, &PermittedHtml::built_in())
        .first()
        .map(|(_, line, column)| (*line, *column))
}

#[test]
fn every_kind_is_reported() {
    let built_in = PermittedHtml::built_in();
    let of = |body: &str| -> Vec<Refused> {
        refused(body, &built_in)
            .into_iter()
            .map(|(what, _, _)| what)
            .collect()
    };
    assert_eq!(of("<button>x</button>"), [Refused::Element(Some("button"))]);
    assert_eq!(of("a Vec<String> b"), [Refused::Element(None)]);
    assert_eq!(
        of("<b onclick=\"x\" data-x title=\"y\">x</b>"),
        [
            Refused::Attribute(Some("onclick")),
            Refused::Attribute(None)
        ]
    );
    // The second of them is.
    assert_eq!(
        refused("<p id=\"a\">x</p><p id=\"a\">x</p>", &built_in),
        [(Refused::Attribute(Some("id")), 1, 16)]
    );
    assert_eq!(
        of("<input type=\"text\">"),
        [Refused::Attribute(Some("type"))]
    );
    assert_eq!(of("<input type=\"checkbox\" disabled>"), []);
    assert_eq!(of("<div title=\"x"), [Refused::Unfinished]);
    assert_eq!(of("<div></div title=\"x"), [Refused::Unfinished]);
    assert_eq!(of("<script>x"), [Refused::Element(Some("script"))]);
    assert_eq!(
        of("<script><b onclick=\"x\"></script><u onclick=\"x\">y</u>"),
        [
            Refused::Element(Some("script")),
            Refused::Attribute(Some("onclick"))
        ]
    );
    let with_more = |body: &str| -> Vec<Refused> {
        refused(body, &more())
            .into_iter()
            .map(|(what, _, _)| what)
            .collect()
    };
    assert_eq!(
        with_more("<p style=\"COLOR: red; position: fixed;; top: 0\">x</p>"),
        [Refused::StyleProperty, Refused::StyleProperty]
    );
    assert_eq!(
        with_more("<p style=\"color: url(x)\">x</p>"),
        [Refused::Attribute(Some("style"))]
    );
    assert_eq!(with_more("<input type=\"text\">"), []);
    assert_eq!(
        with_more("<iframe src=\"https://example.com\"></iframe>"),
        []
    );
    assert_eq!(with_more("<iframe>a </b> b"), [Refused::Unfinished]);
    assert_eq!(with_more("<textarea>a"), [Refused::Unfinished]);
}

#[test]
fn comments_and_elements_left_open_are_not_reported() {
    for body in [
        "<!-- <script> -->",
        "<!-- left open <b onclick>",
        "a <!-- x --> b",
        "<!DOCTYPE html>",
        "<?php x ?>",
        "<? left open",
        "</ x>",
        "</div>",
        "<div><b>x",
        "a < b, 1 <2",
        "`<script>`",
        "    <script>",
    ] {
        assert_eq!(refused(body, &PermittedHtml::built_in()), [], "{body}");
    }
}

#[test]
fn a_tag_is_reported_at_its_line_and_character() {
    for (body, place) in [
        ("<button>", (1, 1)),
        ("a\nb <button> c", (2, 3)),
        ("é日 <button>", (1, 4)),
        ("<div>\n  é<button>\n</div>", (2, 4)),
        ("a\r\n\r\n<div>\r\n <button>\r\n</div>", (4, 2)),
        ("> a\n> <button>", (2, 3)),
        ("> <div>\n> é <button>", (2, 5)),
        ("> <div>\n<button>", (2, 1)),
        ("- a\n\n  <div>\n    <button>\n  </div>", (4, 5)),
        ("1. > <div\n   > title=\"<button>\"><button>", (2, 23)),
        ("| a |\n| - |\n| x <button> |", (3, 5)),
        ("# a <button>", (1, 5)),
        ("a[^1]\n\n[^1]: b <button>", (3, 9)),
        ("  <div><button>", (1, 8)),
        ("<!-- <button>\n--><button>", (2, 4)),
        ("<style><button></style><button>", (1, 1)),
        ("a <b\ntitle=\"x\"><button>", (2, 11)),
    ] {
        assert_eq!(first(body), Some(place), "{body:?}");
    }
}

#[test]
fn addresses_are_found_in_order_at_the_start_of_their_link() {
    let report = Markdown.inspect(
        "é [a](b.md) ![c](d.jpg)\n\n<a href=\"e.md\">f</a> [g][h] <https://i.example>\n\n\
         <img src=\"j.jpg\" srcset=\"k.jpg 1x, l.jpg 2x\"><button href=\"m\">\n\n[h]: n.md\n",
        MarkupRules::html(&PermittedHtml::built_in()),
    );
    let found: Vec<(&str, AddressUse, u32, u32)> = report
        .links
        .iter()
        .map(|link| {
            let place = link.position;
            (link.written.as_str(), link.used, place.line, place.column)
        })
        .collect();
    assert_eq!(
        found,
        [
            ("b.md", AddressUse::Link, 1, 3),
            ("d.jpg", AddressUse::Load, 1, 13),
            ("e.md", AddressUse::Link, 3, 1),
            ("n.md", AddressUse::Link, 3, 22),
            ("https://i.example", AddressUse::Link, 3, 29),
            ("j.jpg", AddressUse::Load, 5, 1),
            ("k.jpg", AddressUse::Load, 5, 1),
            ("l.jpg", AddressUse::Load, 5, 1),
        ]
    );
}

#[test]
fn names_that_html_does_not_have_are_never_given() {
    let report = Markdown.inspect(
        "<secret-name secret-name=\"secret\">x</secret-name>\n\n<b secret>x</b>",
        MarkupRules::html(&PermittedHtml::built_in()),
    );
    assert_eq!(report.refused.len(), 2);
    assert!(!format!("{report:?}").contains("secret"));
}

/// A paragraph of one element with attributes, some permitted and some not, at its right place.
fn element() -> impl Strategy<Value = String> {
    let name = prop::sample::select(vec![
        "b", "kbd", "del", "time", "a", "span", "button", "font", "q", "iframe",
    ]);
    let attribute = prop::sample::select(vec![
        "title=\"a &amp; b\"",
        "lang=en",
        "datetime='2026'",
        "cite=/x",
        "href=\"https://example.com/\"",
        "onclick=x",
        "class=y",
        "style=\"color: red\"",
        "style=\"color: red; top: 1px\"",
        "dir=ltr",
    ]);
    (
        name,
        prop::collection::btree_set(attribute, 0..3),
        any::<bool>(),
    )
        .prop_map(|(name, attributes, block)| {
            let attributes: Vec<&str> = attributes.into_iter().collect();
            let start = if block { "" } else { "text " };
            format!("{start}<{name} {}></{name}>\n\n", attributes.join(" "))
        })
}

/// The elements of `html` that [`element`] writes, with the declarations of each style.
fn kept(html: &str) -> Vec<Piece> {
    pieces(html)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Open(name, _) if name == "p" => None,
            Piece::Open(name, attributes) => {
                let attributes = attributes
                    .into_iter()
                    .map(|(name, value)| match name.as_str() {
                        "style" => (name, value.replace(": ", ":").replace("; ", ";")),
                        _ => (name, value),
                    })
                    .collect();
                Some(Piece::Open(name, attributes))
            }
            _ => None,
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn a_body_loses_something_exactly_when_it_is_reported(
        elements in prop::collection::vec(element(), 0..4),
        additions in any::<bool>(),
    ) {
        let permitted = if additions { more() } else { PermittedHtml::built_in() };
        let body = elements.concat();
        let MarkupReport { refused, excess, .. } = Markdown.inspect(&body, MarkupRules::html(&permitted));
        let content = Markdown
            .render(&body, MarkupRules::html(&permitted), |to: &str, _| LinkAnswer::Leads(to.to_owned()))
            .unwrap()
            .content;
        prop_assert_eq!(excess, None);
        let complete = kept(&content.html) == kept(&body);
        prop_assert_eq!(complete, refused.is_empty(), "{}\n{}\n{:?}", body, content.html, refused);
    }
}

/// What only looks like a tag, or stands in a comment, is no tag, and what follows it is read.
#[test]
fn what_is_no_tag_hides_nothing() {
    let unfinished = |body: &str| {
        let found = refused(body, &more());
        let what: Vec<_> = found.into_iter().map(|(what, ..)| what).collect();
        assert!(
            matches!(what.as_slice(), [] | [Refused::Unfinished]),
            "{body}: {what:?}"
        );
        !what.is_empty()
    };
    for before in [
        "",
        "a long text <!-- x -->",
        "<!x>",
        "<?x>",
        "</>",
        "<!>",
        "<textarea></x></textarea>",
    ] {
        assert!(
            unfinished(&format!("<div>{before}<b title=\"x")),
            "{before}"
        );
        assert!(
            !unfinished(&format!("<div>{before}<b title=\"x\">")),
            "{before}"
        );
    }
    for inside in [
        "<!-- > <a title=\" -->",
        "<! <a title=\" >",
        "</3 title=\" >",
        "<3 title=\" >",
    ] {
        assert!(!unfinished(&format!("<div>{inside}</div>")), "{inside}");
    }
}

/// Of an element without its end, only one that the site permits is told, as the other is told already.
#[test]
fn each_unclosed_element_is_judged_by_its_own_name() {
    let only = |name: &str| {
        let element = (ElementName::parse(name).unwrap(), [].into());
        PermittedHtml::built_in()
            .with([].into(), [element].into())
            .unwrap()
    };
    for (name, other) in [("iframe", "textarea"), ("textarea", "iframe")] {
        let body = format!("<{name}>a");
        assert_eq!(refused(&body, &only(name)), [(Refused::Unfinished, 1, 1)]);
        let element = Refused::Element(Some(name));
        assert_eq!(refused(&body, &only(other)), [(element, 1, 1)]);
    }
}

/// A tag with too many attributes makes the whole body too much, and is not looked at.
#[test]
fn a_tag_with_as_many_attributes_as_may_be_is_looked_at() {
    let built_in = PermittedHtml::built_in();
    let of = |count: usize| {
        let body = format!("<b onclick=x{}>a</b>", " title=x".repeat(count - 1));
        refused(&body, &built_in).len()
    };
    assert_eq!([99, 100, 101].map(of), [1, 1, 0]);
}

/// What follows `<plaintext>` is told at its own place.
#[test]
fn an_element_after_plain_text_is_told_at_its_place() {
    let found = refused(
        "<div><plaintext><button>a</button></div>",
        &PermittedHtml::built_in(),
    );
    assert_eq!(found, [(Refused::Element(Some("button")), 1, 17)]);
}

/// A piece of HTML that can hide what follows it, or a tag with 101 attributes.
fn dangerous() -> impl Strategy<Value = String> {
    let crowded = (0..101)
        .map(|n| format!(" a{n}"))
        .collect::<Vec<_>>()
        .concat();
    let pieces = [
        "<!--",
        "-->",
        "--!>",
        "<!-->",
        "<!--->",
        "--",
        "-",
        "!",
        ">",
        "<",
        "</",
        "/",
        "\"",
        "'",
        "=",
        " ",
        "a",
        "<!a",
        "<?a",
        "</\"",
        "</ ",
        "<![CDATA[",
        "]]>",
        "<script>",
        "<script",
        "</script>",
        "</script ",
        "</scripts>",
        "<SCRIPT ",
        "</SCRIPT/>",
        "<style>",
        "</style>",
        "</stylesheet>",
        "</style",
        "<title>",
        "</title>",
        "</title\"",
        "<textarea>",
        "</textarea>",
        "<xmp>",
        "</xmp>",
        "<noscript>",
        "</noscript>",
        "<b title=\"",
        "<b title='",
        "<b a",
        "<b/",
        "</b",
        "<plaintext>",
        "<é",
        "é",
    ];
    prop_oneof![
        4 => prop::sample::select(pieces.to_vec()).prop_map(str::to_owned),
        1 => Just(format!("<b{crowded}>")),
        1 => Just(format!("</b{crowded}>")),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    /// The first look at HTML finds a tag with too many attributes exactly when the tokenizer reads one
    /// (specs/089-page-feed-repairs research R8).
    #[test]
    fn a_crowded_tag_is_found_exactly_when_there_is_one(parts in prop::collection::vec(dangerous(), 1..12)) {
        let body = format!("<div>{}", parts.concat());
        let report = Markdown.inspect(&body, MarkupRules::html(&PermittedHtml::built_in()));
        let crowded = most_attributes(&body) > 100;
        prop_assert_eq!(report.excess == Some(Excess::Attributes), crowded, "{}", body);
    }
}
