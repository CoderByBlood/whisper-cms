//! What a site's owner may want to know of the widgets in its regions (specs/035-theme-regions-widgets
//! contracts/configuration.md). This is not part of the check of the content: a widget that names something
//! missing is only left out, and must not keep a new commit from being shown (research R9).

use std::collections::BTreeSet;
use std::path::Path;

use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentKind, TaxonomySlug, TermId};
use domain::menu::{LocationName, MenuTarget};
use domain::widget::{Kind, PluginWidget, WidgetName};
use jiff::Timestamp;

use super::not_shown::{Plugins, Unclean, WhyNotShown, cleaned, setting, why_not_given};
use crate::configuration::walk::suggestion;
use crate::configuration::{Problem, ProblemCode};
use crate::content::{CheckedContent, refused_words};
use crate::extensions::{CheckedPackage, InstalledExtensions, Notice, NoticeCode};
use crate::markup::{ContentMarkup, MarkupRules, Refused};
use crate::menus::{Looking, Says};
use crate::proposals::InsertionMarkup;
use crate::themes::Showing;

/// How a problem with the term of a widget is told.
const TERM: Says = Says {
    leads: "is",
    otherwise: "or take `term` away; until then the widget is not shown",
};

/// The problems of the widgets in the site configuration `site`, read from `file`: they name a term that is not
/// in `content` or a widget that no plugin offers, or have HTML that `markup` does not permit. And what else is
/// worth knowing: widgets that visitors do not see at `moment`, and regions that the theme does not have.
#[must_use]
pub fn review_regions<X: InsertionMarkup + ContentMarkup>(
    file: &Path,
    site: &SiteConfiguration,
    plugins: Plugins<'_>,
    content: &CheckedContent,
    markup: &X,
    moment: Timestamp,
) -> (Vec<Problem>, Vec<Notice>) {
    let theme = site.theme();
    let showing = theme.and_then(|theme| Showing::of(theme, plugins.0));
    let has: BTreeSet<&LocationName> = showing
        .iter()
        .flat_map(|theme| theme.said.regions.all().keys())
        .collect();
    let known = theme.is_none() || showing.is_some();
    let looking = Looking::new(site, content, moment);
    let mut problems = Vec::new();
    let mut notices = Vec::new();
    for (region, widgets) in site.regions().all() {
        let present = !known || has.contains(region);
        if !present && !widgets.is_empty() {
            notices.push(not_there(file, site, region, &has));
        }
        for (at, widget) in widgets.iter().enumerate() {
            let named = |key: &str| setting(region, at, key);
            let why = match &widget.kind {
                Kind::RecentPosts {
                    term: Some(term), ..
                } if content.terms.term(term).is_none() => {
                    let target = MenuTarget::Term(term.clone());
                    problems.extend(looking.missing(file, &named("term"), &target, &TERM));
                    continue;
                }
                Kind::Html(html) => {
                    let wrong = cleaned(markup, html, site.html()).err();
                    let wrong = wrong.map(|why| {
                        let found = markup.inspect(html.as_str(), MarkupRules::html(site.html()));
                        refused(why, found.refused.first().map(|refused| refused.what))
                    });
                    problems.extend(wrong.map(|(message, help)| {
                        let setting = named("html");
                        let message = format!("`{setting}` is not shown: {message}");
                        Problem::new(ProblemCode::WidgetHtml, file, message)
                            .setting(setting)
                            .help(Some(help))
                    }));
                    hidden(&looking, &widget.kind)
                }
                Kind::Plugin(widget) => {
                    let why = why_not_given(widget, plugins, showing.as_ref());
                    if why == Some(WhyNotShown::Missing) {
                        problems.push(not_offered(file, named("widget"), widget, plugins.0));
                        continue;
                    }
                    // What is wrong with the package is told already.
                    why.filter(|why| *why != WhyNotShown::NotLoaded)
                }
                kind => hidden(&looking, kind),
            };
            // The site shows nothing of a region that is not there.
            if let Some(why) = why.filter(|_| present) {
                notices.push(told(file, &named("widget"), &widget.kind, why));
            }
        }
    }
    (problems, notices)
}

/// Why visitors do not see a widget of `kind`, if it is one that finds its content on the site. HTML has nothing
/// to find, and what a plugin gives is not known.
fn hidden(looking: &Looking<'_>, kind: &Kind) -> Option<WhyNotShown> {
    let content = looking.content;
    let seen = |id: &ContentId| looking.item(id).is_none();
    let any_of = |kind: ContentKind| {
        let mut items = content.set.items();
        items.any(|item| item.kind() == kind && seen(&item.id()))
    };
    let any_with = |kind: ContentKind, term: &TermId| {
        let mut held = content.terms.holding(term);
        held.any(|id| id.kind() == kind && seen(id))
    };
    let any_in = |taxonomy: &TaxonomySlug| {
        let mut items = content.set.items().map(domain::content::ContentItem::id);
        items.any(|id| {
            let mut terms = content.terms.item_terms(&id).iter();
            terms.any(|term| term.taxonomy() == taxonomy) && seen(&id)
        })
    };
    let (shown, why) = match kind {
        Kind::RecentPosts { kind, term, .. } => (
            term.as_ref()
                .map_or_else(|| any_of(*kind), |term| any_with(*kind, term)),
            WhyNotShown::NothingToList,
        ),
        Kind::Categories { taxonomy, .. } | Kind::TagCloud { taxonomy, .. } => {
            (any_in(taxonomy), WhyNotShown::NothingToList)
        }
        Kind::Archives { .. } => (any_of(ContentKind::Post), WhyNotShown::NothingToList),
        Kind::Search => {
            let search = looking.site.permalinks().search.as_ref();
            (search.is_some(), WhyNotShown::NoSearch)
        }
        Kind::Menu(name) => {
            let menu = looking.site.menus().all().get(name);
            let shows = menu.is_some_and(|menu| looking.shows_any(menu));
            (shows, WhyNotShown::EmptyMenu)
        }
        Kind::Html(_) | Kind::Plugin(_) => return None,
    };
    (!shown).then_some(why)
}

