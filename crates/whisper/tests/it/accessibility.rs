//! What a machine finds of accessibility in the pages of the default theme without a browser
//! (specs/032-default-theme FR-026 to FR-028). The guardrail `accessibility` opens the same pages in one:
//! with `WHISPER_PAGES` in the environment, they are written to the file that it names.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::default_theme::{add_to, commit_files, folder, shown_by_default, test_site};
use crate::menu_pages::{change, serve, site_with};
use crate::region_pages::EACH;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site};
use crate::variant_pages;

/// The file that the guardrail wants the pages in: a list of each one's address and its HTML, which
/// loads nothing.
const PAGES: &str = "WHISPER_PAGES";

/// Elements without an end.
const VOID: [&str; 7] = ["br", "hr", "img", "input", "link", "meta", "source"];

/// An element of a page: its name, its attributes, what is read of it, and the elements that it is in.
#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    attributes: BTreeMap<String, String>,
    text: String,
    pub within: Vec<usize>,
}

impl Element {
    /// Its attribute `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    /// What a screen reader calls it, but for what `aria-labelledby` says.
    pub fn read(&self) -> String {
        let words: Vec<_> = self.text.split_whitespace().collect();
        words.join(" ")
    }
}

/// The attributes in `text`, the inner part of a tag.
fn attributes(mut text: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    loop {
        text = text.trim_start().trim_end_matches('/');
        let end = text.find(['=', ' ']).unwrap_or(text.len());
        let (name, rest) = text.split_at(end);
        if name.is_empty() {
            return found;
        }
        let (value, rest) = rest.strip_prefix("=\"").map_or(("", rest), |rest| {
            rest.split_once('"').unwrap_or((rest, ""))
        });
        found.insert(name.to_owned(), value.to_owned());
        text = rest;
    }
}

/// The elements of `page`, in their order. An end that nothing began fails the test.
pub fn elements(page: &str) -> Vec<Element> {
    let mut found: Vec<Element> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut rest = page;
    while let Some((text, after)) = rest.split_once('<') {
        for at in &open {
            found.get_mut(*at).unwrap().text.push_str(text);
        }
        let (tag, after) = after.split_once('>').unwrap();
        rest = after;
        if tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let closed = found.get(open.pop().unwrap()).unwrap();
            assert_eq!(closed.name, name, "{page}");
            continue;
        }
        let (name, inner) = tag.split_once(' ').unwrap_or((tag, ""));
        let element = Element {
            name: name.to_owned(),
            attributes: attributes(inner),
            within: open.clone(),
            ..Element::default()
        };
        if let Some(alt) = element.get("alt").filter(|_| name == "img") {
            for at in &open {
                found.get_mut(*at).unwrap().text.push_str(alt);
            }
        }
        if name == "script" {
            rest = rest.split_once("</script>").unwrap().1;
        } else if !VOID.contains(&name) {
            open.push(found.len());
        }
        found.push(element);
    }
    assert!(open.is_empty(), "{page}");
    found
}

/// Every page to which links lead from the front page, and those that nothing links to.
pub fn pages(server: &Serving, more: &[&str]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut left: Vec<String> = more.iter().map(|address| (*address).to_owned()).collect();
    left.push("/".to_owned());
    while let Some(address) = left.pop() {
        if found.contains_key(&address) {
            continue;
        }
        let reply = server.get_by_theme(&address);
        let html = reply
            .header("content-type")
            .unwrap()
            .starts_with("text/html");
        assert!(html, "{address}");
        let page = reply.text();
        let links = elements(&page).into_iter().filter(|one| one.name == "a");
        for link in links {
            let to = link.get("href").unwrap();
            let leaves = ["/feed/", "/media/"].iter().any(|part| to.contains(part));
            // The hundred tags of one post have a page each, all of them alike.
            let alike = to.starts_with("/tag/rope-") && to != "/tag/rope-1/";
            if to.starts_with('/') && !leaves && !alike {
                left.push(to.to_owned());
            }
        }
        found.insert(address, page);
    }
    found
}

/// The element of `all` with the id `id`.
fn by_id<'a>(all: &'a [Element], id: &str) -> Option<&'a Element> {
    all.iter().find(|one| one.get("id") == Some(id))
}

