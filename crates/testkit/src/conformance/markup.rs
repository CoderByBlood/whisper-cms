//! The conformance suite of the `ContentMarkup` port.

use std::collections::BTreeSet;

use application::configuration::Position;
use application::markup::{
    ContentMarkup, Excess, FoundLink, LinkAnswer, MarkupRules, Refused, RefusedHtml, Source,
};
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::html::{AddressUse, KeptUse, PermittedHtml, RenderedContent};

use super::verdict;
use crate::components::of_plugins;

/// A body with one of everything, in the Markdown that [`crate::fakes::FakeMarkup`] reads too.
const BODY: &str = "# Same\n\nText & more\n\n[about](about.md)\n\n![soup](soup.jpg)\n\n\
    <b onclick=\"x\">bold</b>\n\n<button>press</button>\n\n### Same\n";

/// A body that nothing is reported about.
const CLEAN: &str = "<kbd title=\"key\">K</kbd>\n";

/// `body` rendered with the built-in list, each address answered by `answer`; nothing when it is
/// refused.
fn rendered_with(
    markup: &impl ContentMarkup,
    body: &str,
    answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
) -> RenderedContent {
    markup
        .render(body, MarkupRules::html(&PermittedHtml::built_in()), answer)
        .unwrap_or_default()
        .content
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

/// A body with components: one within another, one with a value that looks like HTML, one with a mistake, one of a
/// plugin that is not there, and two patterns.
const USES: &str = "# Same\n\n<acme-shop-notice kind=\"warning\">\n\nWithin\n\n\
    <acme-shop-facts time=\"5\" />\n\n</acme-shop-notice>\n\n\
    <acme-shop-picture file=\"soup.jpg\" alt=\"&lt;b&gt;\" />\n\n\
    <acme-shop-notice kind=\"odd\">\n\nStays\n\n</acme-shop-notice>\n\n\
    <other-shop-notice>\n\nToo\n\n</other-shop-notice>\n\n\
    <use-pattern name=\"same\" />\n\n<use-pattern name=\"gone\" />\n\n\
    <use-pattern name=\"loop\" />\n\n</acme-shop-notice>\n";

/// The pattern `same`, two that show each other, and what is asked for.
struct Patterns(Vec<String>);

impl Source for &mut Patterns {
    fn address(&mut self, from: Option<&PatternName>, to: &str, used: AddressUse) -> LinkAnswer {
        let from = from.map_or_else(String::new, |name| format!("{name}: "));
        self.0.push(from + to);
        if to.starts_with("hidden") {
            return LinkAnswer::Nowhere;
        }
        leads(to, used)
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        let body = match name.as_str() {
            "same" => "# Same\n\n[about](about.md)\n",
            "loop" => "Around\n\n<use-pattern name=\"again\" />\n",
            "again" => "Again\n\n<use-pattern name=\"loop\" />\n",
            "within" => {
                "Within\n\n<acme-shop-notice>\n\n<use-pattern name=\"within\" />\n\n</acme-shop-notice>\n"
            }
            "wrong" => {
                "Wrong\n\n<acme-shop-notice kind=\"odd\">\n\n<use-pattern name=\"wrong\" />\n\n</acme-shop-notice>\n"
            }
            _ => return None,
        };
        Some(body.to_owned())
    }
}

/// Bodies with a use at a limit of the fake or of Markdown, what each must have, and what it must not.
const CASES: [(&str, &[&str], &[&str]); 7] = [
    // One in another of its own kind, and one without anything in it.
    (
        "<acme-shop-notice>\n\n<acme-shop-notice kind=\"warning\">\n\nIn\n\n</acme-shop-notice>\n\n</acme-shop-notice>\n",
        &["Note", "Warning", "In"],
        &["acme"],
    ),
    ("<acme-shop-notice/>\n", &["Note"], &["acme"]),
    // One without its end leaves everything after it.
    (
        "<acme-shop-notice>\n\nLoose\n",
        &["Loose"],
        &["acme", "Note"],
    ),
    // An address that leads nowhere now is as one that is not given.
    (
        "<acme-shop-picture file=\"hidden.jpg\" alt=\"Soup\" />\n",
        &["<figure>"],
        &["hidden", "src"],
    ),
    // A pattern that shows itself from within a component, whether that is shown or not.
    (
        "<use-pattern name=\"within\" />\n\nEnd\n",
        &["End"],
        &["Within", "Note"],
    ),
    (
        "<use-pattern name=\"wrong\" />\n\nEnd\n",
        &["End"],
        &["Wrong"],
    ),
    // The end of a pattern belongs to its beginning, whatever that names.
    (
        "<use-pattern name=\"same\">\n\n</use-pattern>\n",
        &["Same", "about"],
        &["use-pattern"],
    ),
];

/// Whether each of [`CASES`] has what it must, and nothing that it must not.
fn cases_hold(markup: &impl ContentMarkup, rules: MarkupRules<'_>) -> bool {
    CASES.iter().all(|(body, has, lacks)| {
        let rendered = markup.render(body, rules, &mut Patterns(Vec::new()));
        let html = rendered.unwrap_or_default().content.html;
        has.iter().all(|part| html.contains(part)) && !lacks.iter().any(|part| html.contains(part))
    })
}

/// Checks the promises on components and patterns (specs/036-content-components contracts/library-api.md).
fn uses(markup: &impl ContentMarkup) -> Vec<(bool, &'static str)> {
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let components = of_plugins(&["acme/shop"]);
    let rules = MarkupRules {
        html: &html,
        components: Some((&components, &zone)),
    };
    let show = |body: &str| {
        let mut source = Patterns(Vec::new());
        let rendered = markup.render(body, rules, &mut source);
        (rendered.unwrap_or_default(), source.0)
    };
    let (rendered, asked) = show(USES);
    let content = &rendered.content;
    let shown = |kept: &KeptUse| content.html.get(kept.whole.clone()).unwrap_or_default();
    let inside = |kept: &KeptUse| content.html.get(kept.inside.clone()?);
    let kept: Vec<_> = content.uses.iter().map(|kept| kept.tag.as_str()).collect();
    let [notice, facts, picture] = content.uses.as_slice() else {
        return vec![(false, "each component that is shown must be told, in order")];
    };
    let wrong = { rendered.problems.iter() }.map(|one| (one.used.to_string(), one.position.line));
    let wrong: Vec<_> = wrong.collect();
    let found = markup.inspect(USES, rules).uses.into_iter();
    let lines: Vec<_> = { found.map(|one| (one.used.to_string(), one.position.line)) }.collect();
    let has = |tag: &str, line: u32| (tag.to_owned(), line);
    vec![
        (
            cases_hold(markup, rules),
            "components and patterns in each other must be shown, but for what shows itself",
        ),
        (
            show(BODY).0.content == rendered_plain(markup),
            "a body without components must give what it gives where they are not for",
        ),
        (
            show(USES) == (rendered.clone(), asked.clone()),
            "the same components must give the same result",
        ),
        (
            kept == ["acme-shop-notice", "acme-shop-facts", "acme-shop-picture"]
                && content.is_whole()
                && shown(notice).contains("<strong>Warning</strong>")
                && inside(notice).is_some_and(|inside| {
                    inside.contains("Within") && inside.contains(shown(facts))
                })
                && shown(facts).contains("Time: 5")
                && inside(facts).is_none(),
            "each component must be shown at its place, which the result tells",
        ),
        (
            shown(picture).contains("alt=\"&lt;b")
                && !content.html.contains("<b>")
                && shown(picture).contains("src=\"/soup.jpg\""),
            "a value must stay text, and one that is an address must lead where it is answered to",
        ),
        (
            wrong
                == [
                    has("<acme-shop-notice>", 13),
                    has("<use-pattern>", 27),
                    has("<use-pattern>", 29),
                    has("<acme-shop-notice>", 31),
                ]
                && !content.html.contains("Again")
                && content.html.contains("Stays")
                && content.html.contains("Too")
                && !content.html.contains("other-shop"),
            "a mistake must be told at its place and leave what is inside, and a missing component no sign",
        ),
        (
            asked == ["soup.jpg", "same: about.md"]
                && content.html.contains("<a href=\"/about.md\">about</a>"),
            "a pattern must be shown at its place, its addresses asked for as its own",
        ),
        (
            content.outline.len() == 2 && is_unique(content),
            "identifiers must be unique with those of patterns",
        ),
        (
            lines
                == [
                    has("<acme-shop-notice>", 3),
                    has("<acme-shop-facts>", 7),
                    has("<acme-shop-picture>", 11),
                    has("<acme-shop-notice>", 13),
                    has("<other-shop-notice>", 19),
                    has("<use-pattern>", 25),
                    has("<use-pattern>", 27),
                    has("<use-pattern>", 29),
                    has("<acme-shop-notice>", 31),
                ],
            "every use must be found, in order, at its place",
        ),
        (
            { markup.inspect(USES, MarkupRules::html(&html)) }
                .uses
                .is_empty()
                && !rendered_with(markup, USES, leads).html.contains("Warning"),
            "where components are not for, nothing may be one",
        ),
    ]
}

/// Whether each heading of `content` has an identifier that nothing else has.
fn is_unique(content: &RenderedContent) -> bool {
    let anchors = content.outline.iter().map(|heading| &heading.anchor);
    let mut written = anchors.map(|anchor| format!(" id=\"{anchor}\""));
    written.all(|id| content.html.matches(&id).count() == 1)
}

/// The usual body, where components are not for.
fn rendered_plain(markup: &impl ContentMarkup) -> RenderedContent {
    rendered_with(markup, BODY, leads)
}

/// Checks through the port only the nine rules of specs/016-content-rendering
/// contracts/library-api.md, in their order, and those on components.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(markup: &impl ContentMarkup) -> Result<(), String> {
    let permitted = PermittedHtml::built_in();
    let report = markup.inspect(BODY, MarkupRules::html(&permitted));
    let mut asked = Vec::new();
    let result = rendered_with(markup, BODY, |written, used| {
        asked.push((written.to_owned(), used));
        leads(written, used)
    });
    let html = result.html.as_str();
    let nowhere = rendered_with(markup, BODY, |_, _| LinkAnswer::Nowhere).html;
    let deep = format!("{}deep\n", "> ".repeat(101));
    let deep_excess = markup.inspect(&deep, MarkupRules::html(&permitted)).excess;
    let deep_render = markup.render(&deep, MarkupRules::html(&permitted), leads);
    let anchors: BTreeSet<&str> = result.outline.iter().map(|h| h.anchor.as_str()).collect();
    let outline: Vec<(u8, &str)> = result
        .outline
        .iter()
        .map(|heading| (heading.level, heading.text.as_str()))
        .collect();
    let clean = markup.inspect(CLEAN, MarkupRules::html(&permitted));
    let empty = markup.inspect("", MarkupRules::html(&permitted));
    verdict(
        "ContentMarkup",
        [
            (
                markup.inspect(BODY, MarkupRules::html(&permitted)) == report
                    && rendered_with(markup, BODY, leads) == result,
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
                    && rendered_with(markup, html, leads) == result,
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
                    && rendered_with(markup, CLEAN, leads)
                        .html
                        .contains("<kbd title=\"key\">K</kbd>"),
                "what is not reported must be kept",
            ),
            (
                empty == application::markup::MarkupReport::default()
                    && rendered_with(markup, "", leads) == RenderedContent::default(),
                "an empty body must give an empty result",
            ),
        ]
        .into_iter()
        .chain(uses(markup)),
    )
}
