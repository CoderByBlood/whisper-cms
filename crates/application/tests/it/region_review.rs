//! Contract tests of what an owner is told of the widgets in the regions of a site
//! (specs/035-theme-regions-widgets contracts/configuration.md, contracts/whisper-cli.md; US6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::content::SiteRules;
use application::extensions::{InstalledExtensions, check_installed};
use application::index::{IndexError, IndexStore as _};
use application::regions::{
    ListedRegion, RegionError, Seen, WhyNotShown, list_regions, not_shown, review_regions,
};
use application::visibility::ListError;
use domain::extension::{Capability, Need};
use domain::policy::{Grants, PolicySet};
use domain::repository::CommitId;
use testkit::fakes::{FakeIndexStore, FakeMarkup, FakePackageFiles};
use testkit::packages::{Package, modules};

use crate::history::of_another_program;
use crate::menu_review::{Checked, FILE, NOW, checked, moment};
use crate::nth::Nth;
use crate::redirect_report::FailingStore;
use crate::support::packages::{Shop, extension, module, policy, signed};

const TOP: &str = "/site/extensions";
const THEMED: &str = "theme = \"acme/plain\"\n";
const SIDEBAR: &str = "[templates.regions.sidebar]\ndescription = \"Beside\"\n";

/// The packages of a site, and its policy.
struct Plugins {
    installed: InstalledExtensions,
    policy: PolicySet,
}

/// The theme `acme/plain` that says `more`, the plugin `acme/shop` that offers `offers`, the same as `acme/mute`
/// that may not propose, and `acme/broken`, which does not pass the checks.
fn installed(more: &str) -> Plugins {
    let offers = "[widgets.offers]\ndescription = \"The offers\"\n";
    let plugin = |id: &str| {
        Package::plugin(id, "1.0.0")
            .requesting(Capability::ProposeResponses, Need::Optional)
            .stating(offers)
    };
    let packages = [
        (
            "acme/plain",
            Package::theme("acme/plain", "1.0.0").stating(more),
        ),
        ("acme/shop", plugin("acme/shop")),
        ("acme/mute", plugin("acme/mute")),
        (
            "acme/broken",
            plugin("acme/broken").stating("[nonsense]\na = 1\n"),
        ),
    ];
    let files = packages
        .into_iter()
        .fold(FakePackageFiles::default(), |files, (id, package)| {
            let package = package
                .manifest_with("\"^0.3\"", "\"^0.3.12\"")
                .with("module.wasm", &module(id));
            signed(package).add_to(files, &Path::new(TOP).join(id))
        });
    let mut shop = Shop::new(files);
    let shape = modules::answering_shape();
    shop.modules = shop.modules.shaping(&module("acme/plain"), shape);
    let grants = Grants::new(extension("acme/shop"), vec![Capability::ProposeResponses]);
    let policy = policy(&[("acme", &[1])])
        .with_grants(vec![grants.unwrap()])
        .unwrap();
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&policy));
    assert_eq!(installed.loaded.len(), 3, "{:?}", installed.refused);
    assert_eq!(installed.refused.len(), 1);
    Plugins { installed, policy }
}

/// What `whisper validate` says of the widgets of `checked`: the problems, and what else is worth knowing.
fn told(checked: &Checked, plugins: &Plugins) -> (Vec<String>, Vec<String>) {
    let (problems, notices) = review_regions(
        Path::new(FILE),
        &checked.site,
        (&plugins.installed, Some(&plugins.policy)),
        &checked.content,
        &FakeMarkup,
        moment(NOW),
    );
    let problems = problems.into_iter().map(|problem| {
        assert_eq!(problem.file, Path::new(FILE));
        let setting = problem.setting.unwrap();
        assert!(problem.message.contains(&setting), "{}", problem.message);
        let help = problem.help.unwrap();
        format!("{} {} ({help})", problem.code, problem.message)
    });
    let notices = notices.into_iter().map(|notice| {
        assert_eq!(notice.file, Path::new(FILE));
        format!("{} {} ({})", notice.code, notice.message, notice.help)
    });
    (problems.collect(), notices.collect())
}

/// The settings of a sidebar with `widgets`.
fn sidebar(widgets: &[&str]) -> String {
    let widgets: Vec<_> = widgets.iter().map(|one| format!("{{ {one} }}")).collect();
    format!("[regions]\nsidebar = [{}]\n", widgets.join(", "))
}

