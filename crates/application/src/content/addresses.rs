//! The addresses of a site's items, and the problems they have: two items, or an item and a
//! term's archive or a listing, with one address; an address of the shape of an archive or a
//! numbered page; and a post whose structure needs a category it does not have
//! (specs/014-permalinks-url-resolution research R7).

use std::collections::BTreeMap;
use std::path::Path;

use domain::address::{Address, AddressContext, AddressKey, Addresses, Reserved, Target, Token};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentSet, ContentStatus, MAX_PAGE_LEVELS,
    Page, Slug, TaxonomySlug, TermSet,
};

use super::{CheckedContent, SiteRules};
use crate::configuration::redirects::site_path;
use crate::configuration::walk::shown;
use crate::configuration::{Position, Problem, ProblemCode};

/// The pages of a site, by their kind and path.
pub(crate) type Pages<'a> = BTreeMap<(ContentKind, &'a ContentPath), &'a Page>;

/// The pages of `set` by kind and path, for finding a page's parents.
pub(crate) fn pages_of(set: &ContentSet) -> Pages<'_> {
    set.pages()
        .map(|page| ((page.kind(), page.path()), page))
        .collect()
}

/// What an item's addresses take from the rest of the site: the slugs of its page's ancestors,
/// top first, and its category (specs/014-permalinks-url-resolution data-model.md).
pub(crate) fn item_context(
    pages: &BTreeMap<(ContentKind, &ContentPath), &Page>,
    terms: &TermSet,
    item: &ContentItem,
) -> AddressContext {
    let mut ancestors: Vec<Slug> = match item {
        ContentItem::Page(page) => std::iter::successors(Some(page), |page| {
            page.parent()
                .and_then(|parent| pages.get(&(page.kind(), parent)).copied())
        })
        .skip(1)
        .take(MAX_PAGE_LEVELS)
        .map(|ancestor| ancestor.details().slug.clone())
        .collect(),
        ContentItem::Post(_) => Vec::new(),
    };
    ancestors.reverse();
    AddressContext {
        ancestors,
        category: terms.category(&item.id()).cloned(),
    }
}

/// Where an item's problems are reported: its place among the folder's entries, its file, the
/// file as reports name it, and where its slug is written.
pub(super) struct ItemPlace<'a> {
    pub(super) entry: usize,
    pub(super) file: &'a Path,
    pub(super) shown: String,
    pub(super) slug: Option<Position>,
}

/// What else has an address an item may collide with.
enum Other<'a> {
    Item(&'a ItemPlace<'a>),
    Term(&'a TaxonomySlug, String),
    Listing(ContentKind),
    Search,
}

impl Other<'_> {
    /// What the address is, in words.
    fn described(&self) -> String {
        match self {
            Self::Item(other) => format!("the address of `{}`", other.shown),
            Self::Term(taxonomy, path) => {
                let noun = if **taxonomy == TaxonomySlug::categories() {
                    "the category".to_owned()
                } else if **taxonomy == TaxonomySlug::tags() {
                    "the tag".to_owned()
                } else {
                    format!("the `{taxonomy}` term")
                };
                format!("the archive of {noun} `{path}`")
            }
            Self::Listing(kind) => format!("the listing of `{}`", kind.folder()),
            Self::Search => "the search page (`search.base`)".to_owned(),
        }
    }
}

/// The addresses of the archives of `terms` and of the listings, with what is there.
fn archives<'a>(
    addresses: Addresses<'a>,
    rules: SiteRules<'a>,
    terms: &TermSet,
) -> Vec<(Address, Other<'a>)> {
    let of_terms = rules.taxonomies.iter().flat_map(|taxonomy| {
        terms.terms(taxonomy.slug()).map(move |term| {
            let path = term.id().path().as_str().to_owned();
            let other = Other::Term(taxonomy.slug(), path);
            (addresses.term(term.id()), other)
        })
    });
    let listings = rules.types.kinds().filter_map(|kind| {
        let listing = addresses.listing(kind)?;
        Some((listing, Other::Listing(kind)))
    });
    let search = addresses.search().map(|search| (search, Other::Search));
    of_terms.chain(listings).chain(search).collect()
}

