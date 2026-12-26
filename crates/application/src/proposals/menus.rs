//! What becomes of the entries that plugins add to menus (specs/034-navigation-menus research R9).

use domain::proposal::{AcceptanceRules, Decision, MenuProposal};
use domain::theme::{Locations, PageKind};

/// What becomes of `proposals` for a page of `kind`, which an address of the theme's own does not have, that
/// was asked for at `path`, when its theme has `rules` and `locations`: one decision for each, in their order.
///
/// Pure, and the one decision there is: the page is made with it, and what is told of the page uses it too.
#[must_use]
pub fn decide_entries<'a>(
    proposals: impl IntoIterator<Item = &'a MenuProposal>,
    (rules, locations): (&AcceptanceRules, &Locations),
    kind: Option<&PageKind>,
    path: &str,
) -> Vec<Decision> {
    let decide = |one: &MenuProposal| {
        if !rules.accepts_entries() {
            Decision::Discarded
        } else if !one.applies(kind, path) {
            Decision::NotHere
        } else if locations.all().contains_key(one.location()) {
            Decision::Applied
        } else {
            Decision::NoPlace
        }
    };
    proposals.into_iter().map(decide).collect()
}
