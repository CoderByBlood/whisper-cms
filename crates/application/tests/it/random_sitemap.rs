//! The sitemaps of random sites at random moments, against a plain reading of the rules
//! (specs/038-sitemaps-discovery SC-001).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use application::content::Asked;
use application::discovery::{SitemapContent as _, write};
use application::extensions::Reading as _;
use application::index::IndexStore as _;
use application::serving::{Answers as _, ReadApart};
use application::visibility::Visitors;
use domain::address::{RequestPath, Resolution};
use domain::configuration::{Fingerprint, SiteConfiguration};
use domain::content::{ContentId, ContentKind, TypeSlug};
use jiff::Timestamp;
use testkit::fakes::{FakeFilter, FakeFilters, FakeIndexStore};
use testkit::random_answers::{below, one};

use crate::history::{History, SITE, settings};
use crate::served::{id, serve};
use crate::themed::SETTINGS;

const BASE: &str = "https://example.com";

/// The kinds of items, with their folders.
const KINDS: [&str; 4] = ["posts", "pages", "docs", "recipes"];

const CATEGORIES: &str = "[[terms]]\npath = \"code\"\nname = \"Code\"\n[[terms]]\npath = \"code/web\"\nname = \"Web\"\n[[terms]]\npath = \"news\"\nname = \"News\"\n";

/// An item, as its file says.
#[derive(Clone, Debug)]
struct Item {
    kind: &'static str,
    name: String,
    /// The day of June 2026 of its date.
    day: Option<usize>,
    updated: Option<usize>,
    status: &'static str,
    /// The number of the item above it.
    parent: Option<usize>,
    category: &'static str,
    tag: &'static str,
    author: &'static str,
}

/// A site.
#[derive(Clone, Debug)]
struct Plain {
    items: Vec<Item>,
    /// The numbers of the front page and of the posts page.
    front: Option<(usize, Option<usize>)>,
    without_types: Vec<&'static str>,
    without_taxonomies: Vec<&'static str>,
    authors: bool,
}

/// `list` as a list of texts in TOML.
fn quoted(list: &[&str]) -> String {
    let list: Vec<_> = list.iter().map(|one| format!("\"{one}\"")).collect();
    format!("[{}]", list.join(", "))
}

