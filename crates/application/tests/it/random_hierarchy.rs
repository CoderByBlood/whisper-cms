//! The templates of random pages of random sites through random themes, against a plain reading of the
//! table (specs/032-default-theme SC-006).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;

use application::serving::Answer;
use testkit::plain_hierarchy::{PlainPage, plain_names};
use testkit::random_answers::{below, one};

use crate::history::{SITE, published};
use crate::served::ask;
use crate::themed::{choosing, now, site_with};

/// Slugs, some with letters of other scripts, and some that no file on Windows can have.
const SLUGS: [&str; 10] = [
    "boats", "über", "a", "con", "sea-salt", "塩", "2027-log", "bücher", "x1", "é",
];
/// Names of authors.
const AUTHORS: [&str; 5] = ["ana", "b.c", "d_e", "f.xml", "nul"];
/// Names that a theme may offer, of which one is a step.
const OFFERED: [&str; 4] = ["landing", "wide", "page", "parts/plain"];

/// A site as text, and the pages that it has.
#[derive(Default)]
struct Site {
    settings: String,
    files: Vec<(String, String)>,
    pages: Vec<(String, PlainPage)>,
    offers: Vec<(&'static str, Vec<&'static str>)>,
}

/// The page that shows the row `shows` of the table.
fn page(shows: &'static str, of: &str, path: &[&str]) -> PlainPage {
    PlainPage {
        shows,
        of: of.to_owned(),
        path: path.iter().map(|slug| (*slug).to_owned()).collect(),
        ..PlainPage::default()
    }
}

