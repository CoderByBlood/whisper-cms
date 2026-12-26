//! The limits that keep rendering in step with the size of a body (FR-015, research R3).

use adapter_markup::Markdown;
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupRules};
use domain::html::PermittedHtml;
use proptest::prelude::*;

use crate::reader::{Piece, pieces, repeats};

/// The limit `body` is over, which rendering and checking agree on.
fn excess(body: &str) -> Option<Excess> {
    let permitted = PermittedHtml::built_in();
    let found = Markdown.inspect(body, MarkupRules::html(&permitted)).excess;
    let rendered = Markdown.render(body, MarkupRules::html(&permitted), |_: &str, _| {
        LinkAnswer::Nowhere
    });
    assert_eq!(rendered.err(), found);
    found
}

#[test]
fn at_most_100_elements_inside_each_other() {
    let quotes = |count: usize| format!("{}x", "> ".repeat(count));
    // The innermost quote holds a paragraph.
    assert_eq!(excess(&quotes(99)), None);
    assert_eq!(excess(&quotes(100)), Some(Excess::Nesting));
    let html = |count: usize| "<div>".repeat(count);
    assert_eq!(excess(&html(100)), None);
    assert_eq!(excess(&html(101)), Some(Excess::Nesting));
    // Elements that are moved out of a table, and templates, count where they end up.
    let table = |count: usize| format!("{}<table><em>x</em></table>", html(count));
    assert_eq!(excess(&table(99)), None);
    assert_eq!(excess(&table(100)), Some(Excess::Nesting));
    assert_eq!(
        excess(&format!("<template>{}</template>", html(101))),
        Some(Excess::Nesting)
    );
}

#[test]
fn at_most_100_attributes_on_a_tag() {
    let tag = |before: &str, count: usize| {
        let attributes = (0..count)
            .map(|n| format!(" a{n}"))
            .collect::<Vec<_>>()
            .concat();
        format!("{before}<b{attributes}>x</b>")
    };
    for before in ["", "text ", "> <p>", "<p>a</p>\n"] {
        assert_eq!(excess(&tag(before, 100)), None);
        assert_eq!(excess(&tag(before, 101)), Some(Excess::Attributes));
    }
    // In text of Markdown it is not a tag.
    assert_eq!(excess(&tag("    ", 101)), None);
}

/// `open` elements left open in a paragraph of HTML, each with a title of `length` bytes and more,
/// and `count` paragraphs right after it.
fn left_open(open: usize, count: usize, length: usize) -> String {
    let title = "t".repeat(length);
    let elements = (0..open)
        .map(|n| format!("<b title=\"{title}{n}\">"))
        .collect::<Vec<_>>()
        .concat();
    format!("<p>{elements}{}", "<p>x".repeat(count))
}

#[test]
fn formatting_left_open_is_repeated_up_to_a_limit() {
    // Each paragraph opens the element again: 1 MiB more, and four times the size, are allowed.
    assert_eq!(excess(&left_open(1, 1000, 1000)), None);
    assert_eq!(excess(&left_open(1, 1100, 1000)), Some(Excess::Formatting));
    assert_eq!(excess(&left_open(10, 100, 1000)), None);
    assert_eq!(excess(&left_open(10, 120, 1000)), Some(Excess::Formatting));
    // Each repeated address may become longer.
    let link = |count: usize| format!("<p><a href=\"/x\">{}", "<p>x".repeat(count));
    assert_eq!(excess(&link(500)), None);
    assert_eq!(excess(&link(530)), Some(Excess::Formatting));
    // Formatting that is closed is not repeated.
    let closed = format!("<b title=\"{}\">x</b>\n\n", "t".repeat(1000));
    assert_eq!(excess(&closed.repeat(1500)), None);
}

/// The limit `body` is over, as checking finds it: in a debug build, rendering a body just below
/// the limit on text takes many seconds. The timing tests render them.
fn reported(body: &str) -> Option<Excess> {
    Markdown
        .inspect(body, MarkupRules::html(&PermittedHtml::built_in()))
        .excess
}

