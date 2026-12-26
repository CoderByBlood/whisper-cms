//! What visitors see of a menu, read plainly from the rules of specs/034-navigation-menus: the definition that
//! the host's menus are checked against (SC-004). It shares no code with `domain`.

use crate::random_answers::{below, one};

/// Addresses as an owner may write them. The site is at `https://example.com/`.
const WRITTEN: [&str; 14] = [
    "/",
    "/p0/",
    "/P0",
    "/p1",
    "/p2/#team",
    "/p1/?a=1",
    "/?a=1",
    "https://example.com/p0/",
    "https://example.com/",
    "https://example.com/category/boats?a=2",
    "https://other.example/p0/",
    "mailto:ana@example.com",
    "tel:+4312345",
    "/gone/",
];

/// The address of the archive of the one category that there is.
pub const BOATS: &str = "/category/boats/";

/// A page of the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainPage {
    /// The number of the page that it is below, which is smaller than its own.
    pub parent: Option<usize>,
    /// The day of June 2026 from which it is published, 0 for always; `None` for a draft.
    pub from: Option<u8>,
}

/// A site. The page number `n` has the slug `pn` and the title `Page n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlainSite {
    /// Its pages.
    pub pages: Vec<PlainPage>,
    /// The front page, and the posts page.
    pub front: Option<(usize, Option<usize>)>,
    /// The day from which the only recipe, and the only post with the tag `hot`, are published; `None` for drafts.
    pub first: Option<u8>,
}

/// Where an entry leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlainTarget {
    /// Nowhere: it is a heading.
    Nowhere,
    /// To the home address.
    Front,
    /// To the page with this number, which may not be there.
    Page(usize),
    /// To the archive of a category.
    Category(&'static str),
    /// To the archive of the tag `hot`, which is there with the first item that has it.
    Hot,
    /// To the listing of the posts.
    Posts,
    /// To the listing of the recipes, which is there with the first of them.
    Recipes,
    /// To an address as it is written.
    Address(&'static str),
}

/// An entry of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainEntry {
    /// Its own label.
    pub label: Option<String>,
    /// Where it leads.
    pub target: PlainTarget,
    /// Those below it.
    pub below: Vec<PlainEntry>,
}

/// An entry as visitors see it: how far below the top it is, its label, its address, whether it is current,
/// and whether the current one is below it.
pub type PlainShown = (usize, String, Option<String>, bool, bool);

impl PlainSite {
    /// Whether visitors see the page number `page` on `day`: it, and every page above it, is published.
    #[must_use]
    pub fn sees(&self, page: usize, day: u8) -> bool {
        let Some(found) = self.pages.get(page) else {
            return false;
        };
        let published = found.from.is_some_and(|from| from <= day);
        published && found.parent.is_none_or(|parent| self.sees(parent, day))
    }

    /// The address of the page number `page`, which visitors see.
    #[must_use]
    pub fn address(&self, page: usize) -> String {
        if self.front.is_some_and(|(front, _)| front == page) {
            return "/".to_owned();
        }
        let mut address = format!("p{page}/");
        let mut above = self.pages.get(page).and_then(|page| page.parent);
        while let Some(parent) = above {
            address = format!("p{parent}/{address}");
            above = self.pages.get(parent).and_then(|page| page.parent);
        }
        format!("/{address}")
    }

    /// The address and the name of `target` on `day`, if visitors see it.
    fn seen(&self, target: &PlainTarget, day: u8) -> Option<(Option<String>, String)> {
        let (address, name) = match target {
            PlainTarget::Nowhere => return Some((None, String::new())),
            PlainTarget::Front => ("/".to_owned(), "Example".to_owned()),
            PlainTarget::Page(page) if self.sees(*page, day) => {
                (self.address(*page), format!("Page {page}"))
            }
            PlainTarget::Category("boats") => (BOATS.to_owned(), "boats".to_owned()),
            PlainTarget::Hot if self.has_first(day) => ("/tag/hot/".to_owned(), "hot".to_owned()),
            PlainTarget::Recipes if self.has_first(day) => {
                ("/recipes/".to_owned(), "Recipes".to_owned())
            }
            PlainTarget::Page(_)
            | PlainTarget::Category(_)
            | PlainTarget::Hot
            | PlainTarget::Recipes => return None,
            PlainTarget::Posts => (self.posts(day)?, "Posts".to_owned()),
            PlainTarget::Address(address) => ((*address).to_owned(), String::new()),
        };
        Some((Some(address), name))
    }

    fn has_first(&self, day: u8) -> bool {
        self.first.is_some_and(|first| first <= day)
    }

