//! The template hierarchy: which templates can show a page, the most specific one first
//! (specs/032-default-theme research R4 to R6, contracts/host-interface.md).

use crate::address::Target;
use crate::content::{ContentKind, Slug, TaxonomySlug, TermId, TypeSlug};
use crate::policy::IdentityName;
use crate::template::TemplateName;
use crate::theme::Offers;

/// The step of a page in the hierarchy: what it shows, as far as that chooses its template. It is made
/// from what the host found, and never from what a visitor wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    shown: Shown,
    front: bool,
    offered: Option<TemplateName>,
}

/// What a page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shown {
    Posts,
    Item(ContentKind, Slug),
    Term(TermId),
    Listing(TypeSlug),
    Author(IdentityName),
    Date,
    Search,
    Nothing,
}

impl Step {
    /// The step of the item of `kind` with `slug`.
    #[must_use]
    pub const fn item(kind: ContentKind, slug: Slug) -> Self {
        Self::showing(Shown::Item(kind, slug))
    }

    /// The step of the page that shows `target`, or that says that nothing is there; `None` for a feed,
    /// which has none, and for an item, whose slug its target does not have: see [`Self::item`].
    #[must_use]
    pub fn of(target: Option<&Target>) -> Option<Self> {
        let shown = match target {
            None => Shown::Nothing,
            Some(Target::Listing(ContentKind::Custom(slug))) => Shown::Listing(*slug),
            // Pages have no listing: theirs would be shown as that of posts is.
            Some(Target::Listing(ContentKind::Post | ContentKind::Page)) => Shown::Posts,
            Some(Target::Term(term)) => Shown::Term(term.clone()),
            Some(Target::Author { name, .. }) => Shown::Author(name.clone()),
            Some(Target::Date { .. }) => Shown::Date,
            Some(Target::Search) => Shown::Search,
            Some(Target::Item(_) | Target::Feed(_)) => return None,
        };
        Some(Self::showing(shown))
    }

    /// The step, at the home address of the site if it `is_front`.
    #[must_use]
    pub fn at_front(self, is_front: bool) -> Self {
        Self {
            front: is_front,
            ..self
        }
    }

    /// The step of an item that is to be shown with the template `offered`, if there is one.
    #[must_use]
    pub fn with_offered(self, offered: Option<TemplateName>) -> Self {
        Self { offered, ..self }
    }

    /// The step, with the offered template only if it is one of `offers`, for the kind of what is shown.
    #[must_use]
    pub fn within(self, offers: &Offers) -> Self {
        let offered = self.offered.clone().filter(|template| {
            let kind = match &self.shown {
                Shown::Item(kind, _) => Some(*kind),
                _ => None,
            };
            kind.is_some_and(|kind| offers.has(template, kind))
        });
        Self { offered, ..self }
    }

    const fn showing(shown: Shown) -> Self {
        Self {
            shown,
            front: false,
            offered: None,
        }
    }

    /// What `template`, one of the [`names`] of this step, was chosen for, without the slug or name of what
    /// is shown: `offered`, `named` for one that is made for just this page, or the template's own name.
    #[must_use]
    pub fn reason<'a>(&self, template: &'a TemplateName) -> &'a str {
        let named =
            |prefix: &str, slug: &str| template.as_str() == format!("{prefix}-{}", ascii(slug));
        if self.offered.as_ref() == Some(template) {
            return "offered";
        }
        let own = match &self.shown {
            Shown::Item(kind, slug) => named(&item_word(*kind), slug.as_str()),
            Shown::Author(name) => named("author", name.as_str()),
            Shown::Term(term) => {
                let word = term_words(term.taxonomy()).remove(0);
                let path = term.path();
                named(&word, path.last()) || named(&word, path.as_str())
            }
            Shown::Posts | Shown::Listing(_) | Shown::Date | Shown::Search | Shown::Nothing => {
                false
            }
        };
        if own { "named" } else { template.as_str() }
    }
}

