//! A theme's author changes how one part of a site looks by adding a file to `templates/`, without a
//! change of code (specs/032-default-theme US3, FR-020, and SC-005).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::default_theme::{add_to, commit_files, copy, packaged, shown_by_default, test_site};
use crate::extensions::Shop;
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site};

/// An address of each kind of page, and the names of its templates before `index`, as the table of the
/// spec has them.
const TABLE: [(&str, &[&str]); 13] = [
    ("/", &["front-page", "home"]),
    ("/page/2/", &["home"]),
    (
        "/2026/12/17/first/",
        &["single-post-first", "single-post", "single", "singular"],
    ),
    ("/about/team/", &["page-team", "page", "singular"]),
    (
        "/recipes/soup/",
        &[
            "single-recipes-soup",
            "single-recipes",
            "single",
            "singular",
        ],
    ),
    ("/recipes/", &["archive-recipes", "archive"]),
    (
        "/category/boats/sails/",
        &[
            "category-boats/sails",
            "category-sails",
            "category",
            "archive",
        ],
    ),
    ("/tag/wood/", &["tag-wood", "tag", "archive"]),
    (
        "/topics/weather/",
        &[
            "taxonomy-topics-weather",
            "taxonomy-topics",
            "taxonomy",
            "archive",
        ],
    ),
    ("/author/ana/", &["author-ana", "author", "archive"]),
    ("/2026/12/", &["date", "archive"]),
    ("/search/?q=one", &["search"]),
    ("/nothing/", &["404"]),
];

/// The names of `address`, `index` among them.
fn all(names: &[&'static str]) -> Vec<&'static str> {
    names.iter().copied().chain(["index"]).collect()
}

/// A test file that expects of each address the first of its names that is `there`.
fn expecting(there: &BTreeSet<&str>) -> String {
    let mut text = "format = 1\nsite = \"site\"\n\n[[test]]\nname = \"the table\"\n\
                    moment = 2026-12-21T09:00:00Z\n"
        .to_owned();
    for (address, names) in TABLE {
        let names = all(names);
        let at = names.iter().position(|name| there.contains(name)).unwrap();
        let (used, tried) = (names[at], &names[..=at]);
        let _ = write!(
            text,
            "\n[[test.step]]\nget = \"{address}\"\n[test.step.expect]\ntemplate = \"{used}\"\n\
             tried = {tried:?}\npage = [\"<p>This is {used}.</p>\"]\n"
        );
    }
    text
}

/// Runs the table against the theme in `folder`, which has the templates that are `there`.
fn follows_the_table(shop: &Shop, folder: &Path, there: &BTreeSet<&str>) {
    let table = folder.join("tests/table.toml");
    fs::write(&table, expecting(there)).unwrap();
    let said = shop.tested(&[&arg(folder), &arg(&table)], 0);
    assert!(said.ends_with("1 test, 0 failed\n"), "{said}");
}

/// Scenarios 1 and 2: each step of the table takes its page over when its file is there, and gives it back when it
/// is gone. The module of the theme stays the same.
#[test]
fn each_step_of_the_table_takes_over_by_a_file_and_gives_back_without_it() {
    let shop = Shop::new();
    let folder = shop.work().join("theme");
    let named: BTreeSet<&str> = TABLE
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    let package = named
        .iter()
        .fold(packaged(), |package, name| {
            package.without(&format!("templates/{name}.html"))
        })
        .with("templates/index.html", shown("index").as_bytes());
    package.write(&folder.join("package")).unwrap();
    copy(&test_site(), &folder.join("tests/site"));
    let mut there = BTreeSet::from(["index"]);
    follows_the_table(&shop, &folder, &there);
    // From the last name of each address to its first, and back.
    let rounds: Vec<BTreeSet<&str>> = (0..4)
        .map(|round| {
            let at_round = TABLE.iter().filter_map(|(_, names)| {
                let at = names.len().checked_sub(round + 1)?;
                names.get(at).copied()
            });
            at_round.collect()
        })
        .collect();
    let file = |name: &str| folder.join(format!("package/templates/{name}.html"));
    let mut added = Vec::new();
    for round in rounds {
        let new: Vec<&str> = round.difference(&there).copied().collect();
        for name in &new {
            fs::create_dir_all(file(name).parent().unwrap()).unwrap();
            fs::write(file(name), shown(name)).unwrap();
            there.insert(name);
        }
        follows_the_table(&shop, &folder, &there);
        added.push(new);
    }
    assert_eq!(there.len(), named.len() + 1);
    while let Some(last) = added.pop() {
        for name in last {
            fs::remove_file(file(name)).unwrap();
            there.remove(name);
        }
        follows_the_table(&shop, &folder, &there);
    }
}

/// The template `name`, which says which one it is.
fn shown(name: &str) -> String {
    format!(
        "{{% extends \"layout\" %}}\n{{% block main %}}<p>This is {name}.</p>{{% endblock %}}\n"
    )
}

/// FR-020 and contracts/http.md: a developer is told which names were tried, and a visitor is not.
#[test]
fn the_names_are_in_a_header_in_development_only() {
    let site = shown_by_default(&test_site());
    let header = |options: &[&str], address: &str| {
        let server = Serving::start(&site, options);
        let reply = server.get(address);
        reply.header("x-whisper-template").map(str::to_owned)
    };
    let address = "/category/boats/sails/";
    assert_eq!(
        header(&["--development"], address).as_deref(),
        Some("category-boats/sails -, category-sails -, category -, archive used")
    );
    assert_eq!(header(&[], address), None);
}

/// Scenario 4: the built-in page of a site without a theme has no such header.
#[test]
fn a_built_in_page_has_no_names() {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    let server = Serving::start(&site, &["--development"]);
    assert_eq!(server.get("/about/").header("x-whisper-template"), None);
    drop(server);
    add_to(&site);
    site.pull(&[]);
    let server = Serving::start(&site, &["--development"]);
    assert_eq!(
        server.get("/sail-with-us/").header("x-whisper-template"),
        Some("landing used")
    );
}
