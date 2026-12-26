//! docs/guide/menus.md says what is true: its menu is checked, listed, and shown, its location works in a child
//! theme, and the plugin of docs/guide/extensions.md that adds entries builds and passes its test
//! (specs/034-navigation-menus FR-033).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::child::{child, show, validated};
use crate::default_theme::test_site;
use crate::extensions::Shop;
use crate::menu_pages::{links, serve, site_with};
use crate::process::text;
use crate::site::arg;
use crate::site_repository::{Site, assert_status};
use crate::starter::{build, project};
use crate::theme_docs::{blocks, write};

const DOCS: &str = include_str!("../../../../docs/guide/menus.md");
const PLUGINS: &str = include_str!("../../../../docs/guide/extensions.md");

/// The block `name` of `kind` in the guide.
fn block(kind: &str, name: &str) -> String {
    let mut all = blocks(DOCS, kind).into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// The test site with the menu of the guide, and the draft that it names.
fn site() -> Site {
    let site = site_with(&test_site(), &format!("\n{}", block("menu", "site.toml")));
    let draft =
        "---\ntitle: How it began\nauthor: ana\nstatus: draft\nparent: about\n---\nLong ago.\n";
    site.commit("main", &[("content/pages/history.md", draft.as_bytes())]);
    site
}

#[test]
fn the_menu_of_the_guide_is_listed_and_shown_as_it_says() {
    let site = site();
    let (said, _) = validated(&site, 0);
    assert!(!said.contains("error"), "{said}");
    assert_status(&site.pull(&[]), 0);
    let commands = block("menu", "commands");
    let commands = commands
        .lines()
        .filter_map(|line| line.strip_prefix("whisper "));
    let commands: Vec<Vec<&str>> = commands.map(|line| line.split(' ').collect()).collect();
    assert_eq!(commands[0], ["validate"]);
    let outputs = commands[1..].iter().map(|args| {
        let output = site.whisper(args, &[], None);
        assert_status(&output, 0);
        text(&output.stdout)
    });
    let outputs: Vec<_> = outputs.collect();
    let shown = outputs.last().unwrap();
    let (moment, menus) = shown.split_once("\n\n").unwrap();
    assert!(moment.starts_with("moment: "), "{shown}");
    assert_eq!(menus, block("menu", "shown"));
    let page = serve(&site).get("/about/").text();
    let expected = [
        "Home /",
        "*About /about/",
        "Team /about/team/",
        "Shop https://shop.example.com/",
    ];
    assert_eq!(links(&page, "menu").unwrap(), expected);
}

#[test]
fn the_location_of_the_guide_is_shown_by_a_child_theme() {
    let site = site();
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let settings = format!("{settings}side = \"main\"\n");
    let partial = "templates/parts/side.html";
    let footer = "<footer>{% include \"parts/side\" %}</footer>\n";
    let needs = "host_interface = \"^0.3.11\"";
    let theme = child(&block("location", "extension.toml"))
        .manifest_with("host_interface = \"^0.3.10\"", needs)
        .with(partial, block("location", partial).as_bytes())
        .with("templates/parts/footer.html", footer.as_bytes());
    show(&site, theme);
    let settings = settings.replace("whispercms/default", crate::child::CHILD);
    site.commit("main", &[("site.toml", settings.as_bytes())]);
    let page = serve(&site).get("/about/team/").text();
    let (_, menu) = page.split_once("<nav aria-label=\"Side\">").unwrap();
    let (menu, _) = menu.split_once("</nav>").unwrap();
    let menu: String = menu.lines().collect();
    assert_eq!(
        menu,
        "<ul><li><a href=\"/\">Home</a></li><li><a href=\"/about/\">About</a>\
         <ul><li><a href=\"/about/team/\" aria-current=\"page\">Team</a></li></ul></li>\
         <li><a href=\"https://shop.example.com/\">Shop</a></li></ul>"
    );
}

fn the_plugin_is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(PLUGINS, "menus", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("1 test, 0 failed\n"), "{tested}");
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    the_plugin_is_built_and_tested("rust");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    the_plugin_is_built_and_tested("assemblyscript");
}