/// One of the slugs that differs from those `taken`.
fn slug(state: &mut u64, taken: &mut Vec<&'static str>) -> &'static str {
    let left: Vec<_> = SLUGS
        .into_iter()
        .filter(|one| !taken.contains(one))
        .collect();
    let slug = one(state, &left);
    taken.push(slug);
    slug
}

impl Site {
    /// Adds the item `slug` of `folder`, which may ask for a template, and its page at `address`.
    fn item(
        &mut self,
        state: &mut u64,
        (folder, kind): (&str, &'static str),
        (slug, more): (&'static str, &str),
        address: &str,
    ) {
        let mut fields = format!("slug = \"{slug}\"\n{more}");
        let asked = (below(state, 2) == 0).then(|| one(state, &OFFERED));
        if let Some(asked) = asked {
            let _ = write!(fields, "\ntemplate = \"{asked}\"");
        }
        let author = one(state, &AUTHORS);
        let text = published(&fields, "x\n").replace("\"ana\"", &format!("\"{author}\""));
        self.files
            .push((format!("content/{folder}/{slug}.md"), text));
        let of = if kind == "item" { folder } else { "" };
        let for_it = [kind.to_owned(), format!("item:{folder}")];
        let is_offered = |asked: &&str| {
            let mut offers = self.offers.iter();
            offers.any(|(name, kinds)| {
                name == asked
                    && kinds
                        .iter()
                        .any(|kind| for_it.iter().any(|one| one == kind))
            })
        };
        let page = PlainPage {
            offered: asked.filter(is_offered).map(str::to_owned),
            ..page(kind, of, &[slug])
        };
        self.pages.push((address.to_owned(), page));
        if folder == "posts" {
            let listing = (
                format!("/author/{author}/"),
                self::page("author", "", &[author]),
            );
            self.pages.push(listing);
        }
    }

    /// Adds the terms of `taxonomy`, one below the other where there can be, and the pages of all.
    fn terms(
        &mut self,
        state: &mut u64,
        (taxonomy, base, shows): (&str, &str, &'static str),
        deep: bool,
    ) -> String {
        let mut taken = Vec::new();
        let levels = if deep { 1 + below(state, 8) } else { 1 };
        let mut path: Vec<&'static str> = Vec::new();
        let mut text = String::new();
        for _ in 0..levels {
            path.push(slug(state, &mut taken));
            let _ = write!(
                text,
                "[[terms]]\npath = \"{}\"\nname = \"N\"\n",
                path.join("/")
            );
            let address = format!("/{base}/{}/", path.join("/"));
            let of = if shows == "term" { taxonomy } else { "" };
            self.pages.push((address, page(shows, of, &path)));
        }
        let file = format!("content/taxonomies/{taxonomy}.toml");
        self.files.push((file, text));
        path.join("/")
    }

    /// The site of `seed`.
    fn random(state: &mut u64) -> Self {
        let mut site = Self {
            settings: "[types.recipes]\nname = \"R\"\n[types.docs]\nname = \"D\"\nhierarchical = true\n\
                       [taxonomies.topics]\nname = \"T\"\nhierarchical = true\nkinds = [\"posts\"]\n"
                .to_owned(),
            ..Self::default()
        };
        let kinds = ["post", "page", "item:recipes", "item:docs", "item"];
        for name in OFFERED {
            let kinds: Vec<_> = kinds.into_iter().filter(|_| below(state, 3) == 0).collect();
            if !kinds.is_empty() {
                site.offers.push((name, kinds));
            }
        }
        let category = site.terms(state, ("categories", "category", "category"), true);
        let tag = site.terms(state, ("tags", "tag", "tag"), false);
        let topic = site.terms(state, ("topics", "topics", "term"), true);
        let dated = "date = 2026-01-02T00:00:00Z";
        let terms = format!(
            "{dated}\ncategories = [\"{category}\"]\ntags = [\"{tag}\"]\ntopics = [\"{topic}\"]"
        );
        let mut taken = Vec::new();
        for _ in 0..2 {
            let slug = slug(state, &mut taken);
            let address = format!("/2026/01/02/{slug}/");
            site.item(state, ("posts", "post"), (slug, &terms), &address);
        }
        let front = slug(state, &mut taken);
        let is_front = below(state, 2) == 0;
        let home = if is_front {
            let _ = writeln!(site.settings, "[front_page]\npage = \"{front}\"");
            "/".to_owned()
        } else {
            site.pages.push(("/".to_owned(), page("posts", "", &[])));
            format!("/{front}/")
        };
        site.item(state, ("pages", "page"), (front, ""), &home);
        site.pages.last_mut().unwrap().1.front = is_front;
        if !is_front {
            let posts = site.pages.iter_mut().find(|(address, _)| address == "/");
            posts.unwrap().1.front = true;
        }
        for (folder, fields) in [("recipes", dated), ("docs", "")] {
            let slug = slug(state, &mut taken);
            let address = format!("/{folder}/{slug}/");
            site.item(state, (folder, "item"), (slug, fields), &address);
            let listing = page("listing", folder, &[]);
            site.pages.push((format!("/{folder}/"), listing));
        }
        for (address, shows) in [
            ("/2026/", "date"),
            ("/2026/01/", "date"),
            ("/search/", "search"),
            ("/no/such/", "nothing"),
        ] {
            site.pages.push((address.to_owned(), page(shows, "", &[])));
        }
        site
    }
}

/// `address` as browsers send it.
fn typed(address: &str) -> String {
    let bytes = address.bytes().map(|byte| {
        if byte.is_ascii() {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        }
    });
    bytes.collect()
}

/// Asks for each page of the random site of `seed`, through a random theme. Returns how many there are.
pub fn compare(seed: u64) -> usize {
    let mut state = seed;
    let site = Site::random(&mut state);
    let every: Vec<Vec<String>> = site
        .pages
        .iter()
        .map(|(_, page)| plain_names(page))
        .collect();
    // The index is always there, as a check of the package wants, and so is what the theme offers.
    let mut templates: Vec<&str> = vec!["index"];
    templates.extend(site.offers.iter().map(|(name, _)| *name));
    let density = 1 + below(&mut state, 6);
    for name in every.iter().flatten() {
        if !templates.contains(&name.as_str()) && below(&mut state, density) == 0 {
            templates.push(name);
        }
    }
    let mut manifest = "[templates]\nhierarchy = true\n".to_owned();
    for (name, kinds) in &site.offers {
        let kinds: Vec<_> = kinds.iter().map(|kind| format!("\"{kind}\"")).collect();
        let kinds = kinds.join(", ");
        let _ = write!(
            manifest,
            "[templates.offers.\"{name}\"]\nname = \"N\"\nkinds = [{kinds}]\n"
        );
    }
    let files: Vec<(&str, &str)> = { site.files.iter() }
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let served = choosing(
        site_with(SITE, &site.settings, &files),
        &["GET fallback"],
        &templates,
        &manifest,
    );
    for ((address, page), names) in site.pages.iter().zip(&every) {
        let expected = names.iter().find(|name| templates.contains(&name.as_str()));
        let answer = ask(&served, &typed(address), now()).unwrap();
        let Answer::Page(shown) = answer else {
            assert_eq!(format!("{answer:?}"), "a page", "seed {seed}: {address}");
            continue;
        };
        assert_eq!(
            Some(&shown.html),
            expected,
            "seed {seed}: {address} {page:?} {names:?}"
        );
    }
    site.pages.len()
}

#[test]
fn random_pages_have_the_templates_of_the_table() {
    let compared: usize = (0..12).map(compare).sum();
    assert!(compared > 200, "{compared}");
}
