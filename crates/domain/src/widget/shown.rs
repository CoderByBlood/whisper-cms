//! What visitors see of a widget of the core (data-model.md, *Rules of showing*).

use crate::menu::ShownEntry;
use crate::template::CleanedHtml;

/// A link, with the text that it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// What visitors read.
    pub name: String,
    /// Where it leads.
    pub address: String,
}

/// The date of an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownDate {
    /// The moment, in UTC.
    pub instant: String,
    /// The day in the site's time zone, such as `2026-12-26`.
    pub day: String,
}

/// An item in a list of the newest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownItem {
    /// Its title and address.
    pub link: Link,
    /// Its date, if the owner wants it shown.
    pub date: Option<ShownDate>,
}

/// A term in a list of categories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownTerm {
    /// Its name, and the address of its archive.
    pub link: Link,
    /// How many items its archive has, if the owner wants it shown.
    pub count: Option<u64>,
    /// The terms below it, in order.
    pub below: Vec<Self>,
}

/// A term in a tag cloud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownTag {
    /// Its name, and the address of its archive.
    pub link: Link,
    /// How many items its archive has.
    pub count: u64,
    /// How large it is, from 1 to 5.
    pub size: u8,
}

/// A month or a year in a list of archives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownPeriod {
    /// The year.
    pub year: i16,
    /// The month, from 1 to 12; `None` for a whole year.
    pub month: Option<i8>,
    /// The address of its archive.
    pub address: String,
    /// How many posts are in it, if the owner wants it shown.
    pub count: Option<u64>,
}

impl ShownPeriod {
    /// The period in numbers, such as `2026-12` or `2026`.
    #[must_use]
    pub fn name(&self) -> String {
        let year = format!("{:04}", self.year);
        self.month
            .map_or(year.clone(), |month| format!("{year}-{month:02}"))
    }
}

/// What a widget of the core shows at a moment. It has only what visitors see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The newest items, the newest first.
    RecentPosts(Vec<ShownItem>),
    /// Terms, each with those below it, or all in one list.
    Categories(Vec<ShownTerm>),
    /// Terms by their names.
    TagCloud(Vec<ShownTag>),
    /// The address of the search page.
    Search(String),
    /// Periods, the newest first.
    Archives(Vec<ShownPeriod>),
    /// The owner's HTML, cleaned.
    Html(CleanedHtml),
    /// The entries of a menu.
    Menu(Vec<ShownEntry>),
}

impl Shown {
    /// Whether there is nothing in it, so that the widget is left out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::RecentPosts(items) => items.is_empty(),
            Self::Categories(terms) => terms.is_empty(),
            Self::TagCloud(tags) => tags.is_empty(),
            Self::Search(_) => false,
            Self::Archives(periods) => periods.is_empty(),
            Self::Html(html) => html.as_str().trim().is_empty(),
            Self::Menu(entries) => entries.is_empty(),
        }
    }

    /// Every address that a link of it has, in order. A form and the owner's HTML have none that is
    /// marked on a page.
    #[must_use]
    pub fn addresses(&self) -> Vec<&str> {
        let mut found = Vec::new();
        match self {
            Self::RecentPosts(items) => {
                found.extend(items.iter().map(|item| item.link.address.as_str()));
            }
            Self::Categories(terms) => terms.iter().for_each(|term| below(term, &mut found)),
            Self::TagCloud(tags) => found.extend(tags.iter().map(|tag| tag.link.address.as_str())),
            Self::Archives(periods) => {
                found.extend(periods.iter().map(|period| period.address.as_str()));
            }
            Self::Menu(entries) => entries.iter().for_each(|entry| under(entry, &mut found)),
            Self::Search(_) | Self::Html(_) => {}
        }
        found
    }
}

/// Puts the addresses of `term` and of those below it into `found`.
fn below<'a>(term: &'a ShownTerm, found: &mut Vec<&'a str>) {
    found.push(&term.link.address);
    term.below.iter().for_each(|term| below(term, found));
}

/// Puts the addresses of `entry` and of those below it into `found`.
fn under<'a>(entry: &'a ShownEntry, found: &mut Vec<&'a str>) {
    found.extend(entry.address.as_deref());
    entry.below.iter().for_each(|entry| under(entry, found));
}

/// How large each tag is that has as many items as `counts` says: from 1 for the fewest to 5 for the
/// most, in even steps and whole numbers, so that every platform gives the same. If all have as many,
/// each is 1.
///
/// ```
/// use domain::widget::sizes;
///
/// assert_eq!(sizes(&[1, 5, 3]), [1, 5, 3]);
/// assert_eq!(sizes(&[7, 7]), [1, 1]);
/// ```
#[must_use]
pub fn sizes(counts: &[u64]) -> Vec<u8> {
    let least = counts.iter().copied().min().unwrap_or_default();
    let most = counts.iter().copied().max().unwrap_or_default();
    // Above the most only if all are equal, where the division gives 0.
    let range = u128::from(most - least).max(1);
    let size = |count: &u64| u128::from(count - least) * 4 / range + 1;
    let sizes = counts.iter().map(size);
    sizes.map(|size| u8::try_from(size).unwrap_or(5)).collect()
}
