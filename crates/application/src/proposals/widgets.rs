//! What becomes of the widgets that plugins give (specs/035-theme-regions-widgets research R8).

use std::collections::BTreeSet;

use domain::policy::ExtensionId;
use domain::proposal::{AcceptanceRules, Decision, ProposalLimits, WidgetProposal};
use domain::theme::PageKind;
use domain::widget::PluginWidget;

/// What becomes of `proposals`, each with the plugin that made it, for a page of `kind`, which an address of the
/// theme's own does not have, that was asked for at `path`, when its theme has `rules` and the owner `placed`
/// these widgets in regions of it: one decision for each, in their order.
///
/// Pure, and the one decision there is: the page is made with it, and what is told of the page uses it too.
#[must_use]
pub fn decide_widgets<'a>(
    proposals: impl IntoIterator<Item = (&'a ExtensionId, &'a WidgetProposal)>,
    (rules, placed): (&AcceptanceRules, &BTreeSet<PluginWidget>),
    kind: Option<&PageKind>,
    path: &str,
) -> Vec<Decision> {
    let mut given = BTreeSet::new();
    let mut size = 0;
    let decide = |(plugin, one): (&ExtensionId, &WidgetProposal)| {
        let widget = PluginWidget {
            plugin: plugin.clone(),
            name: one.name().clone(),
        };
        let bytes = one.html().as_str().len();
        if !rules.accepts_widgets() {
            Decision::Discarded
        } else if !one.applies(kind, path) {
            Decision::NotHere
        } else if !placed.contains(&widget) {
            Decision::NoPlace
        } else if given.contains(&widget) {
            Decision::Conflict
        } else if size + bytes > ProposalLimits::INSERTIONS {
            Decision::TooLarge
        } else {
            size += bytes;
            given.insert(widget);
            Decision::Applied
        }
    };
    proposals.into_iter().map(decide).collect()
}
