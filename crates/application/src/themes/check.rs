//! Whether a site can be shown through the theme it names (specs/025-theme-runtime research R14).

use std::path::Path;

use domain::address::{Address, Addresses};
use domain::component::{ComponentTag, Components, Found};
use domain::configuration::SiteConfiguration;
use domain::content::ContentItem;
use domain::extension::{
    Capability, EXTENSIONS_DIRECTORY, ExtensionKind, Manifest, PackagePath, PluginOrder, Templates,
};
use domain::policy::{ExtensionId, PolicySet};
use domain::proposal::AcceptanceRules;
use domain::template::TemplateName;
use domain::theme::{Route, RoutePattern, Routes};

use super::compose::shown_by;
use crate::configuration::walk::suggestion;
use crate::configuration::{Problem, ProblemCode};
use crate::content::{CheckedContent, SiteRules, named_addresses, reserved_words};
use crate::extensions::{
    CheckedPackage, InstalledExtensions, LoadedExtensions, Notice, NoticeCode, RefusedPackage,
};
use crate::index::{ContentIndex, IndexError};

/// Why the theme that a site names does not show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotShown {
    /// There is no such package.
    NotInstalled,
    /// The package is a plugin.
    NotATheme,
    /// The package is not loaded.
    Refused,
}

impl NotShown {
    /// Why `theme` cannot show a site that has these packages, unless it can.
    fn of<'a>(
        theme: &ExtensionId,
        mut installed: impl Iterator<Item = &'a Manifest>,
        refused: &[RefusedPackage],
    ) -> Option<Self> {
        let place = format!("{EXTENSIONS_DIRECTORY}/{theme}");
        match installed.find(|manifest| manifest.id() == theme) {
            Some(manifest) if manifest.kind == ExtensionKind::Theme => None,
            Some(_) => Some(Self::NotATheme),
            None if refused.iter().any(|one| one.place == place) => Some(Self::Refused),
            None => Some(Self::NotInstalled),
        }
    }

    /// Why `theme` does not show a site whose server loaded `found`, unless it does.
    #[must_use]
    pub fn at_start<L, T>(theme: &ExtensionId, found: &LoadedExtensions<L, T>) -> Option<Self> {
        // A child theme is shown through the code of its parent.
        let child = found.child.iter().map(|child| &child.package);
        let loaded = found.loaded.iter().map(|one| &one.package).chain(child);
        Self::of(theme, loaded.map(CheckedPackage::manifest), &found.refused)
    }
}

/// What a theme among the installed packages shows a site with, its parent's parts included.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Showing<'a> {
    /// The manifest of the theme whose code runs.
    manifest: &'a Manifest,
    /// What there is to say of the templates.
    pub(crate) said: &'a Templates,
    /// What it accepts of plugins.
    pub(crate) accepts: &'a AcceptanceRules,
}

impl<'a> Showing<'a> {
    /// That of `theme`, if it is one of the packages `installed` that passed their checks.
    pub(crate) fn of(theme: &ExtensionId, installed: &'a InstalledExtensions) -> Option<Self> {
        let mut children = installed.children.iter();
        let child = children.find(|child| child.child.0 == *theme);
        let code = child.map_or(theme, |child| &child.code.0);
        let mut manifests = installed.loaded.iter().map(CheckedPackage::manifest);
        let manifest = manifests.find(|manifest| manifest.id() == code)?;
        Some(Self {
            manifest,
            said: child.map_or(&manifest.templates, |child| &child.said),
            accepts: child.map_or(&manifest.accepts, |child| &child.accepts),
        })
    }
}

/// The first segment of the addresses of a theme's files.
const ASSETS: &str = "assets";

/// The routes for addresses of the theme's own, with those.
fn own(routes: &Routes) -> impl Iterator<Item = (&Route, &RoutePattern)> {
    let routes = routes.all().iter();
    routes.filter_map(|route| Some((route, route.target.pattern()?)))
}