/// Widgets that something is wrong with.
const WRONG: [&str; 8] = [
    "widget = \"recent-posts\", term = \"categories:boat\"",
    "widget = \"recent-posts\", term = \"tags:zzz\"",
    "widget = \"html\", html = \"<script>a()</script>\"",
    "widget = \"html\", html = \"Text and <b\"",
    "widget = \"html\", html = \" \"",
    "widget = \"acme/shp:offers\"",
    "widget = \"acme/shop:offer\"",
    "widget = \"zzz/zzz:zzz\"",
];

#[test]
fn what_is_not_there_or_not_permitted_is_an_error_with_its_place_and_what_was_meant() {
    let until = "until then the widget is not shown";
    let expected = [
        "unknown-term `regions.sidebar[0].term` is `categories:boat`, but the site has no such term (did you \
         mean `categories:boats`?)"
            .to_owned(),
        format!(
            "unknown-term `regions.sidebar[1].term` is `tags:zzz`, but the site has no such term (add the \
             term, or take `term` away; {until})"
        ),
        "widget-html `regions.sidebar[2].html` is not shown: `<script>` is never permitted (remove it)"
            .to_owned(),
        "widget-html `regions.sidebar[3].html` is not shown: it has something that content of the site may \
         not have, or a tag that does not end (write only what content may have, or permit it in `[html]` \
         of `site.toml`)"
            .to_owned(),
        "widget-html `regions.sidebar[4].html` is not shown: there is nothing in it (write something, or take \
         the widget away)"
            .to_owned(),
        "unknown-widget `regions.sidebar[5].widget` is `acme/shp:offers`, but no plugin `acme/shp` is \
         installed (did you mean `acme/shop:offers`?)"
            .to_owned(),
        "unknown-widget `regions.sidebar[6].widget` is `acme/shop:offer`, but the extension `acme/shop` \
         offers no such widget (did you mean `acme/shop:offers`?)"
            .to_owned(),
        "unknown-widget `regions.sidebar[7].widget` is `zzz/zzz:zzz`, but no plugin `zzz/zzz` is installed \
         (install a plugin that offers it, or take the widget away; until then it is not shown)"
            .to_owned(),
    ];
    let plugins = installed(SIDEBAR);
    let wrong = sidebar(&WRONG);
    let (problems, notices) = told(&checked((THEMED, "", &wrong), &[]), &plugins);
    assert_eq!(problems, expected);
    assert_eq!(notices, [""; 0]);
    // Without a theme they are wrong too, and one line tells that nothing is shown.
    let (problems, notices) = told(&checked(("", "", &wrong), &[]), &plugins);
    assert_eq!(problems, expected);
    assert_eq!(
        notices,
        [
            "region-not-in-theme `regions.sidebar` has widgets, but the built-in pages have no regions \
             (choose a theme that has it; until then its widgets are kept and shown nowhere)"
        ]
    );
}

/// A file that is there with a problem of its own, and a package with one, are told of once.
#[test]
fn what_has_problems_of_its_own_is_not_missing() {
    let files = [(
        "content/taxonomies/categories.toml",
        "[[terms]]\npath = 3\n",
    )];
    let widgets = sidebar(&[
        "widget = \"recent-posts\", term = \"categories:boats\"",
        "widget = \"acme/broken:offers\"",
    ]);
    let checked = checked((THEMED, "", &widgets), &files);
    assert_eq!(checked.content.invalid.as_ref().unwrap().files.len(), 1);
    let (problems, notices) = told(&checked, &installed(SIDEBAR));
    assert_eq!(problems, [""; 0]);
    assert_eq!(notices, [""; 0]);
}

const OFF: &str = "[search]\nenabled = false\n";
const MENUS: &str =
    "[menus]\nhidden = [{ item = \"posts/b\" }]\nseen = [{ item = \"pages/about\" }]\n";

/// Widgets that visitors do not see on a site with [`OFF`] and [`MENUS`], and why.
const HIDDEN: [(&str, &str, WhyNotShown); 8] = [
    (
        "recent-posts",
        "type = \"recipes\"",
        WhyNotShown::NothingToList,
    ),
    (
        "recent-posts",
        "term = \"categories:boats\"",
        WhyNotShown::NothingToList,
    ),
    ("categories", "counts = true", WhyNotShown::NothingToList),
    (
        "tag-cloud",
        "taxonomy = \"categories\"",
        WhyNotShown::NothingToList,
    ),
    ("search", "title = \"Find\"", WhyNotShown::NoSearch),
    ("menu", "menu = \"hidden\"", WhyNotShown::EmptyMenu),
    ("acme/mute:offers", "title = \"\"", WhyNotShown::NotGranted),
    ("html", "html = \"<b>No</b\"", WhyNotShown::Html),
];

