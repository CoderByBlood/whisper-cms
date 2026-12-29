//! Contract tests of what an owner is told of the site's menus
//! (specs/034-navigation-menus contracts/configuration.md, contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{SourceFile, validate_site};
use application::content::{CheckedContent, Formats, SiteRules, check_content};
use application::extensions::{InstalledExtensions, NoticeCode, check_installed};
use application::index::{CommitContent, IndexError, IndexStore as _};
use application::menus::{ListedMenu, MenuError, list_menus, missing_targets, review_menus};
use application::visibility::ListError;
use domain::configuration::SiteConfiguration;
use domain::menu::LocationName;
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::fakes::{FakeIndexStore, FakeMarkup, FakeMetrics, FakePackageFiles};
use testkit::packages::{Package, document, modules};

use crate::history::{History, published};
use crate::menu_prepare::BOATS;
use crate::nth::Nth;
use crate::redirect_report::FailingStore;
use crate::support::packages::{Shop, granting, module, signed};
use crate::themed::{SETTINGS, post};

pub const FILE: &str = "/site/site.toml";
pub const NOW: &str = "2026-06-01T00:00:00Z";
const SITE: &str = "schema = 1\n[site]\ntitle = \"The site\"\n\
                    base_address = \"https://example.com/\"\n[environments]\nproduction = \"main\"\n";

