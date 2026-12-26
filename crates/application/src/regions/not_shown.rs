//! Why visitors do not see a placed widget, and what an owner is shown of all of them
//! (specs/035-theme-regions-widgets contracts/whisper-cli.md, research R11).

use std::collections::BTreeSet;
use std::fmt;

use domain::component::Components;
use domain::configuration::SiteConfiguration;
use domain::content::TermId;
use domain::extension::{Capability, EXTENSIONS_DIRECTORY};
use domain::html::{PermittedHtml, has_identifiers};
use domain::menu::LocationName;
use domain::policy::PolicySet;
use domain::repository::CommitId;
use domain::widget::{Kind, PluginWidget, Shown, WidgetHtml};
use jiff::Timestamp;

use super::prepare::{Preparing, title};
use crate::configuration::walk::suggestion;
use crate::content::SiteRules;
use crate::extensions::{CheckedPackage, InstalledExtensions};
use crate::index::{ContentIndex, IndexError, IndexStore};
use crate::proposals::InsertionMarkup;
use crate::themes::Showing;
use crate::visibility::{ListError, Visitors, same_site};

/// Why visitors do not see a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyNotShown {
    /// There is nothing yet that it could list.
    NothingToList,
    /// The site has no search.
    NoSearch,
    /// The term, the plugin, or the widget of a plugin that it names is not there.
    Missing,
    /// Its HTML has nothing in it, something that content of the site may not have, or an `id`.
    Html,
    /// Its menu shows nothing.
    EmptyMenu,
    /// Its plugin is installed, and does not pass the checks.
    NotLoaded,
    /// The site does not let its plugin propose anything for pages.
    NotGranted,
    /// The theme refuses widgets of plugins.
    Discarded,
}

impl WhyNotShown {
    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NothingToList => "nothing-to-list",
            Self::NoSearch => "no-search",
            Self::Missing => "missing",
            Self::Html => "html",
            Self::EmptyMenu => "empty-menu",
            Self::NotLoaded => "not-loaded",
            Self::NotGranted => "not-granted",
            Self::Discarded => "discarded",
        }
    }
}

impl fmt::Display for WhyNotShown {
    /// The reason, as the end of a sentence about the widget.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NothingToList => "there is nothing to list yet",
            Self::NoSearch => "the site has no search",
            Self::Missing => "what it names is not there",
            Self::Html => "its HTML is not permitted",
            Self::EmptyMenu => "the menu shows nothing",
            Self::NotLoaded => "its plugin has problems",
            Self::NotGranted => "the site does not let its plugin propose anything",
            Self::Discarded => "the theme refuses widgets of plugins",
        })
    }
}

/// Why HTML of an owner is not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unclean {
    /// It has something that content of the site may not have.
    Refused,
    /// It has an `id`, which could be on the page already.
    Identifier,
    /// Nothing is in it.
    Empty,
}

/// The owner's `html`, whole by itself, if everything in it is `permitted`.
pub(super) fn cleaned(
    markup: &impl InsertionMarkup,
    html: &WidgetHtml,
    permitted: &PermittedHtml,
) -> Result<String, Unclean> {
    clean(markup.snippet(html.as_str(), permitted))
}

/// The HTML that a check gave, if it can be shown; not generic, so it is made once whatever the check.
fn clean(html: Option<String>) -> Result<String, Unclean> {
    let html = html.ok_or(Unclean::Refused)?;
    if has_identifiers(&html) {
        Err(Unclean::Identifier)
    } else if html.trim().is_empty() {
        Err(Unclean::Empty)
    } else {
        Ok(html)
    }
}

/// The name of the setting `key` of the widget at `index` in `region`.
pub(super) fn setting(region: &LocationName, index: usize, key: &str) -> String {
    format!("regions.{region}[{index}].{key}")
}

/// What there is to know of the plugins of a site: the packages, and the policy if that is valid.
pub type Plugins<'a> = (&'a InstalledExtensions, Option<&'a PolicySet>);

/// Why nobody sees `widget` of a plugin on a site with `installed` packages and `policy` whose theme is `showing`.
pub(super) fn why_not_given(
    widget: &PluginWidget,
    (installed, policy): Plugins<'_>,
    showing: Option<&Showing<'_>>,
) -> Option<WhyNotShown> {
    let mut manifests = installed.loaded.iter().map(CheckedPackage::manifest);
    let manifest = manifests.find(|manifest| *manifest.id() == widget.plugin);
    let Some(manifest) = manifest else {
        let place = format!("{EXTENSIONS_DIRECTORY}/{}", widget.plugin);
        let mut refused = installed.refused.iter();
        let refused = refused.any(|package| package.place == place);
        return Some(if refused {
            WhyNotShown::NotLoaded
        } else {
            WhyNotShown::Missing
        });
    };
    let may = |policy: &PolicySet| {
        let granted = policy.granted(&widget.plugin);
        granted.contains(&Capability::ProposeResponses)
    };
    if !manifest.widgets.all().contains_key(&widget.name) {
        Some(WhyNotShown::Missing)
    } else if policy.is_some_and(|policy| !may(policy)) {
        Some(WhyNotShown::NotGranted)
    } else if showing.is_some_and(|theme| !theme.accepts.accepts_widgets()) {
        Some(WhyNotShown::Discarded)
    } else {
        None
    }
}