/// What is wrong with HTML that is not shown for the reason `why`, and what to do. `first` is the first that is
/// not permitted in it, if that is known.
fn refused(why: Unclean, first: Option<Refused>) -> (String, String) {
    let (message, help) = match why {
        Unclean::Identifier => (
            "it has an `id`, which could be on the page already".to_owned(),
            "remove every `id`",
        ),
        Unclean::Empty => (
            "there is nothing in it".to_owned(),
            "write something, or take the widget away",
        ),
        Unclean::Refused => first.map_or_else(
            || {
                (
                    "it has something that content of the site may not have, or a tag that does not end"
                        .to_owned(),
                    "write only what content may have, or permit it in `[html]` of `site.toml`",
                )
            },
            refused_words,
        ),
    };
    (message, help.to_owned())
}

/// The problem that no plugin offers the `widget` of `setting` in `file`.
fn not_offered(
    file: &Path,
    setting: String,
    widget: &PluginWidget,
    installed: &InstalledExtensions,
) -> Problem {
    let mut manifests = installed.loaded.iter().map(CheckedPackage::manifest);
    let plugin = &widget.plugin;
    let manifest = manifests.find(|manifest| manifest.id() == plugin);
    let (message, close) = manifest.map_or_else(
        || {
            let offering = installed.loaded.iter().map(CheckedPackage::manifest);
            let offering =
                offering.filter(|manifest| manifest.widgets.all().contains_key(&widget.name));
            let names: Vec<_> = offering.map(|manifest| manifest.id().to_string()).collect();
            let close = suggestion(&plugin.to_string(), names.iter().map(String::as_str));
            (
                format!("`{setting}` is `{widget}`, but no plugin `{plugin}` is installed"),
                close.map(|close| format!("{close}:{}", widget.name)),
            )
        },
        |manifest| {
            let names = manifest.widgets.all().keys().map(WidgetName::as_str);
            let close = suggestion(widget.name.as_str(), names);
            (
                format!(
                    "`{setting}` is `{widget}`, but the extension `{plugin}` offers no such widget"
                ),
                close.map(|close| format!("{plugin}:{close}")),
            )
        },
    );
    let help = close.map_or_else(
        || {
            "install a plugin that offers it, or take the widget away; until then it is not shown"
                .to_owned()
        },
        |close| format!("did you mean `{close}`?"),
    );
    Problem::new(ProblemCode::UnknownWidget, file, message)
        .setting(setting)
        .help(Some(help))
}

/// That visitors do not see the widget of `kind` with `setting` in `file`, and `why`.
fn told(file: &Path, setting: &str, kind: &Kind, why: WhyNotShown) -> Notice {
    let help = match why {
        WhyNotShown::NoSearch => {
            "switch the search on in `[search]`, or take the widget away".to_owned()
        }
        WhyNotShown::EmptyMenu => {
            "add an entry that visitors see to the menu, or take the widget away".to_owned()
        }
        WhyNotShown::NotGranted => {
            "grant `propose-responses` to the plugin in the policy, or take the widget away"
                .to_owned()
        }
        WhyNotShown::Discarded => {
            "choose a theme that accepts them, or take the widget away".to_owned()
        }
        _ => "nothing needs to be done: it is shown as soon as there is something in it".to_owned(),
    };
    Notice {
        code: NoticeCode::HiddenWidget,
        file: file.to_owned(),
        message: format!(
            "`{setting}` is `{}`, which visitors do not see: {why}",
            kind.written()
        ),
        help,
    }
}

/// That the theme of `site`, which `has` other regions, or the built-in pages do not have `region`, where `file`
/// places widgets.
fn not_there(
    file: &Path,
    site: &SiteConfiguration,
    region: &LocationName,
    has: &BTreeSet<&LocationName>,
) -> Notice {
    let whose = site.theme().map_or_else(
        || "the built-in pages have no regions".to_owned(),
        |theme| format!("the theme {theme} has no such region"),
    );
    let names: Vec<_> = has.iter().map(|name| format!("`{name}`")).collect();
    let help = if names.is_empty() {
        "choose a theme that has it; until then its widgets are kept and shown nowhere".to_owned()
    } else {
        format!("place them in one of these: {}", names.join(", "))
    };
    Notice {
        code: NoticeCode::RegionNotInTheme,
        file: file.to_owned(),
        message: format!("`regions.{region}` has widgets, but {whose}"),
        help,
    }
}