pub fn moment(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A site with every way to be hidden, checked and indexed.
pub struct Checked {
    pub site: SiteConfiguration,
    pub content: CheckedContent,
    pub index: FakeIndexStore,
    pub commit: CommitId,
}

/// The site whose `site.toml` has `theme` within `[site]` and the tables `front` and `menus`, and that has the
/// files `more` too.
pub fn checked((theme, front, menus): (&str, &str, &str), more: &[(&str, &str)]) -> Checked {
    let site = SITE.replace("[site]\n", &format!("[site]\n{theme}"));
    let text = format!("{site}{SETTINGS}{front}");
    let page = |title: &str, fields: &str| {
        published(fields, "Text\n").replace("title = \"T\"", &format!("title = \"{title}\""))
    };
    let as_status = |text: String, status: &str| text.replace("published", status);
    let files = [
        ("pages/about", page("About", "")),
        ("pages/plans", as_status(page("Plans", ""), "draft")),
        ("pages/ours", as_status(page("Ours", ""), "private")),
        ("pages/soon", page("Soon", "date = 2026-07-01T00:00:00Z")),
        ("pages/below", page("Below", "parent = \"plans\"")),
        ("pages/later", page("Later", "parent = \"soon\"")),
        (
            "posts/b",
            as_status(post("B", 4, "tags = [\"secret\"]", "No\n"), "draft"),
        ),
        ("posts/a", post("A", 2, "tags = [\"open\"]", "Hi\n")),
    ];
    let files = files.map(|(path, text)| (format!("content/{path}.md"), text));
    let mut all = vec![
        ("site.toml", text.as_str()),
        ("content/taxonomies/categories.toml", BOATS),
    ];
    all.extend(
        files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    all.extend(more);
    let history = History::of(&[&all]);
    let site = validate_site(&SourceFile {
        path: FILE.into(),
        root: document(&format!("{text}{menus}")),
    });
    let site = site.unwrap();
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let commit = history.commits().pop().unwrap();
    let content = check_content(
        &CommitContent::new(&history.cloned(), commit.clone()),
        formats,
        &FakeMetrics::default(),
        Path::new(""),
        SiteRules::of(&site),
        None,
    );
    let index = if content.invalid.is_none() {
        history.index(&text).0
    } else {
        FakeIndexStore::default()
    };
    Checked {
        site,
        content,
        index,
        commit,
    }
}

/// The settings of a menu `main` with `entries` in the location `primary`.
fn main(entries: &str) -> String {
    format!("[menus]\nmain = [{entries}]\n[menu_locations]\nprimary = \"main\"\n")
}

/// The site's packages: the theme `acme/plain` with the table `locations`.
fn installed(locations: &str) -> InstalledExtensions {
    let package = Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.12\"")
        .stating(locations);
    let package = signed(package.with("module.wasm", &module("acme/plain")));
    let top = Path::new("/site/extensions");
    let files = package.add_to(FakePackageFiles::default(), &top.join("acme/plain"));
    let mut shop = Shop::new(files);
    let shape = modules::answering_shape();
    shop.modules = shop.modules.shaping(&module("acme/plain"), shape);
    let installed = check_installed(&shop.ports(), top, Some(&granting(&[])));
    assert_eq!(installed.loaded.len(), 1, "{:?}", installed.refused);
    installed
}

/// What `whisper validate` says of the menus of `checked`: the problems, and what else is worth knowing.
fn told(checked: &Checked, installed: &InstalledExtensions) -> (Vec<String>, Vec<String>) {
    let file = Path::new(FILE);
    let (problems, notices) = review_menus(
        file,
        &checked.site,
        installed,
        &checked.content,
        moment(NOW),
    );
    let problems = problems.into_iter().map(|problem| {
        assert_eq!(problem.file, file);
        let setting = problem.setting.unwrap();
        assert!(problem.message.contains(&setting), "{}", problem.message);
        format!("{} {setting}: {}", problem.code, problem.help.unwrap())
    });
    let notices = notices.into_iter().map(|notice| {
        assert_eq!(notice.file, file);
        assert_ne!(notice.help, "");
        format!("{}: {}", notice.code, notice.message)
    });
    (problems.collect(), notices.collect())
}

/// A site without packages.
fn none() -> InstalledExtensions {
    let shop = Shop::new(FakePackageFiles::default());
    check_installed(&shop.ports(), Path::new("/site/extensions"), None)
}

/// Entries for everything that is hidden, with the reasons in the same order.
const HIDDEN: &str = "{item = \"pages/plans\", below = [{item = \"pages/about\"}, {item = \"pages/ours\"}]}, \
    {item = \"pages/soon\"}, {item = \"pages/below\"}, {item = \"pages/later\"}, \
    {term = \"tags:secret\"}, {listing = \"recipes\"}, {label = \"More\", below = [{item = \"posts/b\"}]}";

#[test]
fn what_is_not_there_is_an_error_with_its_place_and_what_was_meant() {
    let entries = "{item = \"pages/abut\", below = [{term = \"categories:boat\"}]}, \
                   {item = \"recipes/zzz\"}, {term = \"tags:zzz\"}, {item = \"pages/about\"}";
    let (problems, notices) = told(&checked(("", "", &main(entries)), &[]), &none());
    assert_eq!(
        problems,
        [
            "unknown-item menus.main[0].item: did you mean `pages/about`?",
            "unknown-term menus.main[0].below[0].term: did you mean `categories:boats`?",
            "unknown-item menus.main[1].item: add the item, or take the entry away; until then the menu \
             is shown without it",
            "unknown-term menus.main[2].term: add the term, or take the entry away; until then the menu \
             is shown without it",
        ]
    );
    assert_eq!(notices, [""; 0]);
}

/// A file that is there with a problem of its own is told of once.
#[test]
fn what_has_problems_of_its_own_is_not_missing() {
    let entries =
        "{item = \"pages/broken\"}, {term = \"categories:boats\"}, {item = \"pages/gone\"}";
    let files = [
        ("content/pages/broken.md", "+++\nnothing\n+++\n"),
        (
            "content/taxonomies/categories.toml",
            "[[terms]]\npath = 3\n",
        ),
    ];
    let checked = checked(("", "", &main(entries)), &files);
    assert_eq!(checked.content.invalid.as_ref().unwrap().files.len(), 2);
    let (problems, _) = told(&checked, &none());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems.concat().contains("menus.main[2].item"),
        "{problems:?}"
    );
}

