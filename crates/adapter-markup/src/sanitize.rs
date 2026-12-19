//! The last step, and the only authority on what is permitted (specs/016-content-rendering
//! research R2, R8).

use std::collections::{HashMap, HashSet};

use ammonia::{Builder, UrlRelative};
use domain::html::{AddressUse, OutlineEntry, PermittedHtml};

use crate::finish::{NOWHERE, candidates, tidy};
use crate::tags::{Token, read, write};

/// The elements removed with their content, which is not text for a reader.
const WITHOUT_CONTENT: [&str; 9] = [
    "iframe", "noembed", "noframes", "noscript", "script", "style", "textarea", "title", "xmp",
];

/// Whether `value`, in `attribute` of `element`, may stay: it is permitted, and any address in it
/// is one its use accepts.
fn stays(permitted: &PermittedHtml, element: &str, attribute: &str, value: &str) -> bool {
    permitted.permits_attribute(element, attribute, value)
        && PermittedHtml::address_use(attribute).is_none_or(|used: AddressUse| {
            if attribute == "srcset" {
                candidates(value)
                    .into_iter()
                    .all(|(address, _)| used.accepts(address))
            } else {
                used.accepts(value)
            }
        })
}

/// The most times the HTML is tidied and sanitized.
const MOST_PASSES: usize = 8;

/// The [`resolve`](crate::finish::resolve)d `tokens` with only what `permitted` permits, well
/// formed on its own, and their outline.
///
/// A browser moves elements that are in the wrong place, and reads the result in yet another way.
/// So the sanitizer reads its own result until it no longer changes.
pub(crate) fn sanitize(tokens: &[Token], permitted: &PermittedHtml) -> (String, Vec<OutlineEntry>) {
    let sanitizer = sanitizer(permitted);
    let clean = |tokens: &[Token]| sanitizer.clean(&write(tokens)).to_string();
    let mut html = clean(tokens);
    let mut passes = 1;
    loop {
        let (tokens, outline) = tidy(read(&html));
        let next = clean(&tokens);
        passes += 1;
        if next == html || passes >= MOST_PASSES {
            return (next, outline);
        }
        html = next;
    }
}

/// The sanitizer for `permitted`.
fn sanitizer(permitted: &PermittedHtml) -> Builder<'_> {
    let attributes: HashMap<&str, HashSet<&str>> = permitted
        .elements()
        .map(|element| {
            let marker = (element == "a").then_some(NOWHERE);
            (
                element,
                permitted.attributes(element).chain(marker).collect(),
            )
        })
        .collect();
    let judge = permitted.clone();
    let mut builder = Builder::empty();
    builder
        .tags(permitted.elements().collect())
        .clean_content_tags(
            WITHOUT_CONTENT
                .into_iter()
                .filter(|element| !permitted.permits(element))
                .collect(),
        )
        .tag_attributes(attributes)
        .tag_attribute_values(HashMap::new())
        .generic_attributes(HashSet::new())
        .url_schemes(HashSet::from(["https", "http", "mailto", "tel"]))
        .url_relative(UrlRelative::PassThrough)
        .link_rel(None)
        .strip_comments(true)
        .filter_style_properties(PermittedHtml::style_properties().collect())
        .attribute_filter(move |element, attribute, value| {
            (attribute == NOWHERE || stays(&judge, element, attribute, value)).then(|| value.into())
        });
    if !permitted.permits_attribute("input", "type", "text") {
        builder
            .set_tag_attribute_value("input", "type", "checkbox")
            .set_tag_attribute_value("input", "disabled", "");
    }
    builder
}