/// What everything on the page at `address` that somebody can use or skip to is called.
fn assert_named(address: &str, all: &[Element]) {
    let mut ids = BTreeSet::new();
    let mut links: BTreeMap<String, &str> = BTreeMap::new();
    for one in all {
        if let Some(id) = one.get("id") {
            assert!(ids.insert(id), "{address}: two elements are `{id}`");
        }
        let named = match one.name.as_str() {
            "a" | "button" | "summary" | "h1" | "h2" | "h3" | "h4" | "title" => {
                !one.read().is_empty()
            }
            "img" => one.get("alt").is_some(),
            "input" => all
                .iter()
                .any(|label| label.name == "label" && label.get("for") == one.get("id")),
            "nav" => {
                let name = by_id(all, one.get("aria-labelledby").unwrap());
                name.is_some_and(|name| !name.read().is_empty())
            }
            _ => true,
        };
        assert!(named, "{address}: {one:?}");
        for reference in ["aria-labelledby", "aria-describedby", "for"] {
            let there = one.get(reference).is_none_or(|id| by_id(all, id).is_some());
            assert!(there, "{address}: {one:?}");
        }
        if let Some(to) = one.get("href").filter(|_| one.name == "a") {
            let before = links.insert(one.read(), to);
            let same = before.is_none_or(|before| before == to);
            assert!(
                same,
                "{address}: {before:?} and {to} are both {:?}",
                one.read()
            );
        }
    }
}

/// How the page at `address` is laid out for who does not see it.
fn assert_ordered(address: &str, all: &[Element]) {
    let count = |name: &str| all.iter().filter(|one| one.name == name).count();
    for name in ["header", "main", "footer", "h1", "title"] {
        assert_eq!(count(name), 1, "{address}: {name}");
    }
    // Everything to read is in a landmark, but for the link that comes first.
    let body = all.iter().position(|one| one.name == "body").unwrap();
    let parts = all.iter().filter(|one| one.within.last() == Some(&body));
    let parts: Vec<_> = parts.map(|one| one.name.as_str()).collect();
    // What is beside the content comes after it, for screens and keyboards alike.
    let whole = ["a", "header", "main", "aside", "footer"];
    let whole = whole
        .iter()
        .filter(|name| **name != "aside" || count("aside") > 0);
    assert_eq!(parts, whole.copied().collect::<Vec<_>>(), "{address}");
    let first = all.iter().find(|one| one.name == "a").unwrap();
    assert_eq!(first.get("href"), Some("#main"), "{address}");
    let main = by_id(all, "main").unwrap();
    assert_eq!(main.name, "main", "{address}");
    // From the first heading on, no level is left out.
    let levels: Vec<u32> = all
        .iter()
        .filter_map(|one| one.name.strip_prefix('h')?.parse().ok())
        .skip_while(|level| *level > 1)
        .collect();
    for pair in levels.windows(2) {
        let [before, after] = pair else {
            continue;
        };
        assert!(*after <= before + 1, "{address}: {levels:?}");
    }
    // Without scripts the button would do nothing.
    let button = by_id(all, "mode").unwrap();
    assert!(button.get("hidden").is_some(), "{address}");
    for moving in ["marquee", "blink"] {
        assert_eq!(count(moving), 0, "{address}");
    }
    assert!(all.iter().all(|one| one.get("autoplay").is_none()));
    let positive = |one: &&Element| {
        one.get("tabindex")
            .is_some_and(|at| !["0", "-1"].contains(&at))
    };
    assert_eq!(all.iter().filter(positive).count(), 0, "{address}");
}

