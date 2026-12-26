//! What visitors see of the widgets of the core, read plainly from the rules of
//! specs/035-theme-regions-widgets: the definition that the host's widgets are checked against (SC-003). It
//! shares no code with `domain`.

use std::collections::{BTreeMap, BTreeSet};

use crate::random_answers::{below, one};

/// The categories of the site, each after the one that it is below.
pub const CATEGORIES: [&str; 7] = [
    "boats",
    "boats/motor",
    "boats/sail",
    "boats/sail/old",
    "boats-old",
    "cars",
    "cars/old",
];

/// The tags that posts may have.
const TAGS: [&str; 6] = ["a", "b", "b2", "c", "d-e", "z"];

/// The days on which posts are published, in UTC, which is the zone of the site.
const DAYS: [&str; 12] = [
    "2019-12-31",
    "2020-01-01",
    "2024-02-29",
    "2024-03-01",
    "2026-01-31",
    "2026-02-01",
    "2026-05-31",
    "2026-06-01",
    "2026-06-05",
    "2026-06-05",
    "2026-06-12",
    "2026-06-20",
];

/// A post. The one with the number `n` has the slug `pn` and the title `Post n`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainPost {
    /// The day from whose beginning it is published.
    pub day: &'static str,
    /// Whether it is a draft.
    pub draft: bool,
    /// Whether it is first in the listing of the posts, which makes no difference to widgets.
    pub sticky: bool,
    /// Its categories.
    pub categories: BTreeSet<&'static str>,
    /// Its tags.
    pub tags: BTreeSet<&'static str>,
}

/// A widget of the core that lists something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlainWidget {
    /// The newest posts, or those in a category or one below it, with their dates or not.
    Recent(Option<&'static str>, usize, bool),
    /// The categories, with their counts or not, below each other or not.
    Categories(bool, bool),
    /// The most used tags, or categories.
    Cloud(bool, usize),
    /// The months, or years, that have posts, with their counts or not.
    Archives(bool, usize, bool),
}

/// Something in a widget as visitors see it: how far below the top it is, its name, its address, and what
/// else is told of it, separated by spaces.
pub type PlainLine = (usize, String, String, String);

impl PlainPost {
    /// Whether visitors see it at the beginning of the day `now`.
    fn seen(&self, now: &str) -> bool {
        !self.draft && self.day <= now
    }
}

/// The address of the post number `number`, which is `post`.
#[must_use]
pub fn plain_address(number: usize, post: &PlainPost) -> String {
    format!("/{}/p{number}/", post.day.replace('-', "/"))
}

/// Whether the category or tag `term` is `above` or below it.
fn within(term: &str, above: &str) -> bool {
    term == above || term.starts_with(&format!("{above}/"))
}

/// How many of `seen` each term has, of the categories or the tags. A category has those below it too.
fn counted(seen: &[(usize, &PlainPost)], tags: bool) -> BTreeMap<&'static str, usize> {
    let all: &[&str] = if tags { &TAGS } else { &CATEGORIES };
    let count = |term: &str| {
        let has = |post: &PlainPost| {
            let terms = if tags { &post.tags } else { &post.categories };
            terms.iter().any(|one| within(one, term))
        };
        seen.iter().filter(|(_, post)| has(post)).count()
    };
    let counts = all.iter().map(|term| (*term, count(term)));
    counts.filter(|(_, count)| *count > 0).collect()
}

/// The name of a term: the last part of its path.
fn name(term: &str) -> String {
    term.rsplit('/').next().unwrap_or(term).to_owned()
}