/// The names of the templates that can show the page of `step`, the most specific one first. A name that no
/// template can have is left out, and none is there twice.
///
/// ```
/// use domain::content::{ContentKind, Slug};
/// use domain::theme::hierarchy::{Step, names};
///
/// let step = Step::item(ContentKind::Page, Slug::new("contact")?);
/// let names: Vec<_> = names(&step).iter().map(ToString::to_string).collect();
/// assert_eq!(names, ["page-contact", "page", "singular", "index"]);
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn names(step: &Step) -> Vec<TemplateName> {
    let mut all: Vec<String> = Vec::new();
    match &step.shown {
        Shown::Posts => all.push("home".to_owned()),
        Shown::Item(kind, slug) => {
            let word = item_word(*kind);
            all.push(format!("{word}-{}", ascii(slug.as_str())));
            all.push(word);
            if *kind != ContentKind::Page {
                all.push("single".to_owned());
            }
            all.push("singular".to_owned());
        }
        Shown::Term(term) => {
            let words = term_words(term.taxonomy());
            let path = term.path();
            for slug in [path.as_str(), path.last()] {
                all.extend(words.first().map(|word| format!("{word}-{}", ascii(slug))));
            }
            all.extend(words);
            all.push("archive".to_owned());
        }
        Shown::Listing(slug) => {
            all.extend([format!("archive-{slug}"), "archive".to_owned()]);
        }
        Shown::Author(name) => {
            let own = format!("author-{name}");
            all.extend([own, "author".to_owned(), "archive".to_owned()]);
        }
        Shown::Date => all.extend(["date", "archive"].map(str::to_owned)),
        Shown::Search => all.push("search".to_owned()),
        Shown::Nothing => all.push("404".to_owned()),
    }
    all.push("index".to_owned());
    let front = step.front.then(|| TemplateName::new("front-page").ok());
    let first = front.flatten().into_iter().chain(step.offered.clone());
    let steps = all.iter().filter_map(|name| TemplateName::new(name).ok());
    let mut names: Vec<TemplateName> = Vec::new();
    // An author's name may end as that of a template of XML does, which shows no page.
    for name in first.chain(steps).filter(|name| !name.is_xml()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The word that the names for items of `kind` begin with.
fn item_word(kind: ContentKind) -> String {
    match kind {
        ContentKind::Post => "single-post".to_owned(),
        ContentKind::Page => "page".to_owned(),
        ContentKind::Custom(slug) => format!("single-{slug}"),
    }
}

/// The names for every term of `taxonomy`; those for one term begin with the first.
fn term_words(taxonomy: &TaxonomySlug) -> Vec<String> {
    if *taxonomy == TaxonomySlug::categories() {
        vec!["category".to_owned()]
    } else if *taxonomy == TaxonomySlug::tags() {
        vec!["tag".to_owned()]
    } else {
        vec![format!("taxonomy-{taxonomy}"), "taxonomy".to_owned()]
    }
}

/// The slugs of `path` as the name of a file can have them: one with letters of other scripts as domain
/// names write it, with `xn--` and its Punycode.
fn ascii(path: &str) -> String {
    let slugs = path.split('/').map(|slug| {
        let coded = Some(slug).filter(|slug| !slug.is_ascii());
        coded
            .and_then(idna::punycode::encode_str)
            .map_or_else(|| slug.to_owned(), |coded| format!("xn--{coded}"))
    });
    slugs.collect::<Vec<_>>().join("/")
}

/// Why a template is never tried, though its name looks like a step of the hierarchy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Never {
    closest: TemplateName,
}

impl Never {
    /// The closest name that can be tried.
    #[must_use]
    pub const fn closest(&self) -> &TemplateName {
        &self.closest
    }
}

/// The words that are names themselves.
const WORDS: [&str; 14] = [
    "front-page",
    "home",
    "index",
    "singular",
    "single",
    "page",
    "archive",
    "category",
    "tag",
    "taxonomy",
    "author",
    "date",
    "search",
    "404",
];

/// Whether the template `name` looks like a step of the hierarchy, or its first part is one or two letters
/// away from the word of one, and it can never be the name of a page of any site: `None` if it can, or if
/// it is the name of something else.
///
/// ```
/// use domain::template::TemplateName;
/// use domain::theme::hierarchy::never;
///
/// let boats = never(&TemplateName::new("category-Boats")?);
/// assert_eq!(boats.map(|never| never.closest().to_string()), Some("category-boats".to_owned()));
/// assert_eq!(never(&TemplateName::new("category-boats")?), None);
/// assert_eq!(never(&TemplateName::new("cards/post")?), None);
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn never(name: &TemplateName) -> Option<Never> {
    let text = name.as_str();
    if name.is_xml() || can_be(text) {
        return None;
    }
    let (first, rest) = text.split_once('-').unwrap_or((text, ""));
    if first.contains('/') {
        return None;
    }
    let word = |found: &str| WORDS.iter().find(|word| meant(found, word)).copied();
    // Only `front-page` has two parts.
    let (word, rest) = match word(text) {
        Some(whole) => (whole, ""),
        None => (word(first)?, rest),
    };
    let corrected = corrected(word, rest);
    // `home-hero` is not a mistake: nothing can follow these words.
    let follows = SPECIFIC.contains(&word) || word == "date" && dated(rest);
    let closest = corrected.or_else(|| (rest.is_empty() || follows).then(|| word.to_owned()))?;
    let closest = TemplateName::new(&closest).ok();
    closest.map(|closest| Never { closest })
}

/// The words after which a slug, a name, or a type can follow.
const SPECIFIC: [&str; 7] = [
    "single", "page", "category", "tag", "taxonomy", "archive", "author",
];

/// Whether `rest` is a year, or a year with a month and a day.
fn dated(rest: &str) -> bool {
    !rest.is_empty() && rest.chars().all(|one| one.is_ascii_digit() || one == '-')
}

/// Whether a page of some site has the template `name`.
fn can_be(name: &str) -> bool {
    if WORDS.contains(&name) {
        return true;
    }
    let Some((word, rest)) = name.split_once('-') else {
        return false;
    };
    match word {
        "page" | "tag" => is_slug(rest),
        "category" => rest.split('/').all(is_slug),
        "author" => IdentityName::new(rest).is_ok(),
        "archive" => is_declared(rest),
        "single" => {
            let kind = |kind: &str| kind == "post" || is_declared(kind);
            kind(rest) || parted(rest).any(|(of, slug)| kind(of) && is_slug(slug))
        }
        "taxonomy" => {
            let (first, below) = rest.split_once('/').unwrap_or((rest, ""));
            let mut below = below.split('/').filter(|_| !below.is_empty());
            let own =
                |taxonomy: &str| TaxonomySlug::new(taxonomy).is_ok_and(|slug| !slug.is_reserved());
            let term = parted(first).any(|(of, slug)| own(of) && is_slug(slug));
            first == rest && own(first) || term && below.all(is_slug)
        }
        _ => false,
    }
}

/// Each way to part `text` at a hyphen.
fn parted(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let places = text.match_indices('-').map(|(at, _)| at);
    places.filter_map(|at| text.get(..at).zip(text.get(at + 1..)))
}

/// Whether a site can declare the type `slug`.
fn is_declared(slug: &str) -> bool {
    TypeSlug::new(slug).is_ok_and(|slug| !slug.is_reserved())
}

/// Whether `text` is what [`ascii`] writes for a slug.
fn is_slug(text: &str) -> bool {
    let coded = text.strip_prefix("xn--");
    let slug = coded.map_or_else(|| Some(text.to_owned()), idna::punycode::decode_to_string);
    slug.is_some_and(|slug| Slug::new(slug.as_str()).is_ok() && ascii(&slug) == text)
}

/// The name of `word` and `rest`, with what is wrong in `rest` corrected, if there is one that can be.
fn corrected(word: &str, rest: &str) -> Option<String> {
    let parts = rest.split('/').map(|part| {
        let slug = Slug::suggest(&part.replace(['_', '.'], "-"));
        slug.map(|slug| ascii(slug.as_str()))
    });
    let rest: Option<Vec<String>> = parts.collect();
    let name = format!("{word}-{}", rest?.join("/"));
    Some(name).filter(|name| can_be(name))
}

/// Whether someone who wrote `found` may have meant `word`: in other letters than small ones, or with one
/// mistake, or two in a long word, as a short one is close to many others.
fn meant(found: &str, word: &str) -> bool {
    edits(&found.to_ascii_lowercase(), word) <= if word.len() < 6 { 1 } else { 2 }
}

/// How many letters have to be added, deleted, or changed with the one after them to make `to` of `from`.
/// One in the place of another counts as two, so that `simple` is not taken for `single`.
fn edits(from: &str, to: &str) -> usize {
    let (from, to) = (from.as_bytes(), to.as_bytes());
    let mut rows: Vec<Vec<usize>> = vec![(0..=to.len()).collect()];
    let at = |rows: &[Vec<usize>], row: usize, column: usize| {
        rows.get(row).and_then(|row| row.get(column)).copied()
    };
    for (row, own) in from.iter().enumerate() {
        let mut next = vec![row + 1];
        for (column, other) in to.iter().enumerate() {
            let swapped = row > 0
                && column > 0
                && from.get(row - 1) == Some(other)
                && to.get(column - 1) == Some(own);
            let costs = [
                at(&rows, row, column).map(|cost| cost + if own == other { 0 } else { 2 }),
                at(&rows, row, column + 1).map(|cost| cost + 1),
                next.last().map(|cost| cost + 1),
                swapped
                    .then(|| at(&rows, row - 1, column - 1).map(|cost| cost + 1))
                    .flatten(),
            ];
            next.extend(costs.into_iter().flatten().min());
        }
        rows.push(next);
    }
    at(&rows, from.len(), to.len()).unwrap_or(usize::MAX)
}
