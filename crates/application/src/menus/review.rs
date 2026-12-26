//! What a site's owner may want to know of its menus (specs/034-navigation-menus contracts/configuration.md).
//! This is not part of the check of the content: a menu that leads to something missing only loses the entry, and
//! must not keep a new commit from being shown (research R11).

use std::collections::BTreeSet;
use std::path::Path;

use domain::address::FrontPage;
use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentKind, TermId, VisibleFrom};
use domain::menu::{EntryPlace, LocationName, Menu, MenuName, MenuTarget};
use jiff::Timestamp;

use super::left_out::{WhyLeftOut, left_out};
use crate::configuration::walk::suggestion;
use crate::configuration::{Problem, ProblemCode};
use crate::content::{CheckedContent, Pages, pages_of};
use crate::extensions::{InstalledExtensions, Notice, NoticeCode};
use crate::index::visible_from;
use crate::themes::Showing;

/// The problems of the menus in the site configuration `site`, read from `file`: entries that lead to an item or
/// a term that is not in `content`. And what else is worth knowing: what visitors do not see at `moment`, and
/// menus and locations that the theme among the packages `installed` does not show.
#[must_use]
pub fn review_menus(
    file: &Path,
    site: &SiteConfiguration,
    installed: &InstalledExtensions,
    content: &CheckedContent,
    moment: Timestamp,
) -> (Vec<Problem>, Vec<Notice>) {
    let looking = Looking::new(site, content, moment);
    let mut problems = Vec::new();
    let mut notices = Vec::new();
    for (name, menu) in site.menus().all() {
        let mut left_out = left_out(menu, |target| looking.hidden(target));
        for (place, entry) in menu.walk() {
            let why = left_out.remove(&place);
            let Some((why, target)) = why.zip(entry.target()) else {
                continue;
            };
            let setting = setting(name, &place, target);
            match why {
                WhyLeftOut::BelowLeftOut | WhyLeftOut::EmptyHeading => {}
                WhyLeftOut::Missing => {
                    problems.extend(looking.missing(file, &setting, target, &ENTRY));
                }
                why => notices.push(hidden(file, &setting, target, why)),
            }
        }
    }
    notices.extend(unshown(file, site, installed));
    (problems, notices)
}

/// The name of the setting of the entry at `place` of the menu `name` that leads to `target`.
fn setting(name: &MenuName, place: &EntryPlace, target: &MenuTarget) -> String {
    format!("menus.{name}{place}.{}", target.written().0)
}

/// How a problem with what a setting names is told.
pub(crate) struct Says {
    /// What the setting does with it.
    pub(crate) leads: &'static str,
    /// What to do instead of adding it, and what happens until then.
    pub(crate) otherwise: &'static str,
}

/// How it is told of an entry.
const ENTRY: Says = Says {
    leads: "leads to",
    otherwise: "or take the entry away; until then the menu is shown without it",
};

/// The content of a site at a moment, as far as menus and widgets need it.
pub(crate) struct Looking<'a> {
    pub(crate) site: &'a SiteConfiguration,
    pub(crate) content: &'a CheckedContent,
    pages: Pages<'a>,
    moment: Timestamp,
}

impl<'a> Looking<'a> {
    /// What visitors of `site` see of `content` at `moment`.
    pub(crate) fn new(
        site: &'a SiteConfiguration,
        content: &'a CheckedContent,
        moment: Timestamp,
    ) -> Self {
        Self {
            site,
            content,
            pages: pages_of(&content.set),
            moment,
        }
    }

    /// Whether visitors see any entry of `menu`.
    pub(crate) fn shows_any(&self, menu: &Menu) -> bool {
        left_out(menu, |target| self.hidden(target)).len() < menu.walk().len()
    }

    /// Why visitors do not see what `target` names, if they do not.
    fn hidden(&self, target: &MenuTarget) -> Option<WhyLeftOut> {
        match target {
            MenuTarget::FrontPage | MenuTarget::Address(_) => None,
            MenuTarget::Item(id) => self.item(id),
            MenuTarget::Term(id) => {
                let Some(term) = self.content.terms.term(id) else {
                    return Some(WhyLeftOut::Missing);
                };
                let mut held = self.content.terms.holding(id);
                let open = term.is_defined() || held.any(|id| self.item(id).is_none());
                (!open).then_some(WhyLeftOut::Unlisted)
            }
            MenuTarget::Listing(ContentKind::Post) => {
                let front = self.site.permalinks().front.as_ref();
                let front = front.filter(|front| self.item(&front.page()).is_none());
                // With a front page, only the posts page lists them.
                let posts = front.map(FrontPage::posts);
                let open =
                    posts.is_none_or(|posts| posts.is_some_and(|id| self.item(&id).is_none()));
                (!open).then_some(WhyLeftOut::Unlisted)
            }
            MenuTarget::Listing(kind) => {
                let mut items = self.content.set.items();
                let open =
                    items.any(|item| item.kind() == *kind && self.item(&item.id()).is_none());
                (!open).then_some(WhyLeftOut::Unlisted)
            }
        }
    }