/// The widgets of `site` that cannot be shown until something is corrected: the setting that is wrong, and why.
/// They name a term that is not in `index`, a widget of a plugin that nobody `offers`, or have HTML that is not
/// permitted.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn not_shown(
    index: &impl ContentIndex,
    site: &SiteConfiguration,
    markup: &impl InsertionMarkup,
    offers: impl Fn(&PluginWidget) -> bool,
) -> Result<Vec<(String, WhyNotShown)>, IndexError> {
    let is_there = |term: &TermId| index.term(term).map(|term| term.is_some());
    let mut found = Vec::new();
    for (region, widgets) in site.regions().all() {
        for (at, widget) in widgets.iter().enumerate() {
            let wrong = match &widget.kind {
                Kind::RecentPosts {
                    term: Some(term), ..
                } if !is_there(term)? => ("term", WhyNotShown::Missing),
                Kind::Html(html) if cleaned(markup, html, site.html()).is_err() => {
                    ("html", WhyNotShown::Html)
                }
                Kind::Plugin(widget) if !offers(widget) => ("widget", WhyNotShown::Missing),
                _ => continue,
            };
            found.push((setting(region, at, wrong.0), wrong.1));
        }
    }
    Ok(found)
}

/// Whether visitors see a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// They do, with this many links, if it is a list.
    Now(Option<usize>),
    /// Its plugin gives it for each page, or does not.
    EachPage,
    /// They do not.
    LeftOut(WhyNotShown),
}

/// One widget, as its owner is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedWidget {
    /// What it is, as `site.toml` names it.
    pub widget: String,
    /// The title above it. `None` for none, and where the plugin gives it.
    pub title: Option<String>,
    /// Whether visitors see it.
    pub seen: Seen,
}

/// One region, as its owner is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRegion {
    /// Its name.
    pub name: LocationName,
    /// Whether the site's theme has it; `None` if that theme cannot be read. The built-in pages have none.
    pub there: Option<bool>,
    /// Its widgets, in order.
    pub widgets: Vec<ListedWidget>,
}

/// Why the regions cannot be listed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegionError {
    /// Neither the site nor its theme has a region of this name.
    #[error("neither the site nor its theme has a region `{name}`{}", .close.as_ref().map_or_else(String::new, |close| format!("; did you mean `{close}`?")))]
    Unknown {
        /// The name.
        name: String,
        /// The name of the region that is most like it.
        close: Option<LocationName>,
    },
    /// The index is not there, or not that of the site.
    #[error(transparent)]
    List(#[from] ListError),
}

/// The regions of `site` and of its theme, those of the theme first, or only the one called `only`, with what
/// visitors see of their widgets at `moment`, by the index of `store`, which must be that of the commit
/// `checked_out`. `plugins` is what is installed there, and `markup` cleans the owner's HTML.
///
/// # Errors
///
/// [`RegionError`].
pub fn list_regions<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    (site, components): (&SiteConfiguration, &Components),
    plugins: Plugins<'_>,
    markup: &impl InsertionMarkup,
    (moment, only): (Timestamp, Option<&str>),
) -> Result<Vec<ListedRegion>, RegionError> {
    let theme = site.theme();
    let showing = theme.and_then(|theme| Showing::of(theme, plugins.0));
    let has: BTreeSet<&LocationName> = showing
        .iter()
        .flat_map(|theme| theme.said.regions.all().keys())
        .collect();
    let known = theme.is_none() || showing.is_some();
    let placed = site.regions().all();
    let others = placed.keys().filter(|region| !has.contains(region));
    let mut names: Vec<&LocationName> = has.iter().copied().chain(others).collect();
    if let Some(name) = only {
        let is = |name: &str| names.iter().find(|region| region.as_str() == name).copied();
        let Some(region) = is(name) else {
            let close = suggestion(name, names.iter().map(|region| region.as_str())).and_then(is);
            return Err(RegionError::Unknown {
                name: name.to_owned(),
                close: close.cloned(),
            });
        };
        names = vec![region];
    }
    let index = store.open().map_err(ListError::from)?;
    same_site(
        index.build(),
        checked_out,
        SiteRules::of(site).with_components(components),
    )?;
    let visitors = Visitors::new(&index, moment);
    let mut preparing = Preparing::new(&visitors, site, markup);
    let mut regions = Vec::new();
    for name in names {
        let mut widgets = Vec::new();
        for widget in placed.get(name).into_iter().flatten() {
            let shown = preparing.shown(&widget.kind).map_err(ListError::from)?;
            let seen = if let Kind::Plugin(one) = &widget.kind {
                let why = why_not_given(one, plugins, showing.as_ref());
                why.map_or(Seen::EachPage, Seen::LeftOut)
            } else {
                shown.map_or_else(Seen::LeftOut, |shown| Seen::Now(links(&shown)))
            };
            widgets.push(ListedWidget {
                widget: widget.kind.written(),
                title: title(widget, site).map(|title| title.text),
                seen,
            });
        }
        regions.push(ListedRegion {
            name: name.clone(),
            there: known.then(|| has.contains(name)),
            widgets,
        });
    }
    Ok(regions)
}

/// How many links what is `shown` has, if it is a list.
fn links(shown: &Shown) -> Option<usize> {
    let is_list = !matches!(shown, Shown::Search(_) | Shown::Html(_));
    is_list.then(|| shown.addresses().len())
}