/// Every address of the content in `checked`, of the site at `repository`, with what is there in words.
pub(crate) fn named_addresses(
    checked: &CheckedContent,
    rules: SiteRules<'_>,
    repository: &Path,
) -> Vec<(Address, String)> {
    let addresses = Addresses::new(rules.permalinks, rules.types, rules.taxonomies, rules.zone);
    let pages = pages_of(&checked.set);
    let items = checked.set.items().filter_map(|item| {
        let address = addresses.item(item, &item_context(&pages, &checked.terms, item));
        address
            .zip(checked.files.get(&item.id()))
            .map(|(address, file)| {
                let shown = file_shown(file, repository);
                (address, format!("the address of `{shown}`"))
            })
    });
    let archives = archives(addresses, rules, &checked.terms).into_iter();
    items
        .chain(archives.map(|(address, other)| (address, other.described())))
        .collect()
}

/// `file` relative to `repository`, written with `/` on every platform, as other messages name files.
pub(super) fn file_shown(file: &Path, repository: &Path) -> String {
    file.strip_prefix(repository)
        .unwrap_or(file)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The address problems of the items of `set`, each at its item's file, and of the declared
/// redirects that hide what an address names, at `site`: the place of their problems, and the
/// site configuration's file.
pub(super) fn address_problems(
    set: &ContentSet,
    terms: &TermSet,
    rules: SiteRules<'_>,
    places: &BTreeMap<ContentId, ItemPlace<'_>>,
    site: (usize, &Path),
) -> Vec<(usize, Problem)> {
    let addresses = Addresses::new(rules.permalinks, rules.types, rules.taxonomies, rules.zone);
    let pages = pages_of(set);
    let with_addresses: Vec<(&ItemPlace<'_>, &ContentItem, Option<Address>)> = set
        .items()
        .filter_map(|item| {
            places.get(&item.id()).map(|place| {
                let address = addresses.item(item, &item_context(&pages, terms, item));
                (place, item, address)
            })
        })
        .collect();
    // Every address an item may collide with: other items', term archives', and listings'.
    let mut taken: BTreeMap<AddressKey, Vec<Other<'_>>> = BTreeMap::new();
    for (place, _, address) in &with_addresses {
        if let Some(address) = address {
            taken
                .entry(address.key())
                .or_default()
                .push(Other::Item(place));
        }
    }
    for (address, other) in archives(addresses, rules, terms) {
        taken.entry(address.key()).or_default().push(other);
    }
    let hiding = hiding_redirects(set, &taken, addresses, rules, site);
    with_addresses
        .iter()
        .filter_map(|(place, item, address)| {
            let problem = match address {
                None => no_address(item, terms, rules, place),
                // A collision first: an item at a term's archive collides with it, though the
                // address is also under the taxonomy's base.
                Some(address) => taken
                    .get(&address.key())
                    .and_then(|others| {
                        others
                            .iter()
                            .find(|other| {
                                !matches!(other, Other::Item(same) if same.file == place.file)
                            })
                            .map(|other| collision(address, other, place))
                    })
                    .or_else(|| {
                        addresses
                            .reserved(address)
                            .map(|reserved| reserved_address(address, &reserved, place))
                    }),
            };
            problem.map(|problem| (place.entry, problem))
        })
        .chain(hiding)
        .collect()
}

/// The problems of the declared redirects from an address in `taken`: visitors would still see
/// what is there, so the redirect would never be followed. Those from below the search page are
/// problems too, as its further pages are there, and those from the feed of something in `taken` or of
/// an author of `set`.
fn hiding_redirects(
    set: &ContentSet,
    taken: &BTreeMap<AddressKey, Vec<Other<'_>>>,
    addresses: Addresses<'_>,
    rules: SiteRules<'_>,
    (entry, file): (usize, &Path),
) -> Vec<(usize, Problem)> {
    let of_feed = |from: &Address| {
        let page = addresses.feed_page(from)?;
        let archive = taken.get(&page).into_iter().flatten();
        let mut archive =
            archive.filter(|other| matches!(other, Other::Term(..) | Other::Listing(_)));
        let author = || {
            let mut authors = set.posts().map(|post| &post.details().author);
            let author = authors.find(|name| {
                let archive = addresses.target(&Target::Author {
                    kind: ContentKind::Post,
                    name: (*name).clone(),
                });
                archive.is_some_and(|archive| archive.key() == page)
            });
            author.map(|name| format!("the author `{name}`"))
        };
        let of = archive.next().map(Other::described).or_else(author)?;
        Some(format!("a feed of {of} (`feeds.base`)"))
    };
    rules
        .redirects
        .declared()
        .iter()
        .enumerate()
        .filter_map(|(place, redirect)| {
            let key = redirect.from().key();
            let there = taken.get(&key).and_then(|others| others.first());
            let there = there.map(Other::described);
            let there = there.or_else(|| of_feed(redirect.from())).or_else(|| {
                let reserved = addresses.reserved(redirect.from())?;
                (reserved == Reserved::SearchBase)
                    .then(|| "below the search page (`search.base`)".to_owned())
            })?;
            let from = shown(&site_path(redirect.from(), rules.base));
            let message = format!("`{from}` is {there}");
            let problem = Problem::new(ProblemCode::RedirectHidesContent, file, message)
                .setting(format!("redirects[{place}].from"))
                .help(Some(
                    "remove the redirect, or give what is there another address".to_owned(),
                ));
            Some((entry, problem))
        })
        .collect()
}

/// `problem` at `place`'s slug, where it is written.
fn at_slug(problem: Problem, place: &ItemPlace<'_>) -> Problem {
    let problem = problem.setting("slug").help(Some(
        "change the item's slug or path, or the base or structure in `site.toml`".to_owned(),
    ));
    match place.slug {
        Some(position) => problem.at(position),
        None => problem,
    }
}

/// The problem of an item at `address`, which `other` has too.
fn collision(address: &Address, other: &Other<'_>, place: &ItemPlace<'_>) -> Problem {
    at_slug(
        Problem::new(
            ProblemCode::AddressCollision,
            place.file,
            format!("`{address}` is also {}", other.described()),
        ),
        place,
    )
}

/// Why an address that is `reserved` is, in words.
pub(crate) fn reserved_words(reserved: &Reserved) -> String {
    match reserved {
        Reserved::DateArchive => "has the shape of a date archive".to_owned(),
        Reserved::NumberedPage => {
            "has the shape of a numbered page (`permalinks.page_base`)".to_owned()
        }
        Reserved::AuthorBase => {
            "is reserved for author archives (`permalinks.author_base`)".to_owned()
        }
        Reserved::TaxonomyBase { setting } => {
            format!("is reserved for term archives (`{setting}`)")
        }
        Reserved::SearchBase => "is reserved for the search page (`search.base`)".to_owned(),
        Reserved::Feed => "is the address of a feed (`feeds.base`)".to_owned(),
        Reserved::Media => "is below the address of the site's media".to_owned(),
    }
}

/// The problem of an item whose address is reserved.
fn reserved_address(address: &Address, reserved: &Reserved, place: &ItemPlace<'_>) -> Problem {
    let why = reserved_words(reserved);
    at_slug(
        Problem::new(
            ProblemCode::ReservedAddress,
            place.file,
            format!("`{address}` {why}"),
        ),
        place,
    )
}

/// The problem of a post that is not a draft and has no address because its structure needs a
/// category it does not have; none for another item without an address, such as a draft without
/// a date under a structure with `{year}`.
fn no_address(
    item: &ContentItem,
    terms: &TermSet,
    rules: SiteRules<'_>,
    place: &ItemPlace<'_>,
) -> Option<Problem> {
    let needs_category = item.kind() == ContentKind::Post
        && rules.permalinks.posts.has(Token::Category)
        && item.details().status != ContentStatus::Draft
        && terms.category(&item.id()).is_none();
    needs_category.then(|| {
        Problem::new(
            ProblemCode::NoAddress,
            place.file,
            "the post has no category and the site no default category, so `{category}` has \
             no value",
        )
        .setting("categories")
        .help(Some(
            "list a category in `categories`, or set `site.default_category` in `site.toml`"
                .to_owned(),
        ))
    })
}
