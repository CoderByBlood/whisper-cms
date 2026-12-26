//! The widgets of one page: with the marks of the links that lead to it (research R6).

use std::collections::BTreeMap;

use domain::menu::LocationName;
use domain::policy::ExtensionId;
use domain::proposal::WidgetProposal;
use domain::template::Value;
use domain::widget::{Heading, PluginWidget};

use super::{Placed, PreparedRegions};
use crate::menus::Here;

/// What each region of a theme shows on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageRegions(BTreeMap<LocationName, Vec<Value>>);

impl PageRegions {
    /// The value `regions` of templates (contracts/host-interface.md).
    #[must_use]
    pub fn value(&self) -> Value {
        Value::fields(self.0.iter().map(|(region, widgets)| {
            let widgets = Value::list(widgets.iter().cloned());
            (region.as_str(), Value::fields([("widgets", widgets)]))
        }))
    }
}

/// What `regions` show on the page `here`, or on one that no link can lead to, with the `widgets` that plugins
/// give for it, at every place where the owner has them; a place without one is left out. Every widget of the
/// core that is the same on every page is shared, not copied.
#[must_use]
pub fn for_page<'a>(
    prepared: &PreparedRegions,
    regions: impl IntoIterator<Item = &'a LocationName>,
    widgets: &[(&ExtensionId, &WidgetProposal)],
    here: Option<Here<'_>>,
) -> PageRegions {
    let regions = regions.into_iter();
    PageRegions(
        regions
            .map(|region| {
                let placed = prepared.0.get(region).into_iter().flatten();
                let widgets = placed.filter_map(|placed| match placed {
                    Placed::Core(widget) => Some(widget.on(here)),
                    Placed::Plugin(place) => given(place, widgets),
                });
                (region.clone(), widgets.collect())
            })
            .collect(),
    )
}

/// What templates get at the place of a plugin's widget: the one of `widgets` that is for it, if it has anything to
/// show.
fn given(
    (heading, widget): &(Heading, PluginWidget),
    widgets: &[(&ExtensionId, &WidgetProposal)],
) -> Option<Value> {
    let is_it = |(plugin, one): &&(&ExtensionId, &WidgetProposal)| {
        **plugin == widget.plugin && *one.name() == widget.name
    };
    let (_, one) = widgets.iter().find(is_it)?;
    let title = match heading {
        Heading::Usual => one.title(),
        Heading::None => None,
        Heading::Own(title) => Some(title),
    };
    let title = title.map(|title| ("title", Value::text(title.as_str())));
    let known = [
        ("kind", Value::text("plugin")),
        ("html", Value::Html(one.html().clone())),
        ("plugin", Value::text(&widget.plugin.to_string())),
        ("name", Value::text(widget.name.as_str())),
    ];
    let shows = !one.html().as_str().trim().is_empty();
    shows.then(|| Value::fields(known.into_iter().chain(title)))
}