/// Widgets that visitors see there.
const SEEN: [&str; 6] = [
    "widget = \"recent-posts\"",
    "widget = \"recent-posts\", term = \"tags:open\"",
    "widget = \"tag-cloud\"",
    "widget = \"archives\"",
    "widget = \"menu\", menu = \"seen\"",
    "widget = \"acme/shop:offers\"",
];

/// The settings of a sidebar with [`HIDDEN`] and then [`SEEN`].
fn every() -> String {
    let hidden = HIDDEN.map(|(widget, more, _)| format!("widget = \"{widget}\", {more}"));
    let all: Vec<&str> = hidden.iter().map(String::as_str).chain(SEEN).collect();
    format!("{MENUS}{}", sidebar(&all))
}

#[test]
fn what_visitors_do_not_see_is_worth_a_notice_with_the_reason() {
    let checked = checked((THEMED, OFF, &every()), &[]);
    let (problems, notices) = told(&checked, &installed(SIDEBAR));
    assert_eq!(problems.len(), 1, "{problems:?}");
    let expected = HIDDEN.iter().enumerate();
    let expected = expected.filter(|(_, (.., why))| *why != WhyNotShown::Html);
    let expected: Vec<_> = expected
        .map(|(at, (widget, _, why))| {
            let help = match why {
                WhyNotShown::NoSearch => "switch the search on in `[search]`, or take the widget away",
                WhyNotShown::EmptyMenu => {
                    "add an entry that visitors see to the menu, or take the widget away"
                }
                WhyNotShown::NotGranted => {
                    "grant `propose-responses` to the plugin in the policy, or take the widget away"
                }
                _ => "nothing needs to be done: it is shown as soon as there is something in it",
            };
            format!(
                "hidden-widget `regions.sidebar[{at}].widget` is `{widget}`, which visitors do not see: {why} \
                 ({help})"
            )
        })
        .collect();
    assert_eq!(notices, expected);
}

#[test]
fn a_site_whose_posts_are_all_hidden_has_nothing_to_list() {
    let draft = |path| {
        (
            path,
            "---\ntitle: Gone\nauthor: ana\nstatus: draft\n---\nText.\n",
        )
    };
    let widgets = sidebar(&["widget = \"archives\"", "widget = \"tag-cloud\""]);
    let checked = checked((THEMED, "", &widgets), &[draft("content/posts/a.md")]);
    let (_, notices) = told(&checked, &installed(SIDEBAR));
    assert_eq!(notices.len(), 2, "{notices:?}");
    let why = WhyNotShown::NothingToList.to_string();
    assert!(notices.iter().all(|notice| notice.contains(&why)));
}

#[test]
fn an_owner_is_told_of_regions_and_plugins_that_the_theme_does_not_show() {
    let toml = "[regions]\nsidebar = [{ widget = \"acme/shop:offers\" }]\n\
                footer = [{ widget = \"menu\", menu = \"m\" }]\nempty = []\n[menus]\nm = []\n";
    let themed = checked((THEMED, "", toml), &[]);
    let refusing = format!("[accepts]\nwidgets = false\n{SIDEBAR}");
    let (problems, notices) = told(&themed, &installed(&refusing));
    assert_eq!(problems, [""; 0]);
    assert_eq!(
        notices,
        [
            "region-not-in-theme `regions.footer` has widgets, but the theme acme/plain has no such region \
             (place them in one of these: `sidebar`)",
            "hidden-widget `regions.sidebar[0].widget` is `acme/shop:offers`, which visitors do not see: the \
             theme refuses widgets of plugins (choose a theme that accepts them, or take the widget away)",
        ]
    );
    let regions = listed(&themed, &installed(&refusing), Some("sidebar")).unwrap();
    let refused = ["acme/shop:offers -: discarded"];
    assert_eq!(lines(regions.first().unwrap()), refused);
    let (_, notices) = told(&themed, &installed(""));
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(
        notices
            .iter()
            .all(|notice| notice.starts_with("region-not-in-theme "))
    );
    // A theme with problems is told of elsewhere, and what it would show is not known.
    let other = checked(("theme = \"acme/broken\"\n", "", toml), &[]);
    let (_, notices) = told(&other, &installed(""));
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices.concat().contains("the menu shows nothing"));
}

