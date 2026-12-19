//! The conformance suite of the `ContentMarkup` port.

use std::collections::BTreeSet;

use application::configuration::Position;
use application::markup::{ContentMarkup, Excess, FoundLink, LinkAnswer, Refused, RefusedHtml};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};

use super::verdict;

/// A body with one of everything, in the Markdown that [`crate::fakes::FakeMarkup`] reads too.
const BODY: &str = "# Same\n\nText & more\n\n[about](about.md)\n\n![soup](soup.jpg)\n\n\
    <b onclick=\"x\">bold</b>\n\n<button>press</button>\n\n### Same\n";

/// A body that nothing is reported about.
const CLEAN: &str = "<kbd title=\"key\">K</kbd>\n";

/// `body` rendered with the built-in list, each address answered by `answer`; nothing when it is
/// refused.
fn rendered(
    markup: &impl ContentMarkup,
    body: &str,
    answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
) -> RenderedContent {
    markup
        .render(body, &PermittedHtml::built_in(), answer)
        .unwrap_or_default()
}

/// Answers every address with itself, below `/` when it is a relative path.
fn leads(written: &str, _: AddressUse) -> LinkAnswer {
    LinkAnswer::Leads(if written.starts_with('/') {
        written.to_owned()
    } else {
        format!("/{written}")
    })
}

/// An address found at the start of `line`.
fn found(written: &str, used: AddressUse, line: u32) -> FoundLink {
    FoundLink {
        written: written.to_owned(),
        used,
        position: Position::new(line, 1),
    }
}

/// Something refused at the start of `line`.
fn refused(what: Refused, line: u32) -> RefusedHtml {
    RefusedHtml {
        what,
        position: Position::new(line, 1),
    }
}

/// Checks through the port only the nine rules of specs/016-content-rendering
/// contracts/library-api.md, in their order.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(markup: &impl ContentMarkup) -> Result<(), String> {
    let permitted = PermittedHtml::built_in();
    let report = markup.inspect(BODY, &permitted);
    let mut asked = Vec::new();
    let result = rendered(markup, BODY, |written, used| {
        asked.push((written.to_owned(), used));
        leads(written, used)
    });
    let html = result.html.as_str();
    let nowhere = rendered(markup, BODY, |_, _| LinkAnswer::Nowhere).html;
    let deep = format!("{}deep\n", "> ".repeat(101));
    let deep_excess = markup.inspect(&deep, &permitted).excess;
    let deep_render = markup.render(&deep, &permitted, leads);
    let anchors: BTreeSet<&str> = result.outline.iter().map(|h| h.anchor.as_str()).collect();
    let outline: Vec<(u8, &str)> = result
        .outline
        .iter()
        .map(|heading| (heading.level, heading.text.as_str()))
        .collect();
    let clean = markup.inspect(CLEAN, &permitted);
    let empty = markup.inspect("", &permitted);
    verdict(
        "ContentMarkup",
        [
            (
                markup.inspect(BODY, &permitted) == report
                    && rendered(markup, BODY, leads) == result,
                "the same arguments must give the same result",
            ),
            (
                report.links
                    == [
                        found("about.md", AddressUse::Link, 5),
                        found("soup.jpg", AddressUse::Load, 7),
                    ]
                    && report.refused
                        == [
                            refused(Refused::Attribute(Some("onclick")), 9),
                            refused(Refused::Element(Some("button")), 11),
                        ],
                "every address and everything not permitted must be found, in order, at its place",
            ),
            (
                asked
                    == [
                        ("about.md".to_owned(), AddressUse::Link),
                        ("soup.jpg".to_owned(), AddressUse::Load),
                    ],
                "each address must be asked for once, in order",
            ),
            (
                html.contains("<a href=\"/about.md\">about</a>")
                    && html.contains("src=\"/soup.jpg\"")
                    && nowhere.contains("about")
                    && nowhere.contains("soup")
                    && !nowhere.contains("<a")
                    && !nowhere.contains("<img"),
                "an address must lead where it is answered to, and nowhere leave the text alone",
            ),
            (
                html.contains("<b>bold</b>")
                    && html.contains("Text &amp; more")
                    && !html.contains("<button")
                    && rendered(markup, html, leads) == result,
                "only permitted HTML may be left, and rendering it again must change nothing",
            ),
            (
                outline == [(1, "Same"), (3, "Same")]
                    && anchors.len() == 2
                    && anchors
                        .iter()
                        .all(|anchor| html.matches(&format!(" id=\"{anchor}\"")).count() == 1),
                "every heading must have an identifier of its own, and be in the outline",
            ),
            (
                deep_excess == Some(Excess::Nesting)
                    && deep_render == Err(Excess::Nesting)
                    && report.excess.is_none(),
                "a body over a limit must be refused as it is reported",
            ),
            (
                clean.links.is_empty()
                    && clean.refused.is_empty()
                    && rendered(markup, CLEAN, leads)
                        .html
                        .contains("<kbd title=\"key\">K</kbd>"),
                "what is not reported must be kept",
            ),
            (
                empty == application::markup::MarkupReport::default()
                    && rendered(markup, "", leads) == RenderedContent::default(),
                "an empty body must give an empty result",
            ),
        ],
    )
}