/// The problems between the theme of `site`, if it is among the packages `installed`, and the
/// addresses of the site's `content`, read from `repository` and configured in `file`: each route for
/// an address of the theme's own that could match one of the site, and content at the address of the
/// theme's files.
#[must_use]
pub fn check_addresses(
    (file, repository): (&Path, &Path),
    site: &SiteConfiguration,
    installed: &InstalledExtensions,
    content: &CheckedContent,
) -> Vec<Problem> {
    let active = site.theme().and_then(|theme| Showing::of(theme, installed));
    let Some(routes) = active.and_then(|active| active.manifest.routes.as_ref()) else {
        return Vec::new();
    };
    let rules = SiteRules::of(site);
    let named = named_addresses(content, rules, repository);
    let problem = |code, message| {
        Problem::new(code, file, message)
            .setting("site.theme")
            .help(Some(
                "give what is there another address, or choose another theme".to_owned(),
            ))
    };
    let is_assets = |address: &Address| address.key().as_str().split('/').next() == Some(ASSETS);
    let assets = named.iter().find(|(address, _)| is_assets(address));
    let assets = assets.map(|(address, what)| {
        let message =
            format!("the files of the theme are below `/assets/`, and `{address}` is {what}");
        problem(ProblemCode::AssetsTaken, message)
    });
    let taken = own(routes).filter_map(|(route, pattern)| {
        let written = { pattern.fixed() }
            .and_then(|address| Some((site.discovery_files().at(address.segments())?, address)));
        let written = written.map(|(file, address)| {
            let why = format!("is a file that WhisperCMS writes, `{}`", file.path());
            (address, why)
        });
        let (address, why) = written.or_else(|| taken(pattern, rules, &named))?;
        let message = format!("the theme's route `{route}` could match `{address}`, which {why}");
        Some(problem(ProblemCode::RouteTaken, message))
    });
    taken.chain(assets).collect()
}

/// An address of the site that `pattern` matches, and why it is one: of content, which `named` has with
/// what is there, of a declared redirect, or one that is reserved.
fn taken(
    pattern: &RoutePattern,
    rules: SiteRules<'_>,
    named: &[(Address, String)],
) -> Option<(Address, String)> {
    let content = named.iter().find(|(address, _)| pattern.covers(address));
    let redirect = || {
        rules.redirects.declared().iter().find_map(|redirect| {
            let like = pattern.like(redirect.from().segments());
            let covered = redirect.covers(&like.key());
            covered.then(|| (like, "is redirected (`redirects`)".to_owned()))
        })
    };
    let reserved = || {
        let addresses = Addresses::new(rules.permalinks, rules.types, rules.taxonomies, rules.zone);
        let (address, reserved) = pattern.reserved(&addresses)?;
        Some((address, reserved_words(&reserved)))
    };
    content
        .map(|(address, what)| (address.clone(), format!("is {what}")))
        .or_else(redirect)
        .or_else(reserved)
}

/// The routes among `routes` that visitors of `site` never get to, as `index` has something else at
/// their one address. A route with named segments is not among them, as it answers other addresses;
/// [`check_addresses`] tells of those too.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn hidden_routes(
    routes: &Routes,
    index: &impl ContentIndex,
    site: &SiteConfiguration,
) -> Result<Vec<Route>, IndexError> {
    let fixed = own(routes).filter_map(|(route, pattern)| Some((route, pattern.fixed()?)));
    let hidden = fixed.map(|(route, address)| {
        let key = address.key();
        let written = site.discovery_files().at(address.segments()).is_some();
        let declared = written || site.redirects().covering(&key).is_some();
        let target = index.by_address(&key);
        target.and_then(|target| {
            let redirect = index.redirect(&key);
            redirect.map(|redirect| {
                let taken = declared || target.is_some() || redirect.is_some();
                taken.then(|| route.clone())
            })
        })
    });
    hidden.filter_map(Result::transpose).collect()
}

