//! The settings of feeds: the `[feeds]` table (specs/031-feeds contracts/configuration.md).

use domain::address::{Permalinks, Segment};
use domain::configuration::{FeedEntries, FeedSettings, FeedText};

use super::Problem;
use super::permalinks::base_of;
use super::walk::{Leaf, Walk, take};

/// The segment of feeds that `walk` gives, or none when the site has no feeds; a problem of either
/// setting goes into `problems`.
pub(super) fn feeds_base(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Segment> {
    let enabled = take(
        Some(walk.leaf("feeds.enabled").map_or(Ok(true), Leaf::boolean)),
        problems,
    );
    let base = take(walk.leaf("feeds.base").map(base_of), problems);
    base.or_else(|| Permalinks::default().feeds)
        .filter(|_| enabled != Some(false))
}

/// How the feeds are made that `walk` describes, with the defaults for what it leaves out; the
/// problems go into `problems`.
pub(super) fn feed_settings(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> FeedSettings {
    FeedSettings {
        entries: take(walk.leaf("feeds.entries").map(entries), problems).unwrap_or_default(),
        text: take(walk.leaf("feeds.text").map(text), problems).unwrap_or_default(),
    }
}

/// The number of entries that `leaf` gives.
fn entries(leaf: &Leaf<'_>) -> Result<FeedEntries, Vec<Problem>> {
    leaf.integer().and_then(|count| {
        // A negative number is refused as 0 is.
        FeedEntries::new(u64::try_from(count).unwrap_or_default()).map_err(|error| {
            let help = "give a number of entries from 1 to 100".to_owned();
            vec![leaf.problem(&error).help(Some(help))]
        })
    })
}

/// What a feed has of each item, as `leaf` names it.
fn text(leaf: &Leaf<'_>) -> Result<FeedText, Vec<Problem>> {
    leaf.string()
        .and_then(|name| leaf.check(FeedText::parse(name)))
}
