//! From an address of a feed to the feed (specs/031-feeds contracts/library-api.md).

use domain::feed::{FeedLimits, xml_length};
use domain::template::Value;

use crate::extensions::{ExtensionStates, RequestFacts, Sandbox};
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::places::{CostlyPlaces, Place, Places};
use crate::proposals::InsertionMarkup;
use crate::serving::{AnswerError, RenderedItems, SiteView};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::{self, Shown, Suggested, Themes, Wanted};

/// Why there is no feed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FeedError {
    /// Too many others were asked for.
    #[error("too many feeds and searches are asked for")]
    Busy,
    /// The site cannot be read.
    #[error(transparent)]
    Unread(#[from] AnswerError),
}

/// The feed that `wanted` names, for a reader who asked for it with `asked`: that of the active theme, or
/// the built-in one, which there is none of at an address of the theme's own. It holds one of the places of
/// searches while it is made, and waits at most a second for it. Blocks.
///
/// Runs in the span `whisper.theme.answer`, as pages do.
///
/// # Errors
///
/// [`FeedError`].
pub fn make<S, T, E, I, K, P, M, Q>(
    themes: &Themes<S, T, E>,
    site: &SiteView<'_, I, K, P, M, Q>,
    wanted: &Wanted<'_>,
    asked: &RequestFacts,
) -> Result<Shown, FeedError>
where
    Q: Places,
    S: Sandbox,
    T: ExtensionStates,
    E: TemplateEngine,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup + InsertionMarkup,
    M: Metrics,
{
    let place = site.turn.take(CostlyPlaces::PATIENCE);
    let place = place.ok_or(FeedError::Busy)?;
    let turn = place.as_ref().map_or(site.turn, Place::turn);
    let site = SiteView { turn, ..*site };
    themes::answer(themes, &site, wanted, asked, Suggested::default()).map_err(FeedError::from)
}

/// The most bytes that the built-in templates write for an entry besides its values.
const MARKUP: usize = 1_024;

/// The most bytes that they write for the name of a term besides it.
const CATEGORY: usize = 32;

/// `found`, which is a feed, for the built-in templates: each entry with only what they show, and with
/// the names of its terms in `categories` as far as there is room for one entry
/// (specs/031-feeds research R10).
pub(crate) fn plain(found: &Value) -> Value {
    let there = found.members().filter(|(name, _)| *name != "items");
    let there = there.map(|(name, value)| (name, value.clone()));
    let items = found
        .part("items")
        .map(|items| Value::list(items.entries().map(entry)));
    Value::fields(there.chain(items.map(|items| ("items", items))))
}

/// The entry `item` for the built-in templates.
fn entry(item: &Value) -> Value {
    let shown = [
        "title", "address", "identity", "date", "updated", "author", "summary",
    ];
    let shown = shown.map(|name| (name, item.part(name)));
    let taken: usize = shown
        .iter()
        .filter_map(|(_, value)| *value)
        .map(length)
        .sum();
    let mut room = FeedLimits::ENTRY.saturating_sub(MARKUP + taken);
    let mut categories = Vec::new();
    for name in names(item) {
        match room.checked_sub(CATEGORY + length(name)) {
            Some(left) => room = left,
            None => break,
        }
        categories.push(name.clone());
    }
    let body = ("body", item.part("body"));
    let there = shown.into_iter().chain([body]);
    let there = there.filter_map(|(name, value)| Some((name, value?.clone())));
    Value::fields(there.chain([("categories", Value::list(categories))]))
}

/// The names of the terms of `item`, taxonomy by taxonomy.
fn names(item: &Value) -> impl Iterator<Item = &Value> {
    let taxonomies = item.part("terms").into_iter().flat_map(Value::members);
    let terms = taxonomies.flat_map(|(_, terms)| terms.entries());
    terms.filter_map(|term| term.part("name"))
}

/// The bytes that `value`, a text, takes in a feed.
fn length(value: &Value) -> usize {
    value.written().map_or(0, xml_length)
}