    /// The address of the listing of the posts on `day`: that of the posts page while visitors see it and the
    /// front page, none while they see only the front page, and the home address otherwise.
    #[must_use]
    pub fn posts(&self, day: u8) -> Option<String> {
        match self.front {
            Some((front, posts)) if self.sees(front, day) => posts
                .filter(|posts| self.sees(*posts, day))
                .map(|posts| self.address(posts)),
            _ => Some("/".to_owned()),
        }
    }
}

/// What visitors see of `entries` on `day`, on the page at `here`, an address of the site with a query if the
/// request had one, or on none.
#[must_use]
pub fn plain_menu(
    site: &PlainSite,
    entries: &[PlainEntry],
    day: u8,
    here: Option<&str>,
) -> Vec<PlainShown> {
    let mut shown = Vec::new();
    add(site, entries, day, here, 0, &mut shown);
    shown
}

/// Adds what visitors see of `entries`, which are `depth` below the top, and gives whether one of them, or
/// of those below them, is current.
fn add(
    site: &PlainSite,
    entries: &[PlainEntry],
    day: u8,
    here: Option<&str>,
    depth: usize,
    shown: &mut Vec<PlainShown>,
) -> bool {
    let mut any = false;
    for entry in entries {
        let Some((address, name)) = site.seen(&entry.target, day) else {
            continue;
        };
        let mut under = Vec::new();
        let above = add(site, &entry.below, day, here, depth + 1, &mut under);
        if address.is_none() && under.is_empty() {
            continue;
        }
        let label = entry.label.clone().unwrap_or(name);
        let current = address.as_deref().zip(here);
        let current = current.is_some_and(|(address, here)| leads(address, here));
        shown.push((depth, label, address, current, above));
        shown.append(&mut under);
        any = any || current || above;
    }
    any
}

/// Whether `address` leads to the page at `here`.
fn leads(address: &str, here: &str) -> bool {
    let path = |whole: &str| {
        let whole = whole
            .strip_prefix("https://example.com")
            .unwrap_or(whole)
            .to_lowercase();
        let (path, query) = whole.split_once('?').unwrap_or((&whole, ""));
        (path.trim_end_matches('/').to_owned(), query.to_owned())
    };
    let ((there, asks), (page, query)) = (path(address), path(here));
    !address.contains('#') && there == page && (asks.is_empty() || asks == query)
}

/// A random site: up to eight pages, some below others, of which about a third are drafts or come later.
#[must_use]
pub fn random_site(state: &mut u64) -> PlainSite {
    let count = 2 + below(state, 7);
    let pages: Vec<PlainPage> = (0..count)
        .map(|at| PlainPage {
            parent: (at > 1 && below(state, 2) == 0).then(|| below(state, at)),
            from: match below(state, 6) {
                0 => None,
                1 => Some(u8::try_from(2 + below(state, 20)).unwrap_or(2)),
                _ => Some(0),
            },
        })
        .collect();
    let front = (below(state, 2) == 0).then(|| (0, (below(state, 3) != 0).then_some(1)));
    let first = (below(state, 3) != 0).then(|| u8::try_from(1 + below(state, 20)).unwrap_or(1));
    PlainSite {
        pages,
        front,
        first,
    }
}

/// Random entries, at most four on each of up to `levels` levels.
#[must_use]
pub fn random_entries(state: &mut u64, levels: usize) -> Vec<PlainEntry> {
    let count = below(state, 5);
    let entries = (0..count).filter_map(|_| {
        let target = match below(state, 12) {
            0 | 1 => PlainTarget::Nowhere,
            2 => PlainTarget::Front,
            3..=5 => PlainTarget::Page(below(state, 10)),
            6 => PlainTarget::Category(["boats", "gone"].get(below(state, 2)).unwrap_or(&"gone")),
            7 => PlainTarget::Posts,
            8 => PlainTarget::Hot,
            9 => PlainTarget::Recipes,
            _ => PlainTarget::Address(one(state, &WRITTEN)),
        };
        let deeper = levels > 1 && below(state, 5) < 3;
        let below_it = if deeper {
            random_entries(state, levels - 1)
        } else {
            Vec::new()
        };
        let needs = matches!(target, PlainTarget::Nowhere | PlainTarget::Address(_));
        let label = needs || below(state, 3) == 0;
        let label = label.then(|| format!("L{}", below(state, 1_000)));
        // Nobody can write a heading with nothing below it.
        let written = target != PlainTarget::Nowhere || !below_it.is_empty();
        written.then_some(PlainEntry {
            label,
            target,
            below: below_it,
        })
    });
    entries.collect()
}