#[test]
fn what_visitors_do_not_see_is_worth_a_notice_with_the_reason_and_the_moment() {
    let (problems, notices) = told(&checked(("", "", &main(HIDDEN)), &[]), &none());
    assert_eq!(problems, [""; 0]);
    let sees = "visitors see it from 2026-07-01T00:00:00Z on";
    let expected = [
        ("[0].item", "pages/plans", "it is a draft".to_owned()),
        (
            "[0].below[1].item",
            "pages/ours",
            "it is private".to_owned(),
        ),
        (
            "[1].item",
            "pages/soon",
            format!("its date has not come; {sees}"),
        ),
        (
            "[2].item",
            "pages/below",
            "what is above it is hidden".to_owned(),
        ),
        (
            "[3].item",
            "pages/later",
            format!("what is above it is hidden; {sees}"),
        ),
        (
            "[4].term",
            "tags:secret",
            "there is nothing to list yet".to_owned(),
        ),
        (
            "[5].listing",
            "recipes",
            "there is nothing to list yet".to_owned(),
        ),
        ("[6].below[0].item", "posts/b", "it is a draft".to_owned()),
    ];
    let expected = expected.map(|(place, to, why)| {
        format!("hidden-menu-entry: `menus.main{place}` leads to `{to}`, which visitors do not see: {why}")
    });
    assert_eq!(notices, expected);
}

/// The listing of the posts is on the posts page, or nowhere while the front page is there without one.
#[test]
fn the_listing_of_the_posts_needs_its_page_beside_a_front_page() {
    let entries = main("{listing = \"posts\"}");
    let notices = |front: &str| {
        let checked = checked(("", front, &entries), &[]);
        told(&checked, &none()).1.len()
    };
    assert_eq!(notices(""), 0);
    assert_eq!(notices("[front_page]\npage = \"about\"\n"), 1);
    assert_eq!(
        notices("[front_page]\npage = \"about\"\nposts = \"plans\"\n"),
        1
    );
    assert_eq!(
        notices("[front_page]\npage = \"about\"\nposts = \"soon\"\n"),
        1
    );
    assert_eq!(notices("[front_page]\npage = \"plans\"\n"), 0);
}

#[test]
fn an_owner_is_told_of_menus_and_locations_that_are_not_shown() {
    let toml = "[menus]\nmain = [{front_page = true}]\nspare = [{front_page = true}]\n\
                [menu_locations]\nprimary = \"main\"\nsidebar = \"spare\"\n";
    let nowhere = "menu-not-shown: the menu `spare` is shown nowhere";
    let (_, notices) = told(&checked(("", "", toml), &[]), &none());
    let lacks = "location-not-in-theme: `menu_locations.sidebar` is `spare`, but";
    let built_in = format!("{lacks} the built-in pages have no such location");
    assert_eq!(notices, [built_in, nowhere.to_owned()]);

    let themed = checked(("theme = \"acme/plain\"\n", "", toml), &[]);
    let side = "[templates.locations.sidebar]\ndescription = \"Beside\"\n";
    let (_, notices) = told(&themed, &installed(side));
    let primary = "location-not-in-theme: `menu_locations.primary` is `main`, but the theme acme/plain \
                   has no such location, so only the built-in pages show the menu";
    let main = "menu-not-shown: the menu `main` is shown nowhere";
    assert_eq!(notices, [primary, main]);
    let (_, notices) = told(&themed, &installed(""));
    assert_eq!(notices.len(), 4, "{notices:?}");
    // A widget shows a menu too, in a region that is there.
    let widget = format!("{toml}[regions]\nbeside = [{{ widget = \"menu\", menu = \"main\" }}]\n");
    let widget = checked(("theme = \"acme/plain\"\n", "", &widget), &[]);
    let beside = "[templates.regions.beside]\ndescription = \"Beside\"\n";
    let (_, notices) = told(&widget, &installed(&format!("{side}{beside}")));
    assert_eq!(notices, [primary]);
    let (_, notices) = told(&widget, &installed(side));
    assert_eq!(notices, [primary, main]);
    // A theme with problems is told of elsewhere.
    assert_eq!(told(&themed, &none()).1, [""; 0]);
    let codes = [
        NoticeCode::HiddenMenuEntry,
        NoticeCode::MenuNotShown,
        NoticeCode::LocationNotInTheme,
    ];
    let names = codes.map(NoticeCode::as_str);
    assert_eq!(
        names,
        [
            "hidden-menu-entry",
            "menu-not-shown",
            "location-not-in-theme"
        ]
    );
}