/// What visitors see of `widget` on a site with `posts` at the beginning of the day `now`; nothing if it is left
/// out.
#[must_use]
pub fn plain_widget(posts: &[PlainPost], widget: &PlainWidget, now: &str) -> Vec<PlainLine> {
    let seen: Vec<_> = posts
        .iter()
        .enumerate()
        .filter(|(_, post)| post.seen(now))
        .collect();
    let of = |term: &str, tags: bool| {
        let base = if tags { "tag" } else { "category" };
        format!("/{base}/{term}/")
    };
    let told = |count: usize, tell: bool| {
        if tell {
            count.to_string()
        } else {
            String::new()
        }
    };
    match widget {
        PlainWidget::Recent(term, count, dates) => {
            let has = |post: &PlainPost| {
                term.is_none_or(|term| post.categories.iter().any(|one| within(one, term)))
            };
            let mut found: Vec<_> = seen.into_iter().filter(|(_, post)| has(post)).collect();
            found.sort_by_key(|(number, post)| (std::cmp::Reverse(post.day), format!("p{number}")));
            let lines = found.into_iter().take(*count).map(|(number, post)| {
                let date = if *dates {
                    format!("{}T00:00:00Z", post.day)
                } else {
                    String::new()
                };
                let address = plain_address(number, post);
                (0, format!("Post {number}"), address, date)
            });
            lines.collect()
        }
        PlainWidget::Categories(counts, nested) => {
            let found = counted(&seen, false);
            let shown = CATEGORIES
                .iter()
                .filter_map(|term| found.get_key_value(term));
            let lines = shown.map(|(term, count)| {
                let depth = if *nested {
                    term.matches('/').count()
                } else {
                    0
                };
                (depth, name(term), of(term, false), told(*count, *counts))
            });
            lines.collect()
        }
        PlainWidget::Cloud(tags, count) => {
            let mut found: Vec<_> = counted(&seen, *tags).into_iter().collect();
            found.sort_by_key(|(term, uses)| {
                (std::cmp::Reverse(*uses), name(term), of(term, *tags))
            });
            found.truncate(*count);
            let uses = || found.iter().map(|(_, uses)| *uses);
            let (least, most) = (uses().min().unwrap_or(0), uses().max().unwrap_or(0));
            let size =
                |uses: usize| 1 + (4 * (uses - least)).checked_div(most - least).unwrap_or(0);
            let mut lines: Vec<_> = found
                .iter()
                .map(|(term, uses)| {
                    let more = format!("{uses} {}", size(*uses));
                    (0, name(term), of(term, *tags), more)
                })
                .collect();
            lines.sort_by_key(|(_, name, address, _)| (name.clone(), address.clone()));
            lines
        }
        PlainWidget::Archives(years, count, counts) => {
            let length = if *years { 4 } else { 7 };
            let mut found: BTreeMap<&str, usize> = BTreeMap::new();
            for (_, post) in seen {
                let period = post.day.get(..length).unwrap_or_default();
                *found.entry(period).or_default() += 1;
            }
            let lines = found.into_iter().rev().take(*count).map(|(period, posts)| {
                let address = format!("/{}/", period.replace('-', "/"));
                (0, period.to_owned(), address, told(posts, *counts))
            });
            lines.collect()
        }
    }
}

/// Up to twelve random posts, of which some are drafts and some come later.
#[must_use]
pub fn random_posts(state: &mut u64) -> Vec<PlainPost> {
    let count = below(state, 13);
    let posts = (0..count).map(|_| {
        let mut some = |all: &[&'static str]| -> BTreeSet<&'static str> {
            (0..below(state, 4)).map(|_| one(state, all)).collect()
        };
        let (categories, tags) = (some(&CATEGORIES), some(&TAGS));
        PlainPost {
            day: one(state, &DAYS),
            draft: below(state, 6) == 0,
            sticky: below(state, 4) == 0,
            categories,
            tags,
        }
    });
    posts.collect()
}

/// A random widget.
#[must_use]
pub fn random_widget(state: &mut u64) -> PlainWidget {
    let kind = below(state, 4);
    let (one_of_two, other) = (below(state, 2) == 0, below(state, 2) == 0);
    let count = 1 + below(state, 8);
    match kind {
        0 => {
            let term = one_of_two.then(|| one(state, &CATEGORIES));
            PlainWidget::Recent(term, count, other)
        }
        1 => PlainWidget::Categories(one_of_two, other),
        2 => PlainWidget::Cloud(one_of_two, count),
        _ => PlainWidget::Archives(one_of_two, count, other),
    }
}
