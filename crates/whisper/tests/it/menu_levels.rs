//! Menus of several levels on the pages of the default theme (specs/034-navigation-menus US3). The starters'
//! own tests, which have the same menus, are in `starters/theme/tests/menus.toml`.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::accessibility::{Element, elements};
use crate::default_theme::test_site;
use crate::menu_pages::{serve, site_with};

/// A line for each entry in the navigation of `page` whose heading is `id`: `-` for each level above it,
/// `*` for the current one, `+` for one that this is below, its label, and its address if it is a link.
fn entries(page: &str, id: &str) -> Vec<String> {
    let start = format!("<nav aria-labelledby=\"{id}\">");
    let (_, rest) = page.split_once(&start).unwrap();
    let (inner, _) = rest.split_once("</nav>").unwrap();
    let all = elements(&format!("{start}{inner}</nav>"));
    let shown = |one: &&Element| {
        let class = one.get("class").unwrap_or_default();
        one.name == "a" || (one.name == "span" && class.starts_with("group"))
    };
    let lines = all.iter().filter(shown).map(|one| {
        let around = one.within.iter().filter_map(|at| all.get(*at));
        let level = around.filter(|outer| outer.name == "ul").count();
        let on = one.get("class").is_some_and(|class| class.ends_with("on"));
        let marks = match (one.get("aria-current"), on) {
            (Some(_), _) => "*",
            (None, true) => "+",
            (None, false) => "",
        };
        let above = "-".repeat(level.saturating_sub(1));
        let line = format!(
            "{above}{marks}{} {}",
            one.read(),
            one.get("href").unwrap_or_default()
        );
        line.trim_end().to_owned()
    });
    lines.collect()
}

/// Scenarios 1 to 4: both locations show the same entries, each once, however deep they are.
#[test]
fn five_levels_are_shown_with_what_leads_to_the_page() {
    let menus = "
[menus]
main = [
  { item = \"pages/about\", below = [
    { label = \"Boats\", below = [
      { term = \"categories:boats\", below = [
        { item = \"posts/first\", below = [{ item = \"pages/team\" }, { listing = \"recipes\" }] },
      ] },
      { address = \"https://example.org/\", label = \"Elsewhere\" },
    ] },
  ] },
  { label = \"Gone\", below = [{ label = \"Still\", below = [{ item = \"pages/gone\" }] }] },
]

[menu_locations]
primary = \"main\"
footer = \"main\"
";
    let site = site_with(&test_site(), menus);
    let server = serve(&site);
    let expected = [
        "About /about/",
        "-Boats",
        "--Boats /category/boats/",
        "---First /2026/12/17/first/",
        "----Team /about/team/",
        "----Recipes /recipes/",
        "--Elsewhere https://example.org/",
    ];
    // Where, the entry that leads there, and how many from the first on contain it.
    let pages = [
        ("/", None, 0),
        ("/recipes/", Some(5), 4),
        ("/about/team/", Some(4), 4),
        ("/category/boats/", Some(2), 2),
        ("/about/", Some(0), 0),
    ];
    for (address, current, above) in pages {
        let marked: Vec<String> = expected
            .iter()
            .enumerate()
            .map(|(at, line)| {
                let label = line.trim_start_matches('-');
                let levels = line.strip_suffix(label).unwrap();
                let mark = if current == Some(at) {
                    "*"
                } else if at < above {
                    "+"
                } else {
                    ""
                };
                format!("{levels}{mark}{label}")
            })
            .collect();
        let page = server.get(address).text();
        for id in ["menu", "foot"] {
            assert_eq!(entries(&page, id), marked, "{address}: {id}");
        }
    }
}