/// The menus of `checked` at `at`, or the one called `only`.
fn listed(checked: &Checked, at: &str, only: Option<&str>) -> Result<Vec<ListedMenu>, MenuError> {
    let (index, commit) = (&checked.index, &checked.commit);
    list_menus(
        index,
        commit,
        (&checked.site, SiteRules::of(&checked.site)),
        moment(at),
        only,
    )
}

/// A line for each entry of `menu`.
fn lines(menu: &ListedMenu) -> Vec<String> {
    let entries = menu.entries.iter().map(|entry| {
        let or = |text: &Option<String>| text.clone().unwrap_or_else(|| "-".to_owned());
        let why = entry.left_out.map_or("", |why| why.as_str());
        let line = format!(
            "{} {} {} {why}",
            entry.place,
            or(&entry.label),
            or(&entry.leads_to)
        );
        line.trim_end().to_owned()
    });
    entries.collect()
}

#[test]
fn every_entry_is_listed_with_what_visitors_see_or_why_not() {
    let entries = format!(
        "{HIDDEN}, {{front_page = true}}, {{item = \"pages/gone\"}}, {{term = \"categories:gone\", \
         label = \"Gone\"}}, {{label = \"Out\", address = \"https://example.org/\"}}, \
         {{listing = \"posts\"}}, {{term = \"categories:boats\"}}"
    );
    let checked = checked(("", "", &main(&entries)), &[]);
    let menus = listed(&checked, NOW, None).unwrap();
    assert_eq!(menus.len(), 1);
    let menu = menus.first().unwrap();
    assert_eq!(menu.name.as_str(), "main");
    let locations: Vec<_> = menu.locations.iter().map(LocationName::as_str).collect();
    assert_eq!(locations, ["primary"]);
    assert_eq!(
        lines(menu),
        [
            "[0] Plans pages/plans draft",
            "[0].below[0] About /about/ below-left-out",
            "[0].below[1] Ours pages/ours private",
            "[1] Soon pages/soon scheduled",
            "[2] Below pages/below parent-hidden",
            "[3] Later pages/later parent-hidden",
            "[4] secret tags:secret unlisted",
            "[5] Recipes recipes unlisted",
            "[6] More - empty-heading",
            "[6].below[0] B posts/b draft",
            "[7] The site /",
            "[8] - pages/gone missing",
            "[9] Gone categories:gone missing",
            "[10] Out https://example.org/",
            "[11] Posts /",
            "[12] boats /category/boats/",
        ]
    );
    let soon = moment("2026-07-01T00:00:00Z");
    let from: Vec<_> = menu
        .entries
        .iter()
        .map(|entry| entry.left_out?.from())
        .collect();
    assert_eq!(
        from.get(3..7).unwrap(),
        [Some(soon), None, Some(soon), None]
    );
    // At another moment.
    let later = listed(&checked, "2026-07-01T00:00:00Z", Some("main")).unwrap();
    let later = lines(later.first().unwrap());
    assert_eq!(later.get(3).unwrap(), "[1] Soon /soon/");
    assert_eq!(later.get(5).unwrap(), "[3] Later /soon/later/");
}

/// The check of the files and the command, which reads the index, never disagree.
#[test]
fn the_check_and_the_command_give_the_same_reasons() {
    let checked = checked(("", "", &main(HIDDEN)), &[]);
    let menus = listed(&checked, NOW, None).unwrap();
    let left_out = menus.first().unwrap().entries.iter();
    let own = left_out.filter_map(|entry| Some((entry.place.to_string(), entry.left_out?)));
    let own = own.filter(|(_, why)| !["below-left-out", "empty-heading"].contains(&why.as_str()));
    let reasons: Vec<_> = own.map(|(place, why)| (place, why.to_string())).collect();
    let (_, notices) = told(&checked, &none());
    assert_eq!(notices.len(), reasons.len());
    for ((place, why), notice) in reasons.iter().zip(&notices) {
        assert!(notice.contains(&format!("`menus.main{place}.")), "{notice}");
        assert!(notice.contains(&format!(": {why}")), "{notice}: {why}");
    }
}