#[test]
fn dense_text_is_refused_by_its_length_times_its_ampersands() {
    // A run of n `&` has n bytes and n searches, and 4 × 10⁹ are allowed: 63,245².
    assert_eq!(reported(&"&".repeat(63_245)), None);
    assert_eq!(reported(&"&".repeat(63_250)), Some(Excess::Text));
    let spaces = "\u{a0}".repeat(44_700);
    assert_eq!(reported(&format!("x{spaces}x")), None);
    assert_eq!(reported(&format!("x{spaces}{spaces}x")), Some(Excess::Text));
    // Runs that a tag separates are counted each by itself, and added up.
    let run = format!("{}<br>", "&".repeat(20_000));
    assert_eq!(reported(&run.repeat(9)), None);
    assert_eq!(reported(&run.repeat(11)), Some(Excess::Text));
    let over = Markdown.render(
        &run.repeat(11),
        MarkupRules::html(&PermittedHtml::built_in()),
        |_: &str, _| LinkAnswer::Nowhere,
    );
    assert_eq!(over.err(), Some(Excess::Text));
    // Values of attributes count as text does.
    let title = |count: usize| format!("<b title=\"{}\">x</b>", "&".repeat(count));
    assert_eq!(reported(&title(63_245)), None);
    assert_eq!(reported(&title(63_250)), Some(Excess::Text));
}

/// A body that is taken in only becomes smaller by what is taken out of it.
#[test]
fn taking_something_out_passes_no_limit() {
    let repeated = |part: &str, count: usize| format!("<p>{}", part.repeat(count));
    // Without its stray entries, this is as deep as it is long.
    assert_eq!(excess(&repeated("<li><div>", 40)), None);
    assert_eq!(excess(&repeated("<li><div>", 200)), None);
    let permitted = PermittedHtml::built_in();
    let html = Markdown
        .render(
            &repeated("<li><div>", 200),
            MarkupRules::html(&permitted),
            |_: &str, _| LinkAnswer::Nowhere,
        )
        .unwrap_or_default()
        .content
        .html;
    assert!(!html.contains(&"<div>".repeat(3)), "{html}");
    // Without what separates them, these are one run of text.
    for part in [
        "&<x></x>",
        "&<a href=\"x\"></a>",
        "&<li></li>",
        "&<img src=x>",
    ] {
        let dense = repeated(&part.repeat(100), 900);
        assert_eq!(reported(&dense), Some(Excess::Text), "{part}");
    }
    assert_eq!(reported(&repeated(&"&<b></b>".repeat(100), 900)), None);
    let list = format!("<ul>{}</ul>", "<li>&</li>".repeat(90_000));
    assert_eq!(reported(&list), None);
}

#[test]
fn an_attribute_written_again_counts_again() {
    let tag = |count: usize| format!("<b{}>x</b>", " title=x".repeat(count));
    assert_eq!(excess(&tag(100)), None);
    assert_eq!(excess(&tag(101)), Some(Excess::Attributes));
}

proptest! {
    /// Attributes are counted as a browser does: however strangely some are written, one over the
    /// limit is refused and the limit itself is not. This once forgot names written twice, such as
    /// the `=` of `n= n='x' n= n='x'`.
    #[test]
    fn attributes_are_counted_as_a_browser_does(
        parts in prop::collection::vec(prop::sample::select(vec![
            " N", "\nN=x", " N=\"x>y z\"", " N = 'x\"y'", "/", " ", " N=/", "\"N", " =N", "N=",
            "\t", "'N", " N==", " N=x\"y", "<N",
        ]), 0..12),
    ) {
        let soup: String = parts
            .iter()
            .enumerate()
            .map(|(n, part)| part.replace('N', &format!("n{n}")))
            .collect();
        let tag = |count: usize| {
            let more = (0..count).map(|n| format!(" z{n}")).collect::<Vec<_>>().concat();
            format!("<div{more} / {soup}>")
        };
        let Some(Piece::Open(_, attributes)) = pieces(&tag(0)).into_iter().next() else {
            return Ok(());
        };
        // One that repeats a name is work to read too, though a browser leaves it out.
        let free = 100 - attributes.len() - repeats(&tag(0));
        prop_assert_eq!(excess(&tag(free)), None);
        prop_assert_eq!(excess(&tag(free + 1)), Some(Excess::Attributes));
    }
}
