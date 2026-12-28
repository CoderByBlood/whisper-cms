//! Random histories of a site whose items, patterns, terms, and media depend on one another: after each commit, an
//! updated index is that of a rebuild, and what is refused is refused alike (specs/039-live-content-updates SC-001).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use application::content::SiteRules;
use application::index::{ContentIndex, IndexStore, RecordName, snapshot};
use application::live::{Published, changes};
use application::visibility::Visitors;
use jiff::Timestamp;
use proptest::prelude::{Strategy, any};
use proptest::test_runner::{TestCaseError, TestCaseResult};
use testkit::fakes::{FakeIndexStore, FakeMarkup};

use crate::history::{History, SITE, START, settings};
use crate::nth::Nth;

/// What one edit does: its kind, what it is about, and what that becomes.
pub type Edit = (u8, usize, usize);

/// What the updates of a history did.
#[derive(Debug, Default)]
pub struct Told {
    pub updated: usize,
    pub rebuilt: usize,
    pub refused: usize,
}

/// The items, each with its kind.
/// Those that a site can have; the last of each kind is there only after a rename or an edit.
const ITEMS: [&str; 9] = [
    "posts/a", "posts/b", "posts/c", "posts/d", "pages/a", "pages/b", "pages/c", "posts/e",
    "pages/d",
];
const SLUGS: [&str; 5] = ["one", "two", "three", "four", "five"];
const STATUSES: [&str; 5] = ["published", "published", "published", "draft", "private"];
const DATES: [&str; 3] = [
    "2025-01-02T00:00:00Z",
    "2025-03-04T00:00:00Z",
    "2026-01-03T00:00:00Z",
];
const CATEGORIES: [&str; 4] = ["", "", "tea", "tea/green"];
const PARENTS: [&str; 5] = ["", "", "a", "b", "c"];
/// What a text can have, each of which can be missing or wrong.
const PARTS: [&str; 10] = [
    "Text.",
    "[a](../posts/a.md)",
    "[b](../posts/b.md)",
    "[p](../pages/a.md)",
    "[q](../pages/b.md)",
    "<use-pattern name=\"x\" />",
    "<use-pattern name=\"y\" />",
    "![A cup](../../media/cup.png)",
    "[plan](../../media/plan.pdf)",
    "Other.",
];
const TERMS: [&[(&str, &str)]; 4] = [
    &[("tea", "Tea"), ("tea/green", "Green")],
    &[("tea", "Teas"), ("tea/green", "Green")],
    &[("tea", "Tea"), ("tea/green", "Green"), ("cake", "Cake")],
    &[("tea", "Tea")],
];

fn pick<T: Copy>(from: &[T], place: usize) -> T {
    *from.get(place % from.len()).unwrap()
}

/// What an item is made of, each a place in what it is taken from.
#[derive(Clone, Default)]
struct Item {
    slug: usize,
    status: usize,
    date: usize,
    category: usize,
    parent: usize,
    body: [usize; 2],
    picture: bool,
}

impl Item {
    fn text(&self, path: &str) -> String {
        let mut fields = format!(
            "title = \"T\"\nauthor = \"ana\"\nslug = \"{}\"\nstatus = \"{}\"\n",
            pick(&SLUGS, self.slug),
            pick(&STATUSES, self.status)
        );
        if path.starts_with("pages/") {
            let parent = pick(&PARENTS, self.parent);
            if !parent.is_empty() {
                fields.extend(["parent = \"", parent, "\"\n"]);
            }
        } else {
            fields.extend(["date = ", pick(&DATES, self.date), "\n"]);
            let category = pick(&CATEGORIES, self.category);
            if !category.is_empty() {
                fields.extend(["categories = [\"", category, "\"]\n"]);
            }
        }
        if self.picture {
            fields.push_str("featured_image = { file = \"cup.png\", alt = \"A cup\" }\n");
        }
        let body = self.body.map(|part| pick(&PARTS, part));
        format!("+++\n{fields}+++\n{}\n", body.join("\n"))
    }
}

/// The site at one commit.
#[derive(Clone)]
pub struct State {
    items: BTreeMap<&'static str, Item>,
    patterns: BTreeMap<&'static str, usize>,
    media: BTreeMap<&'static str, usize>,
    terms: usize,
    site: usize,
}