#[test]
fn a_menu_or_an_index_that_is_not_there_is_refused() {
    let checked = checked(("", "", &main("{front_page = true}")), &[]);
    let refused = |only| listed(&checked, NOW, Some(only)).unwrap_err().to_string();
    assert_eq!(
        refused("mian"),
        "the site has no menu `mian`; did you mean `main`?"
    );
    assert_eq!(refused("zzz"), "the site has no menu `zzz`");
    let (commit, site) = (&checked.commit, &checked.site);
    let empty = list_menus(
        &FakeIndexStore::default(),
        commit,
        (site, SiteRules::of(site)),
        moment(NOW),
        None,
    );
    let missing = MenuError::List(ListError::Index(IndexError::Missing));
    assert_eq!(empty, Err(missing));
    let other = CommitId::parse(&"f".repeat(40)).unwrap();
    let other = list_menus(
        &checked.index,
        &other,
        (site, SiteRules::of(site)),
        moment(NOW),
        None,
    );
    assert!(matches!(
        other,
        Err(MenuError::List(ListError::OtherCommit { .. }))
    ));
}

#[test]
fn a_read_that_fails_fails_the_list_and_the_search_for_missing_targets() {
    let entries = format!(
        "{HIDDEN}, {{item = \"pages/gone\"}}, {{term = \"tags:gone\"}}, {{front_page = true}}, \
         {{label = \"Out\", address = \"https://example.org/\"}}"
    );
    let checked = checked(("", "", &main(&entries)), &[]);
    let (commit, site) = (&checked.commit, &checked.site);
    let store = |left| FailingStore {
        store: &checked.index,
        left,
    };
    let list = |left| {
        list_menus(
            &store(left),
            commit,
            (site, SiteRules::of(site)),
            moment(NOW),
            None,
        )
    };
    let failure = MenuError::List(ListError::Index(Nth::<()>::failure()));
    let failed = (0..).take_while(|left| list(*left).as_ref() == Err(&failure));
    let failed = failed.count();
    // Every read failed in turn, and then none did.
    assert!(failed > 20, "{failed}");
    assert_eq!(list(failed), listed(&checked, NOW, None));

    let missing = |left| missing_targets(&store(left).open().unwrap(), site);
    let failed = (0..).take_while(|left| missing(*left) == Err(Nth::<()>::failure()));
    let failed = failed.count();
    assert!(failed > 5, "{failed}");
    assert_eq!(missing(failed).unwrap().len(), 2);
}

/// What a server warns of (FR-031).
#[test]
fn the_entries_that_lead_to_nothing_are_found_in_the_index() {
    let entries = format!(
        "{HIDDEN}, {{item = \"pages/gone\"}}, {{front_page = true, below = [{{term = \"tags:gone\"}}]}}"
    );
    let checked = checked(("", "", &main(&entries)), &[]);
    let index = checked.index.open().unwrap();
    let missing = missing_targets(&index, &checked.site).unwrap();
    let expected = [
        ("menus.main[7].item", "pages/gone"),
        ("menus.main[8].below[0].term", "tags:gone"),
    ];
    assert_eq!(
        missing,
        expected.map(|(at, to)| (at.to_owned(), to.to_owned()))
    );
}

/// A term that is described is there without items, and one that is not is there with one that visitors see.
#[test]
fn a_term_that_is_described_or_has_items_is_no_notice() {
    let entries = "{term = \"categories:boats\"}, {term = \"tags:open\"}";
    let (problems, notices) = told(&checked(("", "", &main(entries)), &[]), &none());
    assert_eq!((problems, notices), (Vec::new(), Vec::new()));
}
