//! Widgets: small pieces of a page that an owner places into the regions of a theme, and what visitors
//! see of them (specs/035-theme-regions-widgets data-model.md).

mod kind;
mod name;
mod offered;
mod plain;
mod shown;

use std::collections::{BTreeMap, BTreeSet};

pub use kind::{Count, Heading, Kind, Periods, Widget, WidgetHtml};
pub use name::{PluginWidget, Title, WidgetName};
pub use offered::OfferedWidgets;
pub use shown::{Link, Shown, ShownDate, ShownItem, ShownPeriod, ShownTag, ShownTerm, sizes};

use crate::configuration::InvalidValue;
use crate::menu::{LocationName, MenuName};
use crate::theme::Locations;

/// The widgets that a site has placed, by the region of a theme that shows them. Whether the theme has
/// the regions is not known here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Regions(BTreeMap<LocationName, Vec<Widget>>);

impl Regions {
    /// The most regions that a site can fill.
    pub const MAX: usize = 16;
    /// The most widgets in a region.
    pub const MAX_WIDGETS: usize = 32;

    /// The widgets `placed` in each region, in the order that the owner chose.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] regions, or widgets in one of them.
    pub fn new(placed: BTreeMap<LocationName, Vec<Widget>>) -> Result<Self, InvalidValue> {
        if placed.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else if placed.values().any(|all| all.len() > Self::MAX_WIDGETS) {
            let max = Self::MAX_WIDGETS;
            Err(InvalidValue::TooMany { max })
        } else {
            Ok(Self(placed))
        }
    }

    /// The widgets of every region, by its name.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<LocationName, Vec<Widget>> {
        &self.0
    }

    /// The widgets of `region`, in order; none for one that the site does not fill.
    #[must_use]
    pub fn at(&self, region: &LocationName) -> &[Widget] {
        self.0.get(region).map_or(&[], Vec::as_slice)
    }

    /// The regions with a widget that shows `menu`.
    ///
    /// ```
    /// use domain::menu::MenuName;
    /// use domain::widget::Regions;
    ///
    /// let menu = MenuName::new("main")?;
    /// assert_eq!(Regions::default().showing(&menu).count(), 0);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    pub fn showing(&self, menu: &MenuName) -> impl Iterator<Item = &LocationName> {
        let shows = move |widget: &Widget| matches!(&widget.kind, Kind::Menu(name) if name == menu);
        let regions = self.0.iter();
        regions.filter_map(move |(region, all)| all.iter().any(shows).then_some(region))
    }

    /// The widgets of plugins that a theme with the regions `there` can show.
    ///
    /// ```
    /// use domain::theme::Locations;
    /// use domain::widget::Regions;
    ///
    /// assert_eq!(Regions::default().of_plugins(&Locations::default()).len(), 0);
    /// ```
    #[must_use]
    pub fn of_plugins(&self, there: &Locations) -> BTreeSet<PluginWidget> {
        let shown = self.0.iter().filter(|(region, _)| there.has(region));
        let widgets = shown.flat_map(|(_, widgets)| widgets);
        widgets
            .filter_map(|widget| match &widget.kind {
                Kind::Plugin(one) => Some(one.clone()),
                _ => None,
            })
            .collect()
    }

    /// The lines of the configuration's fingerprint; none without a region.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.0.iter().flat_map(|(region, widgets)| {
            let count = (format!("regions.{region}"), widgets.len().to_string());
            let lines = widgets.iter().enumerate();
            let lines = lines.map(move |(at, one)| (format!("regions.{region}[{at}]"), one.line()));
            std::iter::once(count).chain(lines)
        })
    }
}
