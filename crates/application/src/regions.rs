//! The widgets in the regions of a theme, as visitors see them (specs/035-theme-regions-widgets).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use domain::address::AddressKey;
use domain::configuration::BaseAddress;
use domain::menu::{LeadsTo, LocationName};
use domain::template::Value;
use domain::widget::{Heading, PluginWidget, Shown};

use crate::menus::{Here, PreparedMenu};

mod not_shown;
mod page;
mod prepare;
mod review;

pub use not_shown::{
    ListedRegion, ListedWidget, Plugins, RegionError, Seen, WhyNotShown, list_regions, not_shown,
};
pub use page::{PageRegions, for_page};
pub use prepare::prepare;
pub use review::review_regions;

/// The language of WhisperCMS's own words, with which they are marked on a site in another one.
const HOST_LANGUAGE: &str = "en";

/// The widgets of every region that the site fills, ready for templates but for what differs from page to page:
/// the marks of the links that lead to it, and what plugins give. They hold only what visitors see; a widget
/// with nothing to show is not among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreparedRegions(BTreeMap<LocationName, Vec<Placed>>);

/// A widget at its place.
#[derive(Clone, Debug, PartialEq)]
enum Placed {
    /// One of the core.
    Core(Arc<PreparedWidget>),
    /// The place of one that a plugin gives for each page.
    Plugin(Arc<(Heading, PluginWidget)>),
}

/// The title of a widget.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ShownTitle {
    /// The text.
    text: String,
    /// Whether it is one of WhisperCMS's own words, which are English.
    own: bool,
}

/// A widget of the core, ready for templates but for the marks of a page.
#[derive(Clone, Debug, PartialEq)]
struct PreparedWidget {
    shown: Shown,
    title: Option<ShownTitle>,
    /// The language that marks WhisperCMS's own words, on a site in another one.
    marked: Option<&'static str>,
    /// What a menu gives templates; `None` for every other kind.
    menu: Option<PreparedMenu>,
    /// The widget as templates get it, with no link marked.
    value: Value,
    /// Which of its addresses lead to each page of the site, with the query that a request must have, so that a
    /// page need not look at the others.
    places: HashMap<AddressKey, Vec<(LeadsTo, String)>>,
}

impl PreparedWidget {
    /// What is `shown` below `title` on the site at `base`.
    fn new(
        shown: Shown,
        title: Option<ShownTitle>,
        marked: Option<&'static str>,
        base: &BaseAddress,
    ) -> Self {
        let mut places: HashMap<_, Vec<_>> = HashMap::new();
        let addresses = shown.addresses().into_iter();
        let leading = addresses.filter_map(|address| Some(address).zip(LeadsTo::of(address, base)));
        for (address, leads) in leading {
            let found = places.entry(leads.page.clone()).or_default();
            found.push((leads, address.to_owned()));
        }
        let menu = match &shown {
            Shown::Menu(entries) => Some(PreparedMenu::new(entries, base)),
            _ => None,
        };
        let mut widget = Self {
            shown,
            title,
            marked,
            menu,
            value: Value::fields([]),
            places,
        };
        widget.value = widget.marked(&[], None);
        widget
    }

    /// It on the page `here`: as it was prepared, unless a link of it leads there.
    fn on(&self, here: Option<Here<'_>>) -> Value {
        let places = here.and_then(|here| self.places.get(here.page).map(|places| (here, places)));
        let Some((here, places)) = places else {
            return self.value.clone();
        };
        let places = places.iter();
        let current = places.filter(|(leads, _)| leads.is(here.page, here.query));
        let current: Vec<&str> = current.map(|(_, address)| address.as_str()).collect();
        self.marked(&current, Some(here))
    }

    /// It with the links to the addresses `current` marked, which lead to the page `here`.
    fn marked(&self, current: &[&str], here: Option<Here<'_>>) -> Value {
        let is_current = |address: &str| current.contains(&address);
        let html = self.shown.plain(self.marked, is_current);
        let own = values(&self.shown, is_current);
        let entries = self.menu.as_ref().map(|menu| ("entries", menu.on(here)));
        let title = self.title.iter().flat_map(|title| {
            let language = self.marked.filter(|_| title.own);
            let language = language.map(|language| ("title_language", Value::text(language)));
            [Some(("title", Value::text(&title.text))), language]
        });
        let known = [
            ("kind", Value::text(kind(&self.shown))),
            ("html", Value::Html(html)),
        ];
        let named = known.into_iter().chain(title.flatten());
        Value::fields(named.chain(own).chain(entries))
    }
}

/// The name of the kind of what is `shown`.
const fn kind(shown: &Shown) -> &'static str {
    match shown {
        Shown::RecentPosts(_) => "recent-posts",
        Shown::Categories(_) => "categories",
        Shown::TagCloud(_) => "tag-cloud",
        Shown::Search(_) => "search",
        Shown::Archives(_) => "archives",
        Shown::Html(_) => "html",
        Shown::Menu(_) => "menu",
    }
}

/// A named value.
type Named = (&'static str, Value);

/// What templates get of `shown` by its kind (contracts/host-interface.md); what a menu has is added elsewhere.
fn values(shown: &Shown, is_current: impl Fn(&str) -> bool) -> Option<Named> {
    let link = |name: &str, address: &str| {
        [
            ("name", Value::text(name)),
            ("address", Value::text(address)),
            ("current", Value::Bool(is_current(address))),
        ]
    };
    Some(match shown {
        Shown::RecentPosts(items) => {
            let items = items.iter().map(|item| {
                let [(_, title), address, current] = link(&item.link.name, &item.link.address);
                let date = item.date.as_ref();
                let date = date.map(|date| ("date", Value::text(&date.instant)));
                Value::fields([("title", title), address, current].into_iter().chain(date))
            });
            ("items", Value::list(items))
        }
        Shown::Categories(terms) => ("terms", categories(terms, &link)),
        Shown::TagCloud(tags) => {
            let tags = tags.iter().map(|tag| {
                let more = [
                    ("count", number(tag.count)),
                    ("size", number(tag.size.into())),
                ];
                let link = link(&tag.link.name, &tag.link.address);
                Value::fields(link.into_iter().chain(more))
            });
            ("terms", Value::list(tags))
        }
        Shown::Archives(periods) => {
            let periods = periods.iter().map(|period| {
                let month = period
                    .month
                    .map(|month| ("month", Value::Integer(month.into())));
                let count = period.count.map(|count| ("count", number(count)));
                let year = ("year", Value::Integer(period.year.into()));
                let link = link(&period.name(), &period.address).into_iter();
                Value::fields(link.chain([year]).chain(month).chain(count))
            });
            ("periods", Value::list(periods))
        }
        Shown::Search(address) => ("address", Value::text(address)),
        Shown::Html(_) | Shown::Menu(_) => return None,
    })
}

/// What templates get of `terms`, each with those below it.
fn categories(
    terms: &[domain::widget::ShownTerm],
    link: &impl Fn(&str, &str) -> [Named; 3],
) -> Value {
    Value::list(terms.iter().map(|term| {
        let count = term.count.map(|count| ("count", number(count)));
        let below = ("below", categories(&term.below, link));
        let link = link(&term.link.name, &term.link.address).into_iter();
        Value::fields(link.chain([below]).chain(count))
    }))
}

/// A number of items for templates.
fn number(count: u64) -> Value {
    Value::Integer(i64::try_from(count).unwrap_or(i64::MAX))
}