/// `page` with what it loads within it, so that it is whole without its server.
fn whole(server: &Serving, page: &str) -> String {
    let mut page = page.to_owned();
    for one in elements(&page) {
        let loaded = |name| {
            let address = one.get(name)?;
            let reply = server.get(address);
            assert_eq!(reply.status, 200, "{address}");
            Some((address, reply))
        };
        match one.name.as_str() {
            "link" if one.get("rel") == Some("stylesheet") => {
                let (address, style) = loaded("href").unwrap();
                let tag = format!("<link rel=\"stylesheet\" href=\"{address}\">");
                assert!(page.contains(&tag), "{tag}");
                page = page.replace(&tag, &format!("<style>{}</style>", style.text()));
            }
            "script" => {
                let (address, script) = loaded("src").unwrap();
                let tag = format!("<script src=\"{address}\"></script>");
                assert!(page.contains(&tag), "{tag}");
                page = page.replace(&tag, &format!("<script>{}</script>", script.text()));
            }
            "img" => {
                let (address, picture) = loaded("src").unwrap();
                let kind = picture.header("content-type").unwrap();
                let mut data = format!("src=\"data:{kind},");
                for byte in &picture.body {
                    let _ = write!(data, "%{byte:02X}");
                }
                page = page.replace(&format!("src=\"{address}\""), &(data + "\""));
            }
            _ => {}
        }
    }
    page
}

/// FR-026: every page of both test sites. The guardrail opens these.
#[test]
fn every_page_can_be_used_without_seeing_it() {
    let front = Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme/tests/front-page");
    let mut kept: Vec<(String, String)> = Vec::new();
    for (name, site) in [("site", test_site()), ("front-page", front)] {
        let site = shown_by_default(&site);
        let server = Serving::start(&site, &[]);
        let more = [
            "/nothing/",
            "/search/",
            "/search/?q=one",
            "/search/?q=nowhere",
            "/2026/",
            "/2026/12/",
            "/author/ana/",
        ];
        let shown = pages(&server, &more);
        assert!(shown.len() > 9, "{:?}", shown.keys());
        for (address, page) in &shown {
            let all = elements(page);
            let html = all.first().unwrap();
            let language = (html.name.as_str(), html.get("lang"));
            assert_eq!(language, ("html", Some("en")), "{address}");
            assert_named(address, &all);
            assert_ordered(address, &all);
            kept.push((format!("{name} {address}"), whole(&server, page)));
        }
    }
    kept.extend(with_menus());
    kept.extend(built_in_with_menus());
    kept.extend(with_widgets());
    kept.extend(in_widths());
    if let Some(file) = std::env::var_os(PAGES) {
        fs::write(file, serde_json::to_vec(&kept).unwrap()).unwrap();
    }
}

