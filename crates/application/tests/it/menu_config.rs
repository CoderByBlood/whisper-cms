//! Contract tests of `[menus]` and `[menu_locations]` (specs/034-navigation-menus
//! contracts/configuration.md).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::path::PathBuf;

use application::configuration::{Problem, SourceFile, validate_site};
use domain::configuration::SiteConfiguration;
use domain::content::{
    ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath, TypeSlug,
};
use domain::menu::{Entry, LocationName, Menu, MenuAddress, MenuName, MenuTarget};
use testkit::packages::document;

use crate::support;

/// The lines before what a test writes.
const SITE: &str = "schema = 1
[site]
title = \"Example\"
base_address = \"https://example.com/\"
[environments]
production = \"main\"
[types.recipes]
name = \"Recipes\"
[types.docs]
name = \"Docs\"
hierarchical = true
[taxonomies.cuisines]
name = \"Cuisines\"
kinds = [\"recipes\"]
";

/// The line that a test writes first.
const FIRST: u32 = 15;

fn read(toml: &str) -> Result<SiteConfiguration, Vec<Problem>> {
    validated(&format!("{SITE}{toml}"))
}

fn validated(toml: &str) -> Result<SiteConfiguration, Vec<Problem>> {
    let file = SourceFile {
        path: PathBuf::from(support::site()),
        root: document(toml),
    };
    validate_site(&file).map_err(|invalid| {
        let files = invalid.files.iter();
        let problems = files.flat_map(|(_, problems)| problems.iter().cloned());
        problems.collect()
    })
}

/// The one problem of a site: its code, setting, line, and message with its help.
fn refused(toml: &str) -> (&'static str, String, u32, String) {
    let problems = read(toml).unwrap_err();
    let [problem] = problems.as_slice() else {
        panic!("{toml}: {problems:?}");
    };
    let help = problem.help.as_deref().unwrap_or_default();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        problem.position.unwrap().line,
        format!("{} {help}", problem.message),
    )
}

/// The one problem of a menu with the entry `text`, which is an `invalid-value` or `code`.
fn entry_refused(text: &str, code: &str, setting: &str, says: &str) {
    let (found, at, line, said) = refused(&format!("[menus]\nmain = [{text}]\n"));
    assert_eq!(
        (found, at.as_str(), line),
        (code, setting, FIRST + 1),
        "{text}: {said}"
    );
    assert!(said.contains(says), "{text}: {said}");
}

fn menu(site: &SiteConfiguration) -> Menu {
    let name = MenuName::new("main").unwrap();
    site.menus().all().get(&name).unwrap().clone()
}

/// Every entry of `menu`: where it is, its label, and its target.
fn told(menu: &Menu) -> Vec<(String, Option<String>, Option<MenuTarget>)> {
    let walk = menu.walk().into_iter();
    let told = walk.map(|(place, entry): (_, &Entry)| {
        let label = entry.label().map(|label| label.as_str().to_owned());
        (place.to_string(), label, entry.target().cloned())
    });
    told.collect()
}

fn item(kind: ContentKind, path: &str) -> MenuTarget {
    MenuTarget::Item(ContentId::new(kind, ContentPath::new(path).unwrap()))
}

fn custom(slug: &str) -> ContentKind {
    ContentKind::Custom(TypeSlug::new(slug).unwrap())
}