/// The regions of `checked`, or the one called `only`.
fn listed(
    checked: &Checked,
    plugins: &Plugins,
    only: Option<&str>,
) -> Result<Vec<ListedRegion>, RegionError> {
    let both = (&plugins.installed, Some(&plugins.policy));
    let asked = (moment(NOW), only);
    let index = FailingStore {
        store: &checked.index,
        left: usize::MAX,
    };
    list_regions(
        &index,
        &checked.commit,
        (&checked.site, SiteRules::of(&checked.site)),
        both,
        &FakeMarkup,
        asked,
    )
}

/// A line for each widget of `region`.
fn lines(region: &ListedRegion) -> Vec<String> {
    let widgets = region.widgets.iter().map(|widget| {
        let title = widget.title.as_deref().unwrap_or("-");
        let seen = match widget.seen {
            Seen::Now(links) => links.map_or_else(|| "seen".to_owned(), |links| links.to_string()),
            Seen::EachPage => "each page".to_owned(),
            Seen::LeftOut(why) => why.as_str().to_owned(),
        };
        format!("{} {title}: {seen}", widget.widget)
    });
    widgets.collect()
}

#[test]
fn every_widget_is_listed_with_what_visitors_see_or_why_not() {
    let html = "footer = [{ widget = \"html\", html = \"<p>Hi</p>\" }, { widget = \"search\" }, \
                { widget = \"recent-posts\", term = \"tags:zzz\" }, { widget = \"acme/broken:offers\" }, \
                { widget = \"acme/shop:zzz\" }, { widget = \"zzz/zzz:zzz\" }]\n";
    let toml = every() + html;
    let checked = checked((THEMED, OFF, &toml), &[]);
    let plugins = installed(&format!(
        "[templates.regions.aside]\ndescription = \"Empty\"\n{SIDEBAR}"
    ));
    let regions = listed(&checked, &plugins, None).unwrap();
    let names: Vec<_> = regions
        .iter()
        .map(|region| (region.name.as_str(), region.there, region.widgets.len()))
        .collect();
    let there = Some(true);
    assert_eq!(
        names,
        [
            ("aside", there, 0),
            ("sidebar", there, 14),
            ("footer", Some(false), 6)
        ]
    );
    assert_eq!(
        lines(regions.get(1).unwrap()),
        [
            "recent-posts Recipes: nothing-to-list",
            "recent-posts Recent posts: nothing-to-list",
            "categories Categories: nothing-to-list",
            "tag-cloud Categories: nothing-to-list",
            "search Find: no-search",
            "menu -: empty-menu",
            "acme/mute:offers -: not-granted",
            "html -: html",
            "recent-posts Recent posts: 1",
            "recent-posts Recent posts: 1",
            "tag-cloud Tags: 1",
            "archives Archives: 1",
            "menu -: 1",
            "acme/shop:offers -: each page",
        ]
    );
    let footer = [
        "html -: seen",
        "search Search: no-search",
        "recent-posts Recent posts: missing",
        "acme/broken:offers -: not-loaded",
        "acme/shop:zzz -: missing",
        "zzz/zzz:zzz -: missing",
    ];
    assert_eq!(lines(regions.last().unwrap()), footer);
    let broken = WhyNotShown::NotLoaded.to_string();
    assert_eq!(broken, "its plugin has problems");
    let one = listed(&checked, &plugins, Some("footer")).unwrap();
    assert_eq!(one, regions.get(2..).unwrap());
}

/// The check of the files and the command, which reads the index, never disagree.
#[test]
fn the_check_and_the_command_give_the_same_reasons() {
    let checked = checked((THEMED, OFF, &every()), &[]);
    let plugins = installed(SIDEBAR);
    let regions = listed(&checked, &plugins, None).unwrap();
    let why = regions.first().unwrap().widgets.iter();
    let why: Vec<_> = why
        .map(|widget| match widget.seen {
            Seen::LeftOut(why) => Some(why),
            _ => None,
        })
        .collect();
    let expected = HIDDEN.map(|(.., why)| Some(why));
    let seen = [None; SEEN.len()];
    assert_eq!(why, [&expected[..], &seen[..]].concat());
}