/// Each of `list` in one of four cases.
fn some(state: &mut u64, list: &[&'static str]) -> Vec<&'static str> {
    let kept = list.iter().filter(|_| below(state, 4) == 0);
    kept.copied().collect()
}

fn random_site(state: &mut u64) -> Plain {
    let mut items: Vec<Item> = Vec::new();
    for number in 0..below(state, 14) {
        let kind = one(state, &KINDS);
        let nested = kind == "pages" || kind == "docs";
        let above: Vec<usize> = (0..items.len())
            .filter(|above| nested && items.get(*above).is_some_and(|above| above.kind == kind))
            .collect();
        let parent = above.get(below(state, above.len() * 2)).copied();
        let day = (!nested || below(state, 2) == 0).then(|| 1 + below(state, 28));
        let updated = day.filter(|_| below(state, 3) == 0);
        let updated = updated.map(|day| day + below(state, 29 - day));
        let status = one(
            state,
            &[
                "published",
                "published",
                "published",
                "draft",
                "private",
                "scheduled",
            ],
        );
        let name = format!("{}{number}", one(state, &["ü", "p", "p"]));
        let mut among = |list: &[&'static str]| {
            if kind == "posts" {
                one(state, list)
            } else {
                ""
            }
        };
        let category = among(&["", "code", "code/web", "news"]);
        let tag = among(&["", "", "rust", "größe"]);
        items.push(Item {
            kind,
            name,
            day,
            updated,
            status: if day.is_none() && status == "scheduled" {
                "published"
            } else {
                status
            },
            parent,
            category,
            tag,
            author: one(state, &["ana", "ben"]),
        });
    }
    let pages: Vec<usize> = (0..items.len())
        .filter(|page| items.get(*page).is_some_and(|page| page.kind == "pages"))
        .collect();
    let front = pages.get(below(state, pages.len() * 2)).copied();
    let posts = pages.get(below(state, pages.len() * 2)).copied();
    Plain {
        items,
        front: front.map(|front| (front, posts.filter(|posts| *posts != front))),
        without_types: some(state, &KINDS),
        without_taxonomies: some(state, &["categories", "tags"]),
        authors: below(state, 4) > 0,
    }
}

impl Plain {
    fn item(&self, number: usize) -> &Item {
        self.items.get(number).unwrap()
    }

    /// The path of the item `number` below the folder of its kind.
    fn path(&self, number: usize) -> String {
        let item = self.item(number);
        let above = item.parent.map(|parent| self.path(parent) + "/");
        above.unwrap_or_default() + &item.name
    }

    /// Whether visitors see the item `number` on `day`.
    fn sees(&self, number: usize, day: usize) -> bool {
        let item = self.item(number);
        let open = item.status == "published" || item.status == "scheduled";
        let above = item.parent.is_none_or(|parent| self.sees(parent, day));
        open && above && item.day.is_none_or(|from| from <= day)
    }

    fn address(&self, number: usize) -> String {
        let (item, path) = (self.item(number), self.path(number));
        match item.kind {
            "posts" => format!("/2026/06/{:02}/{path}/", item.day.unwrap()),
            "pages" => format!("/{path}/"),
            kind => format!("/{kind}/{path}/"),
        }
    }

    /// Every address with its date, as the rules say it for `day`: FR-002, FR-004, and FR-005.
    fn sitemap(&self, day: usize) -> BTreeMap<String, String> {
        let seen: Vec<usize> = (0..self.items.len())
            .filter(|item| self.sees(*item, day))
            .collect();
        let front = self.front.filter(|(front, _)| self.sees(*front, day));
        let posts_page = front.and_then(|(_, posts)| posts.filter(|posts| self.sees(*posts, day)));
        let date = |item: &Item| {
            let day = item.updated.or(item.day);
            day.map_or_else(String::new, |day| format!("2026-06-{day:02}T00:00:00Z"))
        };
        let home = front.map_or_else(String::new, |(front, _)| date(self.item(front)));
        let mut all = BTreeMap::from([("/".to_owned(), home)]);
        for number in &seen {
            let item = self.item(*number);
            let placed =
                front.is_some_and(|(front, _)| front == *number) || posts_page == Some(*number);
            if !self.without_types.contains(&item.kind) {
                if item.kind == "docs" || item.kind == "recipes" {
                    all.insert(format!("/{}/", item.kind), String::new());
                }
                if !placed {
                    all.insert(self.address(*number), date(item));
                }
            }
            if !self.without_taxonomies.contains(&"categories") && !item.category.is_empty() {
                let root = item.category.split('/').next().unwrap();
                all.insert(format!("/category/{root}/"), String::new());
                all.insert(format!("/category/{}/", item.category), String::new());
            }
            if !self.without_taxonomies.contains(&"tags") && !item.tag.is_empty() {
                all.insert(format!("/tag/{}/", item.tag), String::new());
            }
            if self.authors && item.kind == "posts" {
                all.insert(format!("/author/{}/", item.author), String::new());
            }
        }
        if let Some(page) = posts_page
            && !self.without_types.contains(&"posts")
        {
            all.insert(self.address(page), String::new());
        }
        all
    }

    /// Its settings and its content, without the items that visitors do not see on the day `only`.
    fn made(&self, only: Option<usize>) -> (SiteConfiguration, FakeIndexStore) {
        let mut text = SITE.to_owned();
        if let Some((front, posts)) = self.front {
            let _ = writeln!(text, "[front_page]\npage = \"{}\"", self.item(front).name);
            if let Some(posts) = posts {
                let _ = writeln!(text, "posts = \"{}\"", self.item(posts).name);
            }
        }
        let _ = writeln!(
            text,
            "[sitemap]\nauthors = {}\nwithout_types = {}\nwithout_taxonomies = {}",
            self.authors,
            quoted(&self.without_types),
            quoted(&self.without_taxonomies),
        );
        text += SETTINGS;
        let mut files = vec![
            ("site.toml".to_owned(), text.clone()),
            (
                "content/taxonomies/categories.toml".to_owned(),
                CATEGORIES.to_owned(),
            ),
        ];
        // The site has to name pages that are there, with what is above them.
        let mut named = Vec::new();
        let mut above = self
            .front
            .iter()
            .flat_map(|(front, posts)| [Some(*front), *posts])
            .flatten()
            .collect::<Vec<_>>();
        while let Some(page) = above.pop() {
            named.push(page);
            above.extend(self.item(page).parent);
        }
        for (number, item) in self.items.iter().enumerate() {
            if only.is_some_and(|day| !self.sees(number, day) && !named.contains(&number)) {
                continue;
            }
            files.push((
                format!("content/{}/{}.md", item.kind, item.name),
                self.text(item),
            ));
        }
        let files: Vec<_> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let (store, _) = History::of(&[&files]).index(&text);
        (settings(&text), store)
    }

    /// The file of `item`.
    fn text(&self, item: &Item) -> String {
        let mut text = format!(
            "+++\ntitle = \"T\"\nauthor = \"{}\"\nstatus = \"{}\"\n",
            item.author, item.status
        );
        for (name, day) in [("date", item.day), ("updated", item.updated)] {
            if let Some(day) = day {
                let _ = writeln!(text, "{name} = 2026-06-{day:02}T00:00:00Z");
            }
        }
        if let Some(parent) = item.parent {
            let _ = writeln!(text, "parent = \"{}\"", self.item(parent).name);
        }
        for (name, term) in [("categories", item.category), ("tags", item.tag)] {
            if !term.is_empty() {
                let _ = writeln!(text, "{name} = [\"{term}\"]");
            }
        }
        text + "+++\nx\n"
    }
}

/// The start of the day `day` of June 2026.
fn moment(day: usize) -> Timestamp {
    format!("2026-06-{day:02}T00:00:00Z").parse().unwrap()
}

/// The addresses in `text` with their dates, once it is checked to be as the protocol wants it.
fn read(text: &str) -> BTreeMap<String, String> {
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n";
    let entries = text
        .strip_prefix(head)
        .and_then(|text| text.strip_suffix("</urlset>\n"))
        .unwrap();
    let mut all = BTreeMap::new();
    for line in entries.lines() {
        let line = line
            .strip_prefix("<url><loc>")
            .and_then(|line| line.strip_suffix("</url>"));
        let (address, date) = line.unwrap().split_once("</loc>").unwrap();
        let plain = |byte: u8| byte.is_ascii_graphic() && !b"<>&'\"".contains(&byte);
        assert!(
            address.len() < 2_048 && address.bytes().all(plain),
            "{address}"
        );
        let date = date
            .strip_prefix("<lastmod>")
            .map_or("", |date| date.strip_suffix("</lastmod>").unwrap());
        assert!(
            date.is_empty() || date.parse::<Timestamp>().is_ok(),
            "{date}"
        );
        let address = address.strip_prefix(BASE).unwrap();
        let former = all.insert(address.to_owned(), date.to_owned());
        assert!(former.is_none(), "{address} is there twice");
    }
    all
}

/// What is written of a site for `day`: its only file.
fn written((site, store): &(SiteConfiguration, FakeIndexStore), day: usize) -> String {
    let index = store.open().unwrap();
    let key = Fingerprint::of(b"a site");
    write(
        (&index, site),
        &FakeFilters::default(),
        store,
        key,
        moment(day),
        &crate::support::wanted(u32::MAX),
    )
    .unwrap();
    let mut files = store.sitemap_files();
    let whole = files.remove("sitemap.xml").unwrap();
    assert!(files.is_empty());
    whole
}

/// Compares the sitemap of the site number `seed` with the plain reading, opens each address, and removes what
/// visitors do not see. Gives how many addresses there were, and how many hidden items.
pub fn compare(seed: u64) -> (usize, usize) {
    let mut state = seed;
    let plain = random_site(&mut state);
    let day = 14 + below(&mut state, 15);
    let made = plain.made(None);
    let text = written(&made, day);
    let shown = read(&text);
    let expected: BTreeMap<_, _> = plain
        .sitemap(day)
        .into_iter()
        .map(|(address, date)| {
            (
                address
                    .replace('ü', "%C3%BC")
                    .replace("größe", "gr%C3%B6%C3%9Fe"),
                date,
            )
        })
        .collect();
    assert_eq!(shown, expected, "{seed}, day {day}: {plain:?}");
    let index = made.1.open().unwrap();
    let visitors = Visitors::new(&index, moment(day));
    for address in shown.keys() {
        let request = RequestPath::parse(address, made.0.base_address()).unwrap();
        let resolution = visitors.resolve(&request).unwrap();
        assert!(
            matches!(resolution, Resolution::Found { .. }),
            "{seed}, {address}: {resolution:?}"
        );
    }
    let hidden = (0..plain.items.len())
        .filter(|item| !plain.sees(*item, day))
        .count();
    assert_eq!(
        written(&plain.made(Some(day)), day),
        text,
        "{seed}, day {day}: {plain:?}"
    );
    (shown.len(), hidden)
}

/// The names of the items in `text`, which is JSON of lookups.
fn finds(text: &str) -> usize {
    text.matches(r#""address":"/"#).count()
}

/// What a plugin finds on the site `made` with each of `lookups` on `day`, on the page of `shown` and at an
/// endpoint, which shows nothing.
fn looked_up(
    (settings, store): (SiteConfiguration, FakeIndexStore),
    day: usize,
    shown: &ContentId,
    lookups: &[String],
) -> Vec<String> {
    let served = serve(&store, settings);
    let find = |shown: Option<ContentId>| {
        let reading = served.reading(shown, moment(day));
        let replies = lookups.iter().map(|lookup| {
            let reply = reading.look_up(lookup.as_bytes(), true, &mut Asked::default());
            reply.unwrap()
        });
        replies.collect::<Vec<_>>()
    };
    [find(Some(shown.clone())), find(None)].concat()
}

/// Asks everything that a plugin can ask of the site number `seed`, and again of the site without what visitors do
/// not see: SC-013. Gives how many items were found, and how many are hidden.
pub fn compare_lookups(seed: u64) -> (usize, usize) {
    let mut state = seed;
    let plain = random_site(&mut state);
    let day = 14 + below(&mut state, 15);
    let mut lookups = vec![
        r#"{"shown":{},"text":true}"#.to_owned(),
        r#"{"listings":true}"#.to_owned(),
        r#"{"items":"page","below":"/"}"#.to_owned(),
    ];
    for kind in ["post", "page", "docs", "recipes"] {
        for more in [
            r#""text":true"#,
            r#""per_page":1,"page":2"#,
            r#""author":"ana""#,
            r#""author":"ben""#,
            r#""date":"2026-06""#,
        ] {
            lookups.push(format!(r#"{{"items":"{kind}",{more}}}"#));
        }
    }
    for term in [
        "categories:code",
        "categories:code/web",
        "categories:news",
        "tags:rust",
        "tags:größe",
    ] {
        lookups.push(format!(r#"{{"items":"post","term":"{term}"}}"#));
    }
    let numbers = 0..plain.items.len();
    for number in numbers.clone() {
        let address = plain.address(number).replace('ü', "%C3%BC");
        lookups.push(format!(r#"{{"item":"{address}","text":true}}"#));
        lookups.push(format!(r#"{{"around":"{address}"}}"#));
        if matches!(plain.item(number).kind, "pages" | "docs") {
            let kind = if plain.item(number).kind == "docs" {
                "docs"
            } else {
                "page"
            };
            lookups.push(format!(r#"{{"items":"{kind}","below":"{address}"}}"#));
        }
    }
    // A page that shows an item, hidden or not.
    let shown = below(&mut state, plain.items.len().max(1));
    let shown = plain.items.get(shown).map_or_else(
        || id(ContentKind::Page, "none"),
        |item| {
            let kind = match item.kind {
                "posts" => ContentKind::Post,
                "pages" => ContentKind::Page,
                kind => ContentKind::Custom(TypeSlug::new(kind).unwrap()),
            };
            id(kind, &item.name)
        },
    );
    let all = looked_up(plain.made(None), day, &shown, &lookups);
    let without = looked_up(plain.made(Some(day)), day, &shown, &lookups);
    for (at, (all, without)) in all.iter().zip(&without).enumerate() {
        let lookup = lookups.get(at % lookups.len());
        assert_eq!(all, without, "{seed}, day {day}, {lookup:?}: {plain:?}");
    }
    let hidden = numbers.filter(|item| !plain.sees(*item, day)).count();
    (all.iter().map(|text| finds(text)).sum(), hidden)
}

/// What a filter is asked about the site `made` on `day`, and what it finds for each question with `lookups`.
fn filtered(
    (settings, store): (SiteConfiguration, FakeIndexStore),
    day: usize,
    lookups: &[&str],
) -> Vec<String> {
    let index = store.open().unwrap();
    let filters = FakeFilters::default().with("acme/all", FakeFilter::default().leaving_out(&[]));
    let key = Fingerprint::of(b"a site");
    let site = (&index, &settings);
    write(
        site,
        &filters,
        &store,
        key,
        moment(day),
        &crate::support::wanted(u32::MAX),
    )
    .unwrap();
    let served = serve(&store, settings);
    let mut all = Vec::new();
    for (_, event, items) in filters.questions() {
        all.push(format!("{event:?} {items:?}"));
        let content = ReadApart {
            served: &served,
            index: &served.index,
        };
        let reading = content.reading_of(&items, moment(day));
        let entries =
            (0..items.len()).map(|at| format!(r#"{{"shown":{{"entry":{at}}},"text":true}}"#));
        let lookups = lookups.iter().map(|lookup| (*lookup).to_owned());
        for lookup in entries.chain(lookups) {
            let reply = reading.look_up(lookup.as_bytes(), true, &mut Asked::default());
            all.push(reply.unwrap());
        }
    }
    all
}

/// Asks a filter about the site number `seed`, and again about the site without what visitors do not see:
/// SC-013. Gives how many items it found, and how many are hidden.
pub fn compare_filters(seed: u64) -> (usize, usize) {
    let mut state = seed;
    let plain = random_site(&mut state);
    let day = 14 + below(&mut state, 15);
    let lookups = [
        r#"{"items":"post","text":true}"#,
        r#"{"items":"page","below":"/"}"#,
        r#"{"listings":true}"#,
    ];
    let all = filtered(plain.made(None), day, &lookups);
    let without = filtered(plain.made(Some(day)), day, &lookups);
    assert_eq!(all, without, "{seed}, day {day}: {plain:?}");
    let hidden = (0..plain.items.len()).filter(|item| !plain.sees(*item, day));
    (all.iter().map(|text| finds(text)).sum(), hidden.count())
}

#[test]
fn a_filter_finds_nothing_hidden_in_random_sites() {
    let all: Vec<_> = (0..100).map(compare_filters).collect();
    let found: usize = all.iter().map(|(found, _)| found).sum();
    let hidden: usize = all.iter().map(|(_, hidden)| hidden).sum();
    assert!(found > 500 && hidden > 200, "{found} {hidden}");
}

#[test]
fn a_plugin_finds_nothing_hidden_in_random_sites() {
    let all: Vec<_> = (0..100).map(compare_lookups).collect();
    let found: usize = all.iter().map(|(found, _)| found).sum();
    let hidden: usize = all.iter().map(|(_, hidden)| hidden).sum();
    assert!(found > 1_000 && hidden > 200, "{found} {hidden}");
}

#[test]
fn random_sitemaps_are_what_the_rules_say() {
    let all: Vec<_> = (0..200).map(compare).collect();
    let addresses: usize = all.iter().map(|(addresses, _)| addresses).sum();
    let hidden: usize = all.iter().map(|(_, hidden)| hidden).sum();
    assert!(addresses > 1_000 && hidden > 500, "{addresses} {hidden}");
}
