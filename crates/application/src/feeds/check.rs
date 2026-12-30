//! Whether what a theme made may be sent as a feed (specs/031-feeds research R11).

use domain::feed::Identity;
use domain::html::PermittedHtml;
use domain::template::Value;

use super::{CheckedFeed, FeedFault, FeedMarkup, FeedRules, Given, Handed};

/// The feed `text` that a theme made of what it was `handed`, of the items with the identities `looked_up`
/// that it found itself, and of the texts in `values`.
/// Also gives what it was compared with.
///
/// # Errors
///
/// The [`FeedFault`] of the rule that it breaks.
pub(crate) fn checked<'a>(
    markup: &impl FeedMarkup,
    text: String,
    handed: &Handed,
    (looked_up, values): (&[Identity], impl Iterator<Item = &'a Value>),
    permitted: &PermittedHtml,
) -> Result<(CheckedFeed, Given), FeedFault> {
    let mut given = Given::new(handed.identity.clone());
    for identity in handed.entries.iter().chain(looked_up) {
        given.give_entry(identity.clone());
    }
    values.for_each(|value| give_texts(value, &mut given));
    let rules = FeedRules {
        format: handed.format,
        given: &given,
        permitted,
    };
    let checked = markup.check(text, &rules)?;
    Ok((checked, given))
}

/// Notes every HTML in `value`, which is always cleaned and has whole addresses in a feed.
pub(super) fn give_texts(value: &Value, given: &mut Given) {
    match value {
        Value::Html(html) => given.give_text(&html.shared()),
        Value::List(items) => items.iter().for_each(|one| give_texts(one, given)),
        Value::Fields(fields) => fields.values().for_each(|one| give_texts(one, given)),
        _ => {}
    }
}