/// Checks that the `theme` which the configuration `file` names can show the site that has the packages
/// `installed`: the problem if it cannot, or a notice when there are themes and none is named.
#[must_use]
pub fn check_site(
    file: &Path,
    theme: Option<&ExtensionId>,
    installed: &InstalledExtensions,
) -> (Option<Problem>, Option<Notice>) {
    let manifests = || installed.loaded.iter().map(CheckedPackage::manifest);
    let themes: Vec<String> = manifests()
        .filter(|manifest| manifest.kind == ExtensionKind::Theme)
        .map(|manifest| format!("`{}`", manifest.id()))
        .collect();
    let Some(theme) = theme else {
        let notice = themes.first().map(|first| Notice {
            code: NoticeCode::ThemeNotChosen,
            file: file.to_owned(),
            message: "no theme is chosen, so the site is shown on the built-in pages".to_owned(),
            help: format!(
                "write `theme = {}` under `[site]`; installed: {}",
                first.replace('`', "\""),
                themes.join(", ")
            ),
        });
        return (None, notice);
    };
    let choice = if themes.is_empty() {
        "install it with `whisper extension install`, or delete `theme`".to_owned()
    } else {
        format!(
            "install it, or choose one that is installed: {}",
            themes.join(", ")
        )
    };
    let problem = NotShown::of(theme, manifests(), &installed.refused).map(|why| {
        let (code, what, help) = match why {
            NotShown::NotInstalled => (ProblemCode::ThemeNotInstalled, "is not installed", choice),
            NotShown::NotATheme => (
                ProblemCode::ThemeNotATheme,
                "is a plugin, which cannot show a site",
                choice,
            ),
            NotShown::Refused => (
                ProblemCode::ThemeRefused,
                "cannot be loaded",
                "correct the problems of its package, or choose another theme".to_owned(),
            ),
        };
        let place = format!("{EXTENSIONS_DIRECTORY}/{theme}");
        let mut refused = installed.refused.iter().filter(|one| one.place == place);
        let parent = refused.find_map(|one| one.parent.as_ref());
        let what = parent.map_or_else(
            || what.to_owned(),
            |parent| format!("cannot be shown with its parent `{parent}`"),
        );
        Problem::new(code, file, format!("the theme `{theme}` {what}"))
            .setting("site.theme")
            .help(Some(help))
    });
    (problem, None)
}

/// The problems of the `order` of plugins that the configuration `file` has: each name of something
/// that is not among the packages `installed`, or that is a theme
/// (specs/026-plugin-response-proposals FR-020).
#[must_use]
pub fn check_order(
    file: &Path,
    order: &PluginOrder,
    installed: &InstalledExtensions,
) -> Vec<Problem> {
    let problem = |(at, name): (usize, &ExtensionId)| {
        let place = format!("{EXTENSIONS_DIRECTORY}/{name}");
        let mut manifests = installed.loaded.iter().map(CheckedPackage::manifest);
        let (code, what, help) = match manifests.find(|manifest| manifest.id() == name) {
            Some(manifest) if manifest.kind == ExtensionKind::Plugin => return None,
            // Its own problems are reported.
            None if installed.refused.iter().any(|one| one.place == place) => return None,
            Some(_) => (
                ProblemCode::NotAPlugin,
                "is a theme, which handles no events",
                "delete its name",
            ),
            None => (
                ProblemCode::PluginNotInstalled,
                "is not installed",
                "install it with `whisper extension install`, or delete its name",
            ),
        };
        let problem = Problem::new(
            code,
            file,
            format!("`{name}` in `site.plugin_order` {what}"),
        );
        Some(
            problem
                .setting(format!("site.plugin_order[{at}]"))
                .help(Some(help.to_owned())),
        )
    };
    order
        .names()
        .iter()
        .enumerate()
        .filter_map(problem)
        .collect()
}

/// A notice for each template of the `theme` that shows a component which is none of the site's `components`. The
/// packages `installed` are in the repository at `top`.
#[must_use]
pub fn unused_forms(
    top: &Path,
    theme: Option<&ExtensionId>,
    installed: &InstalledExtensions,
    components: &Components,
) -> Vec<Notice> {
    let Some(theme) = theme else {
        return Vec::new();
    };
    let child = { installed.children.iter() }.find(|child| child.child.0 == *theme);
    let forms: Vec<(TemplateName, &ExtensionId)> = child.map_or_else(
        || {
            let mut packages = installed.loaded.iter();
            let package = packages.find(|one| one.manifest().id() == theme);
            let paths = package.into_iter().flat_map(|one| one.files().iter());
            paths
                .filter_map(|(path, _)| Some((TemplateName::of(path)?, theme)))
                .collect()
        },
        |child| {
            let all = child.origins.iter();
            all.map(|(name, (), of)| (name.clone(), child.theme_of(of)))
                .collect()
        },
    );
    let notice = |(name, of): (TemplateName, &ExtensionId)| {
        let tag = shown_by(&name)?;
        let is_there = matches!(components.find(&tag), Found::Component(..));
        let near = suggestion(tag.as_str(), components.tags().map(ComponentTag::as_str));
        let near = near.map_or_default(|near| format!("did you mean `{near}`? "));
        let place = format!("{EXTENSIONS_DIRECTORY}/{of}/{}", name.file());
        let file = { place.split('/') }.fold(top.to_owned(), |path, part| path.join(part));
        (!is_there).then(|| Notice {
            code: NoticeCode::ComponentFormNotUsed,
            file,
            message: format!(
                "the site has no component `<{tag}>`, so nothing is shown by this template"
            ),
            help: format!(
                "{near}install the plugin that has it, or leave the template for sites that do"
            ),
        })
    };
    forms.into_iter().filter_map(notice).collect()
}