const EVERYTHING: &str = "[menus]
main = [{ front_page = true, label = \"Home\" }, { item = \"pages/about\", below = [{ item = \"posts/2026/hello\" }, { item = \"recipes/soup\", label = \"Soup\" }] }, { term = \"categories:boats/sail\" }, { term = \"cuisines:thai\" }, { listing = \"posts\" }, { listing = \"docs\" }, { address = \"/cart?a=1#b\", label = \"Cart\" }]
other = []
[menu_locations]
primary = \"main\"
footer = \"main\"
";

#[test]
fn a_site_has_menus_with_every_kind_of_target() {
    let site = read(EVERYTHING).unwrap();
    let term = |taxonomy: &str, path: &str| {
        let taxonomy = TaxonomySlug::new(taxonomy).unwrap();
        MenuTarget::Term(TermId::new(taxonomy, TermPath::new(path).unwrap()))
    };
    let address = MenuAddress::new("/cart?a=1#b").unwrap();
    let expected = [
        ("[0]", Some("Home"), MenuTarget::FrontPage),
        ("[1]", None, item(ContentKind::Page, "about")),
        ("[1].below[0]", None, item(ContentKind::Post, "2026/hello")),
        (
            "[1].below[1]",
            Some("Soup"),
            item(custom("recipes"), "soup"),
        ),
        ("[2]", None, term("categories", "boats/sail")),
        ("[3]", None, term("cuisines", "thai")),
        ("[4]", None, MenuTarget::Listing(ContentKind::Post)),
        ("[5]", None, MenuTarget::Listing(custom("docs"))),
        ("[6]", Some("Cart"), MenuTarget::Address(address)),
    ];
    let expected = expected
        .map(|(place, label, target)| (place.to_owned(), label.map(str::to_owned), Some(target)));
    assert_eq!(told(&menu(&site)), expected);
    // A menu may be empty and assigned nowhere, and one may be at two places.
    assert_eq!(site.menus().all().len(), 2);
    for location in ["primary", "footer"] {
        let location = LocationName::new(location).unwrap();
        assert_eq!(site.menus().at(&location), Some(&menu(&site)));
    }
}

#[test]
fn a_site_without_menus_is_as_before() {
    let plain = read("").unwrap();
    assert!(plain.menus().all().is_empty());
    let empty = read("[menus]\n[menu_locations]\n").unwrap();
    assert_eq!(empty.fingerprint(), plain.fingerprint());
    assert_ne!(read(EVERYTHING).unwrap().fingerprint(), plain.fingerprint());
}

#[test]
fn entries_can_be_written_as_tables() {
    let tables = "[[menus.main]]\nlabel = \"More\"\n[[menus.main.below]]\nitem = \"pages/about\"\n";
    let line = "[menus]\nmain = [{ label = \"More\", below = [{ item = \"pages/about\" }] }]\n";
    let [tables, line] = [tables, line].map(|text| menu(&read(text).unwrap()));
    assert_eq!(tables, line);
}

#[test]
fn an_entry_leads_to_one_target() {
    let two = "{ item = \"pages/about\", listing = \"posts\" }";
    entry_refused(
        two,
        "invalid-value",
        "menus.main[0]",
        "`item` and `listing`",
    );
    let none = "{ label = \"A\" }";
    entry_refused(
        none,
        "invalid-value",
        "menus.main[0]",
        "neither a target nor",
    );
    let empty = "{ label = \"A\", below = [] }";
    entry_refused(
        empty,
        "invalid-value",
        "menus.main[0]",
        "neither a target nor",
    );
    let unnamed = "{ below = [{ listing = \"posts\" }] }";
    entry_refused(unnamed, "invalid-value", "menus.main[0]", "needs a `label`");
    let address = "{ label = \"A\", below = [{ address = \"/a\" }] }";
    let place = "menus.main[0].below[0]";
    entry_refused(address, "invalid-value", place, "an address has no name");
}

#[test]
fn every_wrong_value_is_told_at_its_place_with_what_to_do() {
    let invalid = "invalid-value";
    for (key, value, code, says) in [
        ("label", "1", "wrong-type", "must be a string"),
        ("label", "\"\"", invalid, "must not be empty"),
        (
            "front_page",
            "false",
            invalid,
            "must be `true`, or left out",
        ),
        ("front_page", "\"yes\"", "wrong-type", "must be a boolean"),
        ("item", "1", "wrong-type", "must be a string"),
        ("item", "\"about\"", invalid, "such as `pages/about`"),
        (
            "item",
            "\"content/pages/about\"",
            invalid,
            "below `content/`",
        ),
        ("item", "\"pages/about.md\"", invalid, "without `.md`"),
        ("item", "\"pages/../about\"", invalid, "plain relative path"),
        ("item", "\"page/about\"", invalid, "did you mean `pages`?"),
        ("item", "\"x/about\"", invalid, "declare it in `[types.x]`"),
        ("term", "1", "wrong-type", "must be a string"),
        (
            "term",
            "\"boats\"",
            invalid,
            "such as `categories:boats/sail`",
        ),
        ("term", "\"categories:Boats\"", invalid, "must be lowercase"),
        (
            "term",
            "\"category:boats\"",
            invalid,
            "did you mean `categories`?",
        ),
        (
            "term",
            "\"x:boats\"",
            invalid,
            "declare it in `[taxonomies.x]`",
        ),
        (
            "term",
            "\"A B:boats\"",
            invalid,
            "which the site does not have",
        ),
        ("listing", "1", "wrong-type", "must be a string"),
        ("listing", "\"pages\"", invalid, "which have no listing"),
        ("listing", "\"recipe\"", invalid, "did you mean `recipes`?"),
        ("address", "1", "wrong-type", "must be a string"),
        (
            "address",
            "\"javascript:alert(1)\"",
            invalid,
            "`mailto:`, or `tel:`",
        ),
        (
            "address",
            "\"https://a:b@example.org/\"",
            invalid,
            "without a user name",
        ),
        ("below", "1", "wrong-type", "must be a list of entries"),
        ("target", "1", "unknown-setting", "an entry has a `label`"),
    ] {
        let label = if key == "label" {
            ""
        } else {
            "label = \"A\", "
        };
        let entry = format!("{{ {label}{key} = {value} }}");
        entry_refused(&entry, code, &format!("menus.main[0].{key}"), says);
    }
    let long = format!("{{ label = \"{}\", listing = \"posts\" }}", "é".repeat(201));
    entry_refused(
        &long,
        invalid,
        "menus.main[0].label",
        "at most 200 characters",
    );
    entry_refused("1", "wrong-type", "menus.main[0]", "must be a table");
}

#[test]
fn each_problem_is_told_and_only_once() {
    let problems = read(
        "[menus]\nmain = [{ label = 1 }, { listing = \"posts\" }, { item = \"x\", below = [{ term = \"y\" }] }]\n",
    );
    let problems = problems.unwrap_err();
    let settings: Vec<_> = { problems.iter() }
        .filter_map(|one| one.setting.as_deref())
        .collect();
    assert_eq!(
        settings,
        [
            "menus.main[0].label",
            "menus.main[2].item",
            "menus.main[2].below[0].term"
        ]
    );
}

#[test]
fn menus_have_their_limits() {
    let deep = |levels: usize| {
        let begin = "{ label = \"a\", below = [".repeat(levels - 1);
        let end = "] }".repeat(levels - 1);
        format!("{begin}{{ listing = \"posts\" }}{end}")
    };
    assert!(read(&format!("[menus]\nmain = [{}]\n", deep(5))).is_ok());
    let place = format!("menus.main[0]{}.below", ".below[0]".repeat(4));
    entry_refused(&deep(6), "invalid-value", &place, "below level 5");
    // However deep it is, that is all that is told.
    entry_refused(&deep(40), "invalid-value", &place, "move these entries up");
    let many = |count: usize| vec!["{ listing = \"posts\" }"; count].join(", ");
    assert!(read(&format!("[menus]\nmain = [{}]\n", many(500))).is_ok());
    entry_refused(
        &many(501),
        "invalid-value",
        "menus.main",
        "at most 500 entries",
    );
    let menus = |count: usize| -> String {
        let all = (0..count).map(|at| format!("m{at} = []\n"));
        std::iter::once("[menus]\n".to_owned()).chain(all).collect()
    };
    assert!(read(&menus(32)).is_ok());
    let (code, setting, _, said) = refused(&menus(33));
    assert_eq!((code, setting.as_str()), ("invalid-value", "menus"));
    assert!(said.contains("at most 32 entries"), "{said}");
}

#[test]
fn names_and_assignments_are_checked() {
    let one = |toml: &str, code: &str, setting: &str, line: u32, says: &str| {
        let (found, at, on, said) = refused(toml);
        assert_eq!(
            (found, at.as_str(), on),
            (code, setting, FIRST + line),
            "{said}"
        );
        assert!(said.contains(says), "{said}");
    };
    one(
        "[menus]\nMain = []\n",
        "invalid-value",
        "menus.Main",
        1,
        "starting with a letter",
    );
    let locations = |line: &str| format!("[menus]\nmain = []\n[menu_locations]\n{line}\n");
    let at = |line: &str, code: &str, setting: &str, says: &str| {
        one(&locations(line), code, setting, 3, says);
    };
    at(
        "primary = \"mian\"",
        "unknown-menu",
        "menu_locations.primary",
        "did you mean `main`?",
    );
    at(
        "primary = \"x\"",
        "unknown-menu",
        "menu_locations.primary",
        "`[[menus.x]]`",
    );
    at(
        "primary = \"A B\"",
        "invalid-value",
        "menu_locations.primary",
        "starting with a letter",
    );
    at(
        "primary = 1",
        "wrong-type",
        "menu_locations.primary",
        "must be the name of a menu",
    );
    at(
        "side-bar = \"main\"",
        "invalid-value",
        "menu_locations.side-bar",
        "digits, and `_`",
    );
    for name in ["menus", "menu_locations"] {
        let toml = SITE.replacen("schema = 1\n", &format!("schema = 1\n{name} = 1\n"), 1);
        let problems = validated(&toml).unwrap_err();
        let [problem] = problems.as_slice() else {
            panic!("{name}: {problems:?}");
        };
        assert_eq!(problem.code.as_str(), "wrong-type");
        assert_eq!(problem.setting.as_deref(), Some(name));
        assert_eq!(problem.position.map(|at| at.line), Some(2));
    }
}

#[test]
fn what_names_a_type_or_taxonomy_with_a_problem_is_left_alone() {
    let toml = "[types.Bad]\nname = \"Bad\"\n[taxonomies.Bad]\nname = \"Bad\"\nkinds = [\"posts\"]\n\
                [menus]\nmain = [{ item = \"Bad/x\" }, { listing = \"Bad\" }, { term = \"x:y\" }]\n";
    let problems = read(toml).unwrap_err();
    let settings: Vec<_> = { problems.iter() }
        .filter_map(|one| one.setting.as_deref())
        .collect();
    assert!(settings.contains(&"types.Bad"), "{settings:?}");
    assert!(settings.contains(&"taxonomies.Bad"), "{settings:?}");
    assert!(
        !settings.iter().any(|one| one.starts_with("menus")),
        "{settings:?}"
    );
    // The menu of a location is there, though something is wrong in it.
    let toml = "[menus]\nmain = [{ item = \"x\" }]\n[menu_locations]\nprimary = \"main\"\n";
    let (_, setting, _, _) = refused(toml);
    assert_eq!(setting, "menus.main[0].item");
}
