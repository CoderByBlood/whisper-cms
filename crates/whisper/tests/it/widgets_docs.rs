//! docs/guide/widgets.md says what is true: its widgets are checked, listed, and shown, its region works in a child
//! theme, and the plugin of docs/guide/extensions.md that offers a widget builds and passes its test
//! (specs/035-theme-regions-widgets FR-037).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::accessibility::{Element, elements};
use crate::child::{CHILD, child, show, validated};
use crate::extensions::Shop;
use crate::menu_pages::serve;
use crate::process::text;
use crate::region_pages::sidebar;
use crate::region_plugins::{doing, site};
use crate::site::arg;
use crate::site_repository::{Site, assert_status};
use crate::starter::{build, project};
use crate::theme_docs::{blocks, write};

const DOCS: &str = include_str!("../../../../docs/guide/widgets.md");
const PLUGINS: &str = include_str!("../../../../docs/guide/extensions.md");

/// The block `name` of `kind` in the guide.
fn block(kind: &str, name: &str) -> String {
    let mut all = blocks(DOCS, kind).into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// The test site with the widgets of the guide, and the plugin that they name.
fn guided() -> Site {
    let plugin = [("acme/shop", doing("acme/shop", "gives"))];
    let more = format!("\n{}", block("widget", "site.toml"));
    site(&more, &plugin, &["acme/shop"])
}

#[test]
fn the_widgets_of_the_guide_are_listed_and_shown_as_it_says() {
    let site = guided();
    let (said, _) = validated(&site, 0);
    assert!(!said.contains("widget"), "{said}");
    let commands = block("widget", "commands");
    assert!(commands.starts_with("whisper validate\ngit commit -S "));
    // The server takes the commit over, and the command says what it shows.
    let server = serve(&site);
    let output = site.whisper(&["region", "show"], &[], None);
    assert_status(&output, 0);
    let shown = text(&output.stdout);
    let (moment, regions) = shown.split_once("\n\n").unwrap();
    assert!(moment.starts_with("moment: "), "{shown}");
    assert_eq!(regions, block("widget", "shown"));
    let page = server.get("/about/").text();
    let found = elements(&format!("<aside>{}</aside>", sidebar(&page).unwrap()));
    let headings = found.iter().filter(|one| one.name == "h3");
    let headings: Vec<_> = headings.map(Element::read).collect();
    assert_eq!(headings, ["Search", "Recent posts", "Topics", "acme/shop"]);
}

#[test]
fn the_region_of_the_guide_is_shown_by_a_child_theme() {
    let site = guided();
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let end = "end = [{ widget = \"html\", title = \"About us\", html = \"<p>We sail.</p>\" }]\n";
    let settings = format!("{settings}{end}");
    let (partial, posts) = (
        "templates/parts/end.html",
        "templates/parts/widgets/recent-posts.html",
    );
    let footer = "<footer>{% include \"parts/end\" %}</footer>\n";
    let needs = "host_interface = \"^0.3.12\"";
    let theme = child(&block("region", "extension.toml"))
        .manifest_with("host_interface = \"^0.3.10\"", needs)
        .with(partial, block("region", partial).as_bytes())
        .with(posts, block("region", posts).as_bytes())
        .with("templates/parts/footer.html", footer.as_bytes());
    show(&site, theme);
    let settings = settings.replace("whispercms/default", CHILD);
    site.commit("main", &[("site.toml", settings.as_bytes())]);
    let page = serve(&site).get("/about/").text();
    let (_, footer) = page.split_once("<footer>").unwrap();
    let footer: String = footer.lines().collect();
    let expected = "<section><h2>About us</h2><p>We sail.</p></section></footer>";
    assert!(footer.starts_with(expected), "{footer}");
    let beside = sidebar(&page).unwrap();
    let (_, posts) = beside.split_once("<h3>Recent posts</h3>").unwrap();
    assert!(
        posts.trim_start().starts_with("<ol>\n<li><a href=\"/"),
        "{posts}"
    );
}

fn the_plugin_is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(PLUGINS, "widgets", language, &folder);
    build(&shop, &folder);
    let manifest = fs::read_to_string(folder.join("package/extension.toml")).unwrap();
    let offers = "\n[widgets.offers]\ndescription = \"The offers of the week\"\n";
    assert!(manifest.contains(offers), "{manifest}");
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("3 tests, 0 failed\n"), "{tested}");
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    the_plugin_is_built_and_tested("rust");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    the_plugin_is_built_and_tested("assemblyscript");
}