/// Menus of three levels, for both locations.
const MENUS: &str = "
[menus]
main = [
  { front_page = true },
  { item = \"pages/about\", below = [
    { item = \"pages/team\" },
    { label = \"On the water\", below = [{ term = \"categories:boats\" }, { listing = \"recipes\" }] },
  ] },
  { label = \"All of what a menu with rather many words in it could say\", below = [{ item = \"posts/first\" }] },
  { address = \"https://example.org/\", label = \"Elsewhere\" },
]

[menu_locations]
primary = \"main\"
footer = \"main\"
";

/// specs/034-navigation-menus SC-006: a page of every kind with [`MENUS`], closed as it is sent and with all of
/// it open. What opens a part is an element of HTML that keyboards reach and that works without scripts.
fn with_menus() -> Vec<(String, String)> {
    let site = site_with(&test_site(), MENUS);
    let server = serve(&site);
    let addresses = [
        "/",
        "/about/",
        "/about/team/",
        "/2026/12/17/first/",
        "/category/boats/",
        "/recipes/",
        "/author/ana/",
        "/2026/",
        "/search/?q=one",
        "/nothing/",
    ];
    let mut kept = Vec::new();
    for address in addresses {
        let page = server.get_by_theme(address).text();
        let all = elements(&page);
        assert_named(address, &all);
        assert_ordered(address, &all);
        let count = |name: &str| all.iter().filter(|one| one.name == name).count();
        assert_eq!([count("details"), count("summary")], [3, 3], "{address}");
        let summaries = all.iter().filter(|one| one.name == "summary");
        let summaries: Vec<_> = summaries.map(Element::read).collect();
        assert_eq!(summaries.first().unwrap(), "Below About", "{address}");
        for one in &all {
            let around = one.within.last().and_then(|at| all.get(*at));
            let within = around.map(|outer| outer.name.as_str());
            assert!(one.name != "summary" || within == Some("details"));
        }
        let page = whole(&server, &page);
        kept.push((
            format!("menus open {address}"),
            page.replace("<details>", "<details open>"),
        ));
        kept.push((format!("menus {address}"), page));
    }
    kept
}

/// specs/035-theme-regions-widgets SC-005: a page of every kind with a widget of each kind beside it. The guardrail
/// opens them in both modes, on a narrow and a wide screen.
fn with_widgets() -> Vec<(String, String)> {
    let site = site_with(&test_site(), EACH);
    let server = serve(&site);
    let addresses = [
        "/",
        "/about/team/",
        "/2026/12/17/first/",
        "/2026/12/12/wide/",
        "/category/boats/",
        "/search/?q=one",
        "/nothing/",
    ];
    let pages = addresses.map(|address| {
        let page = server.get_by_theme(address).text();
        let all = elements(&page);
        assert_named(address, &all);
        assert_ordered(address, &all);
        assert!(all.iter().any(|one| one.name == "aside"), "{address}");
        (format!("widgets {address}"), whole(&server, &page))
    });
    pages.into()
}

/// specs/037-media-references SC-006: an item with pictures in several widths, in the default theme and on the
/// built-in pages. The guardrail looks at which of them a telephone loads. No service is asked: each address says
/// only which width it has, on a host that cannot exist. Of `data:` addresses a browser takes the widest on every
/// screen, as it has them already.
fn in_widths() -> Vec<(String, String)> {
    let pages = [("widths", true), ("built-in widths", false)].map(|(name, themed)| {
        let site = variant_pages::site(&["regatta.photocloud.example"], themed);
        let server = Serving::start(&site, &[]);
        let page = if themed {
            server.get_by_theme(variant_pages::ITEM)
        } else {
            server.get(variant_pages::ITEM)
        };
        let page = page.text();
        let mut kept = page.clone();
        for one in elements(&page) {
            let widths = one.get("srcset").unwrap_or_default().split(", ");
            for (address, width) in widths.filter_map(|width| width.rsplit_once(' ')) {
                kept = kept.replace(
                    &format!("{address} {width}"),
                    &format!("https://widths.invalid/{width} {width}"),
                );
            }
            let elsewhere = one.get("src").filter(|from| from.starts_with("https:"));
            if let Some(address) = elsewhere {
                kept = kept.replace(&format!("src=\"{address}\""), "src=\"/media/small.png\"");
            }
        }
        assert!(
            kept.contains("https://widths.invalid/4000w 4000w"),
            "{kept}"
        );
        (name.to_owned(), whole(&server, &kept))
    });
    pages.into()
}

/// The same on the built-in pages, which show the menu of the header as a list in lists.
fn built_in_with_menus() -> Vec<(String, String)> {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    change(&site, |settings| format!("{settings}{MENUS}"));
    let server = serve(&site);
    let mut kept = Vec::new();
    for address in [
        "/",
        "/about/team/",
        "/recipes/",
        // This one has a gallery and something to download.
        "/2026/12/18/second/",
        "/search/?q=one",
        "/nothing/",
    ] {
        let page = server.get(address).text();
        let all = elements(&page);
        let main = |one: &Element| one.name == "nav" && one.get("aria-label") == Some("Main");
        let at = all.iter().position(main).unwrap();
        let inside = |name: &str| {
            let inside = all.iter().filter(|one| one.within.contains(&at));
            inside.filter(|one| one.name == name).count()
        };
        assert_eq!([inside("ul"), inside("li")], [4, 9], "{address}");
        let links = all.iter().filter(|one| one.name == "a");
        assert!(links.map(Element::read).all(|name| !name.is_empty()));
        kept.push((format!("built-in menus {address}"), whole(&server, &page)));
    }
    kept
}

/// FR-027: on a site in another language, the theme's own words say that they are English.
#[test]
fn the_words_of_the_theme_are_marked_on_a_site_in_another_language() {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let german = settings.replace("language = \"en\"", "language = \"de\"");
    assert_ne!(settings, german);
    site.commit("main", &[("site.toml", german.as_bytes())]);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    let words = fs::read_to_string(folder().join("templates/parts/words.html")).unwrap();
    let words: BTreeSet<&str> = words
        .split("%}")
        .skip(1)
        .filter_map(|part| part.split("{%").next())
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect();
    assert!(words.len() > 25, "{words:?}");
    let mut seen = BTreeSet::new();
    for (address, page) in pages(&server, &["/nothing/", "/search/?q=one"]) {
        let all = elements(&page);
        assert_eq!(all.first().unwrap().get("lang"), Some("de"), "{address}");
        for (at, one) in all.iter().enumerate() {
            let text = one.read();
            let Some(word) = words.get(text.as_str()) else {
                continue;
            };
            // It says so itself, or all of it is an element that does, or it is in one.
            let mut around = one.within.iter().filter_map(|at| all.get(*at));
            let marked = one.get("lang") == Some("en")
                || around.any(|outer| outer.name != "html" && outer.get("lang") == Some("en"))
                || all.iter().any(|inner| {
                    let inside = inner.within.contains(&at);
                    inside && inner.get("lang") == Some("en") && inner.read() == text
                });
            assert!(marked, "{address}: {one:?}");
            seen.insert(*word);
        }
    }
    assert!(seen.len() > 10, "{seen:?}");
}

/// The values of the properties that `block` of a style sets.
fn properties(block: &str) -> BTreeMap<&str, &str> {
    let lines = block
        .lines()
        .filter_map(|line| line.trim().split_once(": "));
    lines
        .map(|(name, value)| (name, value.trim_end_matches(';')))
        .collect()
}

/// How bright the colour `#rrggbb` is, from 0 to 1, as WCAG 2.2 defines *relative luminance*.
fn luminance(colour: &str) -> f64 {
    let number = u32::from_str_radix(colour.strip_prefix('#').unwrap(), 16).unwrap();
    let part = |shift: u32| {
        let part = f64::from((number >> shift) & 0xff) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.0722_f64.mul_add(part(0), 0.2126_f64.mul_add(part(16), 0.7152 * part(8)))
}

/// The *contrast ratio* of WCAG 2.2, from 1 to 21.
fn contrast(one: &str, other: &str) -> f64 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// FR-028.
#[test]
fn the_colours_differ_enough_in_both_modes_and_nothing_moves() {
    assert!((contrast("#ffffff", "#000000") - 21.0).abs() < 1e-9);
    assert!((contrast("#777777", "#ffffff") - 4.478).abs() < 1e-3);
    let style = fs::read_to_string(folder().join("assets/site.css")).unwrap();
    let block = |from: &str| {
        let (_, rest) = style.split_once(from).unwrap();
        properties(rest.split_once('}').unwrap().0)
    };
    let usual = block(":root {");
    let more = block("@media (prefers-contrast: more) {\n  :root {");
    // What WCAG 2.2 AA asks for: 4.5 for text, and 3 for the edge of a field; and AAA for who wants more.
    // A line only parts what is apart without it.
    let text = [
        ("--text", 4.5),
        ("--quiet", 4.5),
        ("--link", 4.5),
        ("--edge", 3.0),
    ];
    let stronger = text.map(|(name, _)| (name, if name == "--edge" { 4.5 } else { 7.0 }));
    for (colours, wanted) in [(&usual, text), (&more, stronger)] {
        let known: BTreeSet<&str> = colours.keys().copied().collect();
        let known: Vec<&str> = { known.into_iter() }
            .filter(|name| name.starts_with("--"))
            .collect();
        let all = ["--edge", "--line", "--link", "--page", "--quiet", "--text"];
        assert_eq!(known, all, "a colour without a check");
        let pair = |name: &str| {
            let value = colours.get(name).unwrap();
            let inner = value.strip_prefix("light-dark(").unwrap();
            inner.trim_end_matches(')').split_once(", ").unwrap()
        };
        let (light, dark) = pair("--page");
        for (name, least) in wanted {
            let (in_light, in_dark) = pair(name);
            for (front, back) in [(in_light, light), (in_dark, dark)] {
                let ratio = contrast(front, back);
                assert!(ratio >= least, "{name}: {front} on {back} is {ratio}");
            }
        }
    }
    // Every colour that is used is one of these, and links are told from text by more than a colour.
    let (_, rules) = style.split_once("body {").unwrap();
    assert!(!rules.contains('#') && !rules.contains("rgb"), "{rules}");
    for never in [
        "animation",
        "transition",
        "scroll-behavior",
        "text-decoration",
        "@keyframes",
    ] {
        assert!(!style.contains(never), "{never}");
    }
}