/// A notice for the galleries, and one for the attachments, that items of `content` have and that no template of
/// the site's `theme` names. The packages `installed` are in the repository at `top`. A theme without templates
/// gets none, as nobody can see what its code reads (specs/037-media-references research R12).
#[must_use]
pub fn media_not_shown(
    top: &Path,
    theme: Option<&ExtensionId>,
    installed: &InstalledExtensions,
    content: &CheckedContent,
) -> Vec<Notice> {
    let Some(theme) = theme else {
        return Vec::new();
    };
    let child = { installed.children.iter() }.find(|child| child.child.0 == *theme);
    let own = { installed.loaded.iter() }.find(|one| one.manifest().id() == theme);
    let never = child.map_or_else(
        || own.map_or_default(CheckedPackage::never_named),
        |child| child.never_named.as_slice(),
    );
    let place = format!("{EXTENSIONS_DIRECTORY}/{theme}/{}", PackagePath::MANIFEST);
    let file = { place.split('/') }.fold(top.to_owned(), |path, part| path.join(part));
    let notice = |list: &&'static str| {
        let has = |item: &&ContentItem| {
            let details = item.details();
            let media = match *list {
                "gallery" => details.gallery.media(),
                _ => details.attachments.media(),
            };
            !media.is_empty()
        };
        let mut items = content.set.items().filter(has);
        let first = items.next()?.id();
        let others = match items.count() {
            0 => String::new(),
            1 => " and one other item".to_owned(),
            more => format!(" and {more} other items"),
        };
        let has = if others.is_empty() { "has" } else { "have" };
        let what = if *list == "gallery" {
            "a gallery"
        } else {
            "attachments"
        };
        Some(Notice {
            code: NoticeCode::MediaNotShown,
            file: file.clone(),
            message: format!(
                "`{first}`{others} {has} {what}, and no template of the theme `{theme}` names `{list}`, so \
                 visitors do not see it"
            ),
            help: format!(
                "show `item.{list}` in a template (docs/guide/templates.md), choose another theme, or put the \
                 media into the text; if the theme's code gives them another name, nothing is wrong"
            ),
        })
    };
    never.iter().filter_map(notice).collect()
}

/// A notice for each plugin among `installed` that `policy` lets propose, and of which the `theme` of
/// the site accepts nothing, or no script though it may add some
/// (specs/026-plugin-response-proposals FR-033).
#[must_use]
pub fn never_accepted(
    file: &Path,
    theme: Option<&ExtensionId>,
    installed: &InstalledExtensions,
    policy: &PolicySet,
) -> Vec<Notice> {
    let active = theme.and_then(|theme| Showing::of(theme, installed).zip(Some(theme)));
    let Some((Showing { accepts: rules, .. }, theme)) = active else {
        return Vec::new();
    };
    let notice = |plugin: &Manifest| {
        let granted = policy.granted(plugin.id());
        let may = |capability| {
            granted.contains(&capability) && plugin.capabilities.contains_key(&capability)
        };
        let what = if may(Capability::ProposeResponses) && rules.never_anything() {
            "nothing of what"
        } else if may(Capability::AddScripts) && rules.never_scripts() {
            "none of the scripts that"
        } else {
            return None;
        };
        let plugin = plugin.id();
        Some(Notice {
            code: NoticeCode::NeverAccepted,
            file: file.to_owned(),
            message: format!("the theme `{theme}` accepts {what} the plugin `{plugin}` proposes"),
            help: format!(
                "take the grant back from `[grants.\"{plugin}\"]` in the policy, or choose \
                 another theme"
            ),
        })
    };
    let manifests = installed.loaded.iter().map(CheckedPackage::manifest);
    manifests.filter_map(notice).collect()
}
