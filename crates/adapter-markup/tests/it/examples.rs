//! The published examples of `CommonMark` and GitHub Flavored Markdown (SC-001).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_markup::Markdown;
use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
use domain::configuration::TimeZoneName;
use domain::html::{AddressUse, PermittedHtml};
use serde::Deserialize;
use testkit::components::of_plugins;

use crate::reader::{Piece, pieces};

/// The published examples: those of `CommonMark`, and those of GitHub's additions.
pub const EXAMPLES: [&str; 2] = [
    include_str!("../data/commonmark-0.31.2.json"),
    include_str!("../data/gfm-0.29-extensions.json"),
];

#[derive(Deserialize)]
pub struct Example {
    #[serde(rename = "example")]
    pub number: u32,
    pub markdown: String,
    html: String,
}

/// The pieces of `html` without what finishing adds to every example: the anchors of headings, and
/// the `/` that [`below_the_site`] puts before a relative address.
fn comparable(html: &str) -> Vec<Piece> {
    pieces(html.trim_end())
        .into_iter()
        .map(|piece| match piece {
            Piece::Open(name, attributes) => {
                let heading = name.len() == 2 && name.starts_with('h');
                let attributes = attributes
                    .into_iter()
                    .filter(|(attribute, _)| !(heading && attribute == "id"))
                    .map(|(attribute, value)| match attribute.as_str() {
                        "href" | "src" => {
                            let value = value.strip_prefix('/').unwrap_or(&value).to_owned();
                            (attribute, value)
                        }
                        _ => (attribute, value),
                    })
                    .collect();
                Piece::Open(name, attributes)
            }
            piece => piece,
        })
        .collect()
}

/// Answers a relative address as one on the site, as the examples' addresses name no file.
pub fn below_the_site(written: &str, used: AddressUse) -> LinkAnswer {
    let scheme = written.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    LinkAnswer::Leads(if used.accepts(written) || scheme {
        written.to_owned()
    } else {
        format!("/{written}")
    })
}

/// The numbers of the examples in `file` whose HTML differs from the published one.
fn differing(file: &str) -> Vec<u32> {
    let examples: Vec<Example> = serde_json::from_str(file).unwrap();
    examples
        .iter()
        .filter(|example| {
            let content = Markdown.render(
                &example.markdown,
                MarkupRules::html(&PermittedHtml::built_in()),
                below_the_site,
            );
            comparable(&content.unwrap().content.html) != comparable(&example.html)
        })
        .map(|example| example.number)
        .collect()
}

/// The numbers in `reasons`, in order.
fn listed(reasons: &[(&str, &[u32])]) -> Vec<u32> {
    let mut numbers: Vec<u32> = reasons
        .iter()
        .flat_map(|(_, numbers)| numbers.iter().copied())
        .collect();
    numbers.sort_unstable();
    numbers
}

#[test]
fn every_commonmark_example_gives_the_published_html_or_is_listed() {
    let differences: &[(&str, &[u32])] = &[
        (
            "bare addresses are links, as GitHub has them",
            &[602, 608, 611, 612],
        ),
        (
            "an address with a scheme that content may not use",
            &[596, 598, 599, 601],
        ),
        (
            "an element that is not permitted is removed",
            &[163, 201, 491, 524, 536, 617],
        ),
        (
            "an attribute that is not permitted is removed",
            &[152, 153, 154, 164, 169],
        ),
        (
            "scripts, styles, and form fields are removed with their content",
            &[170, 171, 172, 173, 176, 178],
        ),
        (
            "comments and declarations are removed",
            &[
                177, 179, 180, 181, 182, 183, 308, 309, 625, 626, 627, 628, 629,
            ],
        ),
        (
            "an element that is left open is closed",
            &[
                21, 31, 150, 155, 174, 175, 184, 187, 344, 476, 477, 494, 613, 614, 615, 616, 630,
                631, 642, 643,
            ],
        ),
        (
            "an end tag without a start tag is removed",
            &[151, 165, 623],
        ),
        (
            "a table is read as a browser reads it",
            &[148, 149, 160, 190, 191],
        ),
    ];
    assert_eq!(differing(EXAMPLES[0]), listed(differences));
}

#[test]
fn every_github_example_gives_the_published_html_or_is_listed() {
    let differences: &[(&str, &[u32])] = &[
        ("an address with a scheme that content may not use", &[628]),
        (
            "HTML that is not permitted is removed, not shown as text",
            &[652],
        ),
    ];
    assert_eq!(differing(EXAMPLES[1]), listed(differences));
}

#[test]
fn every_example_gives_the_same_bytes_on_a_site_with_components() {
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let components = of_plugins(&["acme/shop"]);
    let with = MarkupRules {
        html: &html,
        components: Some((&components, &zone)),
    };
    for example in EXAMPLES.iter().flat_map(|file| {
        let examples: Vec<Example> = serde_json::from_str(file).unwrap();
        examples
    }) {
        let shown = |rules| Markdown.render(&example.markdown, rules, below_the_site);
        assert_eq!(
            shown(with),
            shown(MarkupRules::html(&html)),
            "{}",
            example.number
        );
        let found = |rules| Markdown.inspect(&example.markdown, rules);
        assert_eq!(
            found(with),
            found(MarkupRules::html(&html)),
            "{}",
            example.number
        );
    }
}