    /// Why visitors do not see the item `id`, if they do not.
    pub(crate) fn item(&self, id: &ContentId) -> Option<WhyLeftOut> {
        let Some(item) = self.content.set.get(id) else {
            return Some(WhyLeftOut::Missing);
        };
        let from: VisibleFrom = visible_from(&self.pages, item);
        (!from.at(self.moment)).then(|| WhyLeftOut::of(item.details(), from))
    }

    /// The problem that the `setting` in `file` names `target`, which is not there, as `says` tells it. None if the
    /// file of it is there with problems of its own.
    pub(crate) fn missing(
        &self,
        file: &Path,
        setting: &str,
        target: &MenuTarget,
        says: &Says,
    ) -> Option<Problem> {
        let (code, what, own, others) = match target {
            MenuTarget::Term(id) => (
                ProblemCode::UnknownTerm,
                "term",
                format!("content/taxonomies/{}.toml", id.taxonomy()),
                self.terms(id),
            ),
            target => (
                ProblemCode::UnknownItem,
                "item",
                format!("content/{}.md", target.written().1),
                self.items(),
            ),
        };
        let mut invalid = self.content.invalid.iter().flat_map(|all| &all.files);
        if invalid.any(|(file, _)| file.ends_with(&own)) {
            return None;
        }
        let (_, written) = target.written();
        let (within, name) = written
            .split_once(['/', ':'])
            .unwrap_or(("", written.as_str()));
        // Only the rest is compared: what every name begins with would make all of them alike.
        let others = others.iter().filter_map(|other| {
            let rest = other.strip_prefix(within)?;
            rest.strip_prefix(['/', ':'])
        });
        let close = suggestion(name, others).map(|close| written.replacen(name, close, 1));
        let help = close.map_or_else(
            || format!("add the {what}, {}", says.otherwise),
            |close| format!("did you mean `{close}`?"),
        );
        let message = format!(
            "`{setting}` {} `{written}`, but the site has no such {what}",
            says.leads
        );
        Some(
            Problem::new(code, file, message)
                .setting(setting)
                .help(Some(help)),
        )
    }

    /// Every item, as a menu names it.
    fn items(&self) -> Vec<String> {
        let items = self.content.set.items();
        items
            .map(|item| MenuTarget::Item(item.id()).written().1)
            .collect()
    }

    /// Every term of the taxonomy of `id`, as a menu names it.
    fn terms(&self, id: &TermId) -> Vec<String> {
        let terms = self.content.terms.terms(id.taxonomy());
        terms.map(|term| term.id().to_string()).collect()
    }
}

/// That visitors do not see the entry with `setting` in `file`, which leads to `target`, and `why`.
fn hidden(file: &Path, setting: &str, target: &MenuTarget, why: WhyLeftOut) -> Notice {
    let when = why.from().map_or_else(String::new, |moment| {
        format!("; visitors see it from {moment} on")
    });
    Notice {
        code: NoticeCode::HiddenMenuEntry,
        file: file.to_owned(),
        message: format!(
            "`{setting}` leads to `{}`, which visitors do not see: {why}{when}",
            target.written().1
        ),
        help:
            "nothing needs to be done: the entry is shown as soon as visitors see what it leads to"
                .to_owned(),
    }
}

/// What there is to know of the menus and locations of `site`, read from `file`, that its theme among the
/// packages `installed` does not show. Nothing if that theme has problems.
fn unshown(file: &Path, site: &SiteConfiguration, installed: &InstalledExtensions) -> Vec<Notice> {
    let built_in = [LocationName::primary()];
    let theme = site.theme();
    let mut regions = BTreeSet::new();
    let has: BTreeSet<&LocationName> = match theme {
        None => built_in.iter().collect(),
        Some(theme) => match Showing::of(theme, installed) {
            Some(showing) => {
                regions.extend(showing.said.regions.all().keys());
                showing.said.locations.all().keys().collect()
            }
            None => return Vec::new(),
        },
    };
    let has_text: Vec<String> = has.iter().map(|name| format!("`{name}`")).collect();
    let instead = if has.is_empty() {
        "take the line away; the theme has no locations".to_owned()
    } else {
        format!("name one of these: {}", has_text.join(", "))
    };
    let menus = site.menus();
    let mut notices = Vec::new();
    for (location, menu) in menus.assigned() {
        if has.contains(location) {
            continue;
        }
        let whose = theme.map_or_else(
            || "the built-in pages have no such location".to_owned(),
            |theme| format!("the theme {theme} has no such location"),
        );
        let still = if built_in.contains(location) {
            ", so only the built-in pages show the menu"
        } else {
            ""
        };
        notices.push(Notice {
            code: NoticeCode::LocationNotInTheme,
            file: file.to_owned(),
            message: format!("`menu_locations.{location}` is `{menu}`, but {whose}{still}"),
            help: instead.clone(),
        });
    }
    for name in menus.all().keys() {
        let mut assigned = menus.assigned().iter();
        let mut widgets = site.regions().showing(name);
        let shown = assigned.any(|(location, menu)| menu == name && has.contains(location))
            || widgets.any(|region| regions.contains(region));
        if !shown {
            notices.push(Notice {
                code: NoticeCode::MenuNotShown,
                file: file.to_owned(),
                message: format!("the menu `{name}` is shown nowhere"),
                help: format!("assign it to a location under `[menu_locations]`: {instead}"),
            });
        }
    }
    notices
}