impl State {
    pub fn first() -> Self {
        let item = |(place, path): (usize, &&'static str)| {
            let of = Item {
                slug: place,
                ..Item::default()
            };
            (*path, of)
        };
        Self {
            items: ITEMS.iter().take(7).enumerate().map(item).collect(),
            patterns: [("x", 0), ("y", 9)].into(),
            media: [("cup.png", 0), ("plan.pdf", 0)].into(),
            terms: 0,
            site: 0,
        }
    }

    pub fn apply(&mut self, (what, which, how): Edit) {
        let path = pick(&ITEMS, which);
        match what % 17 {
            // To another name, and sometimes another kind.
            16 => {
                if let Some(item) = self.items.remove(path) {
                    self.items.entry(pick(&ITEMS, how)).or_insert(item);
                }
            }
            0 => {
                self.items.remove(path);
            }
            1 => {
                let name = pick(&["x", "y"], which);
                if how % 6 == 0 {
                    self.patterns.remove(name);
                } else {
                    self.patterns.insert(name, how);
                }
            }
            2 => {
                let name = pick(&["cup.png", "plan.pdf"], which);
                if how % 6 == 0 {
                    self.media.remove(name);
                } else {
                    self.media.insert(name, how);
                }
            }
            3 => self.terms = how,
            4 => self.site = how / 4,
            what => {
                let item = self.items.entry(path).or_default();
                match what {
                    5 | 6 => item.slug = how,
                    7 => item.status = how,
                    8 => item.date = how,
                    9 => item.category = how,
                    10 => item.parent = how,
                    11 => item.picture = how % 2 == 0,
                    12 | 13 => item.body = [how, item.body[0]],
                    _ => item.body = [how, how / 2],
                }
            }
        }
    }

    pub fn written(&self) -> BTreeMap<String, String> {
        let site = pick(
            &[
                "",
                "[permalinks]\nposts = \"/{slug}/\"\n",
                "[permalinks]\nautomatic_redirects = false\n[front_page]\npage = \"a\"\nposts = \"b\"\n",
            ],
            self.site,
        );
        let term = |(path, name): &(&str, &str)| {
            format!("[[terms]]\npath = \"{path}\"\nname = \"{name}\"\n")
        };
        let terms: String = pick(&TERMS, self.terms).iter().map(term).collect();
        let items = { self.items.iter() }
            .map(|(path, item)| (format!("content/{path}.md"), item.text(path)));
        let patterns = { self.patterns.iter() }.map(|(name, part)| {
            let text = pick(&PARTS, *part);
            (format!("content/patterns/{name}.md"), format!("{text}\n"))
        });
        let media =
            { self.media.iter() }.map(|(name, what)| (format!("media/{name}"), format!("m{what}")));
        let filler = |at| {
            let text = format!(
                "+++\ntitle = \"F\"\nauthor = \"ana\"\nslug = \"f{at}\"\nstatus = \"published\"\ndate = 2025-01-02T00:00:00Z\n+++\nF\n"
            );
            (format!("content/posts/f{at}.md"), text)
        };
        { items.chain(patterns).chain(media).chain((0..6).map(filler)) }
            .chain([
                ("site.toml".to_owned(), format!("{SITE}{site}")),
                ("content/taxonomies/categories.toml".to_owned(), terms),
            ])
            .collect()
    }
}

/// Commits to `history` what makes the files `before` those `after`.
pub fn commit(
    history: &History,
    day: i64,
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) {
    let written = { after.iter() }.filter(|(path, text)| before.get(*path) != Some(*text));
    let gone = before.keys().filter(|path| !after.contains_key(*path));
    let changes: Vec<(&str, &str)> = { written.map(|(path, text)| (path.as_str(), text.as_str())) }
        .chain(gone.map(|path| (path.as_str(), "")))
        .collect();
    history.day(day, &changes);
}

/// Checks that nothing is missed when only the items are looked at that can be different: between the two `indexes`
/// of the settings `site`, of which the later is that of `day`, at moments around those at which items appear.
fn same_changes(
    site: &str,
    indexes: [&impl ContentIndex; 2],
    day: i64,
) -> Result<(), TestCaseError> {
    let site = settings(site);
    let at = |days| Timestamp::from_second(START + days * 86_400).unwrap();
    // One item in three appears two days after the start of the year.
    for days in [[1, 1], [1, 2 + day], [4, 4], [4, 0]] {
        let published = |which: usize| Published {
            visitors: Visitors::new(*indexes.get(which).unwrap(), at(*days.get(which).unwrap())),
            rules: SiteRules::of(&site),
            markup: &FakeMarkup,
        };
        let told = |alike| changes(&published(0), &published(1), alike).unwrap();
        proptest::prop_assert_eq!(told(true), told(false));
    }
    Ok(())
}