#[test]
fn a_region_a_theme_or_an_index_that_is_not_there_is_told() {
    let toml = sidebar(&["widget = \"recent-posts\""]);
    let (plugins, with) = (installed(SIDEBAR), |theme| checked((theme, "", &toml), &[]));
    let built_in = with("");
    let there = |checked: &Checked| {
        listed(checked, &plugins, None)
            .unwrap()
            .first()
            .unwrap()
            .there
    };
    assert_eq!(there(&built_in), Some(false));
    assert_eq!(there(&with("theme = \"acme/broken\"\n")), None);
    let refused = |only| {
        listed(&built_in, &plugins, Some(only))
            .unwrap_err()
            .to_string()
    };
    let lacks = "neither the site nor its theme has a region";
    assert_eq!(
        refused("sidbar"),
        format!("{lacks} `sidbar`; did you mean `sidebar`?")
    );
    assert_eq!(refused("zzz"), format!("{lacks} `zzz`"));

    let empty = Checked {
        index: FakeIndexStore::default(),
        ..with("")
    };
    let missing = ListError::Index(IndexError::Missing);
    assert_eq!(
        listed(&empty, &plugins, None),
        Err(RegionError::List(missing))
    );
    let other = Checked {
        commit: CommitId::parse(&"f".repeat(40)).unwrap(),
        ..with("")
    };
    assert!(matches!(
        listed(&other, &plugins, None),
        Err(RegionError::List(ListError::OtherCommit { .. }))
    ));
    let program = Checked {
        index: of_another_program(&with("").index),
        ..with("")
    };
    assert!(matches!(
        listed(&program, &plugins, None),
        Err(RegionError::List(ListError::OtherProgram { .. }))
    ));
}

/// Whether an installed plugin has `widget`.
fn offers(widget: &domain::widget::PluginWidget) -> bool {
    widget.to_string() == "acme/shop:offers"
}

/// What a server warns of (FR-012).
#[test]
fn what_cannot_be_shown_is_found_in_the_index() {
    let checked = checked(("", "", &sidebar(&WRONG)), &[]);
    let index = Nth::never(checked.index.open().unwrap());
    let found = not_shown(&index, &checked.site, &FakeMarkup, offers).unwrap();
    let keys = [
        "term", "term", "html", "html", "html", "widget", "widget", "widget",
    ];
    let expected = keys.iter().enumerate().map(|(at, key)| {
        let why = if *key == "html" {
            WhyNotShown::Html
        } else {
            WhyNotShown::Missing
        };
        (format!("regions.sidebar[{at}].{key}"), why)
    });
    assert_eq!(found, expected.collect::<Vec<_>>());

    let right = [&SEEN[..], &["widget = \"html\", html = \"<p>Hi</p>\""]].concat();
    let right = format!("{MENUS}{}", sidebar(&right));
    let checked = crate::menu_review::checked(("", "", &right), &[]);
    let index = Nth::never(checked.index.open().unwrap());
    assert_eq!(
        not_shown(&index, &checked.site, &FakeMarkup, offers),
        Ok(Vec::new())
    );
}

#[test]
fn a_read_that_fails_fails_the_list_and_the_search_for_what_is_wrong() {
    let toml = every();
    let checked = checked((THEMED, "", &toml), &[]);
    let plugins = installed(SIDEBAR);
    let store = |left| FailingStore {
        store: &checked.index,
        left,
    };
    let both = (&plugins.installed, Some(&plugins.policy));
    let list = |left| {
        let asked = (moment(NOW), None);
        list_regions(
            &store(left),
            &checked.commit,
            (&checked.site, SiteRules::of(&checked.site)),
            both,
            &FakeMarkup,
            asked,
        )
    };
    let failure = RegionError::List(ListError::Index(Nth::<()>::failure()));
    let failed = (0..).take_while(|left| list(*left).as_ref() == Err(&failure));
    let failed = failed.count();
    assert!(failed > 20, "{failed}");
    assert_eq!(list(failed), listed(&checked, &plugins, None));

    let wrong = |left| {
        let index = store(left).open().unwrap();
        not_shown(&index, &checked.site, &FakeMarkup, offers)
    };
    let failed = (0..).take_while(|left| wrong(*left) == Err(Nth::<()>::failure()));
    let failed = failed.count();
    // Two widgets name a term.
    assert_eq!(failed, 2);
    // The term that is not there, and the plugin that has no such widget.
    assert_eq!(wrong(failed).unwrap().len(), 2);
}