/// Makes a commit of each of `steps` and updates to it, against a rebuild of the same commit.
pub fn is_as_rebuilt(steps: &[Vec<Edit>]) -> Result<Told, TestCaseError> {
    let history = History::new();
    let mut state = State::first();
    let mut before: BTreeMap<String, String> = BTreeMap::new();
    let store = FakeIndexStore::default();
    let mut told = Told::default();
    // The settings of the served index, which are not those of a commit that was refused.
    let mut served_site = None;
    for (day, edits) in (0..).zip(std::iter::once(&Vec::new()).chain(steps)) {
        for edit in edits {
            state.apply(*edit);
        }
        let after = state.written();
        commit(&history, day, &before, &after);
        let site = after.get("site.toml").unwrap();
        let whole = FakeIndexStore::default();
        let rebuilt = history.rebuild(site, &whole);
        if day == 0 {
            history.rebuild(site, &store).unwrap();
            served_site = Some(site.clone());
        } else {
            let served = Nth::never(store.open().unwrap());
            match (history.update(site, (&store, &served)), rebuilt) {
                (Ok(updated), Ok(rebuilt)) => {
                    let (there, whole) = (store.open().unwrap(), whole.open().unwrap());
                    proptest::prop_assert_eq!(&updated.build, &rebuilt.build);
                    proptest::prop_assert_eq!(snapshot(&there), snapshot(&whole));
                    let (then, now) = (served.states().unwrap(), there.states().unwrap());
                    proptest::prop_assert_eq!(&now, &whole.states().unwrap());
                    proptest::prop_assert_eq!(there.former(), whole.former());
                    if served_site.replace(site.clone()).as_ref() == Some(site) {
                        same_changes(site, [&served.index, &there], day)?;
                    }
                    // Whatever differs is told.
                    let differs = then
                        .keys()
                        .chain(now.keys())
                        .filter(|name| then.get(name) != now.get(name));
                    let differs: BTreeSet<_> = differs
                        .filter_map(|name| match name {
                            RecordName::Item(id) => Some(id.clone()),
                            _ => None,
                        })
                        .collect();
                    proptest::prop_assert!(updated.changed.is_superset(&differs));
                    if updated.rebuilt {
                        told.rebuilt += 1;
                    } else {
                        told.updated += 1;
                    }
                }
                (Err(refused), Err(whole)) => {
                    proptest::prop_assert_eq!(refused, whole);
                    proptest::prop_assert_eq!(
                        snapshot(&store.open().unwrap()),
                        snapshot(&served.index)
                    );
                    told.refused += 1;
                }
                (update, whole) => {
                    return Err(TestCaseError::fail(format!("{update:?} but {whole:?}")));
                }
            }
        }
        before = after;
    }
    Ok(told)
}

/// Some histories of three to eight commits, each of which has one that certainly edits the configuration.
pub fn histories() -> impl Strategy<Value = Vec<Vec<Edit>>> {
    let edit = (any::<u8>(), 0_usize..12, 0_usize..12);
    let steps = proptest::collection::vec(proptest::collection::vec(edit, 1..3), 3..9);
    let configured = (0_usize..8, 0_usize..12);
    (steps, configured).prop_map(|(mut steps, (step, how))| {
        let step = step % steps.len();
        if let Some(edits) = steps.get_mut(step) {
            edits.push((4, 0, how));
        }
        steps
    })
}

/// Checks `cases` random histories, among which there are enough of each outcome.
pub fn check(cases: u32) {
    let told = std::cell::RefCell::new(Told::default());
    let config = proptest::test_runner::Config {
        cases,
        failure_persistence: None,
        ..Default::default()
    };
    let mut runner = proptest::test_runner::TestRunner::new(config);
    let ran = runner.run(&histories(), |steps| -> TestCaseResult {
        let one = is_as_rebuilt(&steps)?;
        let mut told = told.borrow_mut();
        told.updated += one.updated;
        told.rebuilt += one.rebuilt;
        told.refused += one.refused;
        Ok(())
    });
    assert!(ran.is_ok(), "{ran:?}");
    let told = told.into_inner();
    let cases = usize::try_from(cases).unwrap();
    assert!(told.updated > cases, "{told:?}");
    assert!(told.refused > cases / 4, "{told:?}");
    assert!(told.rebuilt > cases / 20, "{told:?}");
}

#[cfg(debug_assertions)]
#[test]
fn an_updated_index_is_that_of_a_rebuild() {
    check(100);
}
