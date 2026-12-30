//! The conformance suite of the `IndexStore` port (specs/010-content-index/contracts/library-api.md,
//! specs/011-publishing-states/contracts/library-api.md for visibility and `next_change`,
//! specs/012-taxonomies/contracts/library-api.md for terms, and
//! specs/013-custom-content-types/contracts/library-api.md for kinds: every query runs for posts,
//! pages, and the custom kinds of [`crate::content::sample_types`]).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    Around, Condition, ContentIndex, Direction, FieldQuery, INDEX_SCHEMA_VERSION, IndexBuild,
    IndexError, IndexRebuild, IndexStore, IndexedItem, IndexedTerm, MAX_CONDITIONS, StoredContent,
    Test, snapshot,
};
use domain::address::{Address, Target};
use domain::component::ComponentTag;
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentType, ContentTypes,
    Decimal, FieldDeclaration, FieldName, FieldOptions, FieldRules, FieldText, FieldType,
    FieldValue, Fields, Post, Slug, Sticky, TaxonomySlug, TermId, TermPath, TypeSlug, WrittenDate,
};
use domain::html::{Anchor, KeptUse, OutlineEntry, RenderedContent};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use domain::repository::CommitId;
use domain::template::Value;
use jiff::{SignedDuration, Timestamp};

use super::verdict;

pub(super) const FIRST: [u8; 20] = [0x11; 20];
const SECOND: [u8; 20] = [0x22; 20];

/// The build record of `items` from `commit`, with the kinds of
/// [`crate::content::sample_types`].
pub(super) fn build(commit: [u8; 20], zone: &TimeZoneName, items: &[IndexedItem]) -> IndexBuild {
    let count = |kind| {
        let count = items.iter().filter(|item| item.item.kind() == kind).count();
        u64::try_from(count).unwrap_or(u64::MAX)
    };
    let types = crate::content::sample_types();
    let custom = items
        .iter()
        .filter_map(|item| match item.item.kind() {
            ContentKind::Custom(slug) => Some(slug),
            ContentKind::Post | ContentKind::Page => None,
        })
        .fold(BTreeMap::new(), |mut counts, slug| {
            *counts.entry(slug).or_insert(0_u64) += 1;
            counts
        });
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes(commit),
        zone: zone.clone(),
        posts: count(ContentKind::Post),
        pages: count(ContentKind::Page),
        taxonomies: crate::content::sample_taxonomies(),
        types,
        custom,
        permalinks: domain::address::Permalinks::default(),
        redirects: crate::content::default_redirects().digest(crate::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(crate::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(&commit),
    }
}

/// Whether `item` is of a dated kind: a post's shape.
const fn dated(item: &IndexedItem) -> bool {
    matches!(item.item, ContentItem::Post(_))
}

/// The kinds every query is asked about: those of the build, in their order.
fn kinds(index: &impl ContentIndex) -> Vec<ContentKind> {
    index.build().types.kinds().collect()
}

/// Replaces the index of `store` with `items` and `terms`, put in the order given, the terms
/// and then the addresses of [`stored`] between the first item and the others, as `build`.
fn replace<'a>(
    store: &impl IndexStore,
    items: impl IntoIterator<Item = &'a IndexedItem>,
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> Result<(), IndexError> {
    let mut rebuild = store.rebuild(&build.types)?;
    let items: Vec<&IndexedItem> = items.into_iter().collect();
    let addresses = stored(build, items.iter().copied(), terms);
    let (first, others) = items
        .split_first()
        .map_or((None, &[][..]), |(first, others)| (Some(*first), others));
    first
        .map_or(Ok(()), |item| rebuild.put(item, None))
        .and_then(|()| terms.iter().try_for_each(|term| rebuild.put_term(term)))
        .and_then(|()| {
            addresses
                .iter()
                .try_for_each(|(address, target)| rebuild.put_address(address, target))
        })
        .and_then(|()| others.iter().try_for_each(|item| rebuild.put(item, None)))
        .and_then(|()| rebuild.commit(build))
}

/// The addresses the suite stores for `items` and `terms` built as `build`, in the order given:
/// a listing for each kind of the build, then each item's and each term's.
fn stored<'a>(
    build: &IndexBuild,
    items: impl Iterator<Item = &'a IndexedItem>,
    terms: &[IndexedTerm],
) -> Vec<(Address, Target)> {
    let listings = build.types.kinds().filter_map(|kind| {
        Address::new(["listing", kind.folder()])
            .ok()
            .map(|address| (address, Target::Listing(kind)))
    });
    let items = items.filter_map(|item| {
        item.address
            .clone()
            .map(|address| (address, Target::Item(item.item.id())))
    });
    let terms = terms
        .iter()
        .map(|term| (term.address.clone(), Target::Term(term.term.id().clone())));
    listings.chain(items).chain(terms).collect()
}

/// `items`, every other one with an address of its own under `item/`, its kind, and its path.
pub(super) fn addressed(items: &[IndexedItem]) -> Vec<IndexedItem> {
    items
        .iter()
        .zip([true, false].into_iter().cycle())
        .map(|(item, has)| {
            let id = item.item.id();
            let kind = id.kind();
            let segments = ["item", kind.folder()]
                .into_iter()
                .chain(id.path().as_str().split('/'));
            let address = Address::new(segments).ok().filter(|_| has);
            item.clone().with_address(address)
        })
        .collect()
}

/// Whether `by_address` answers the key of each of `addresses` with its target, and nothing for
/// the keys of the segments before each, of the home address, and of an address none has.
fn answers_addresses(index: &impl ContentIndex, addresses: &[(Address, Target)]) -> bool {
    let found = addresses
        .iter()
        .all(|(address, target)| index.by_address(&address.key()) == Ok(Some(target.clone())));
    let keys: BTreeSet<_> = addresses.iter().map(|(address, _)| address.key()).collect();
    let above = addresses.iter().flat_map(|(address, _)| {
        let segments = address.segments();
        (0..segments.len()).filter_map(|end| Address::new(segments.iter().take(end)).ok())
    });
    let absent = above
        .chain(Address::new(["no-such-address"]).ok())
        .map(|address| address.key())
        .filter(|key| !keys.contains(key))
        .all(|key| index.by_address(&key) == Ok(None));
    found && absent
}

/// Whether `children` lists the items of `kind` below each parent and at the top, by slug: all of them, and
/// at every moment worth asking about, those visible then.
fn lists_children(index: &impl ContentIndex, items: &[IndexedItem], kind: ContentKind) -> bool {
    let mut children: BTreeMap<Option<&ContentPath>, Vec<&IndexedItem>> = BTreeMap::new();
    children.entry(None).or_default();
    for item in items {
        if let ContentItem::Page(page) = &item.item {
            children.entry(page.parent()).or_default();
            if page.kind() == kind {
                children.entry(page.parent()).or_default().push(item);
            }
        }
    }
    let at: Vec<Option<Timestamp>> = { moments(items).into_iter().map(Some) }
        .chain([None])
        .collect();
    children.into_iter().all(|(parent, mut children)| {
        children.sort_by(|a, b| a.item.details().slug.cmp(&b.item.details().slug));
        at.iter().all(|at| {
            let seen = children
                .iter()
                .filter(|item| at.is_none_or(|at| item.visible_from.at(at)));
            let expected: Vec<ContentId> = seen.map(|item| item.item.id()).collect();
            index.children(kind, parent, *at).as_ref() == Ok(&expected)
        })
    })
}

/// The items of a dated `kind` of `items` visible at `moment` that `keep` keeps, newest first:
/// by the instant they became visible descending, then by identity.
fn dated_where(
    items: &[IndexedItem],
    moment: Timestamp,
    kind: ContentKind,
    keep: impl Fn(&IndexedItem) -> bool,
) -> Vec<ContentId> {
    let mut posts: Vec<_> = items
        .iter()
        .filter(|item| {
            dated(item) && item.item.kind() == kind && item.visible_from.at(moment) && keep(item)
        })
        .map(|item| (Reverse(item.visible_from), item.item.id()))
        .collect();
    posts.sort();
    posts.into_iter().map(|(_, id)| id).collect()
}

/// The ranges around `instant`: the nanosecond it is, the nanosecond before it, and the day
/// around it.
fn around(instant: Timestamp) -> impl Iterator<Item = (Timestamp, Timestamp)> {
    let nanosecond = SignedDuration::from_nanos(1);
    let half_day = SignedDuration::from_hours(12);
    let range = move |before: SignedDuration, after: SignedDuration| {
        instant
            .checked_sub(before)
            .ok()
            .zip(instant.checked_add(after).ok())
    };
    [
        range(SignedDuration::ZERO, nanosecond),
        range(nanosecond, SignedDuration::ZERO),
        range(half_day, half_day),
    ]
    .into_iter()
    .flatten()
}

/// The moments and ranges worth asking `between` about: at the last instant there is, the ranges
/// around each instant an item becomes visible, and at every moment worth asking about, the
/// ranges around it, so that ranges ending before, at, and after the moment are all asked; and
/// every instant at the first and last.
fn ranges(items: &[IndexedItem]) -> Vec<(Timestamp, (Timestamp, Timestamp))> {
    let every = (Timestamp::MIN, Timestamp::MAX);
    let last = items
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(around)
        .map(|range| (Timestamp::MAX, range));
    let near = moments(items)
        .into_iter()
        .flat_map(|moment| around(moment).map(move |range| (moment, range)));
    last.chain(near)
        .chain([(Timestamp::MIN, every), (Timestamp::MAX, every)])
        .collect()
}

/// Whether `between` lists, for each kind and each moment and range of [`ranges`], the items of
/// the kind visible at the moment that became visible in the range, newest first, whole and in
/// windows of 2 and 7.
fn lists_between(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    ranges(items).into_iter().all(|(moment, (from, until))| {
        kinds(index).into_iter().all(|kind| {
            let within = |item: &IndexedItem| {
                item.visible_from
                    .instant()
                    .is_some_and(|instant| from <= instant && instant < until)
            };
            let expected = dated_where(items, moment, kind, within);
            pages(&expected, &[2, 7], |offset, limit| {
                index.between(moment, kind, from, until, offset, limit)
            })
        })
    })
}

/// Whether `by_author` lists, at every moment worth asking about, for each kind and for each
/// author of `items` and one none has, that author's items of the kind visible then, newest
/// first, whole and in windows of 2 and 7.
fn lists_by_author(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    let authors: BTreeSet<IdentityName> = items
        .iter()
        .map(|item| item.item.details().author.clone())
        .chain(IdentityName::new("no-such-author").ok())
        .collect();
    moments(items).into_iter().all(|moment| {
        kinds(index).into_iter().all(|kind| {
            authors.iter().all(|author| {
                let by = |item: &IndexedItem| &item.item.details().author == author;
                let expected = dated_where(items, moment, kind, by);
                pages(&expected, &[2, 7], |offset, limit| {
                    index.by_author(moment, kind, author, offset, limit)
                })
            })
        })
    })
}

/// The items of `kind` of `items` when it is dated, newest first: by date descending, then by
/// identity; undated last. None for a hierarchical kind.
fn newest_first(items: &[IndexedItem], kind: ContentKind) -> Vec<ContentId> {
    let mut posts: Vec<&IndexedItem> = items
        .iter()
        .filter(|item| item.item.kind() == kind && dated(item))
        .collect();
    posts.sort_by(|a, b| {
        let date = |item: &IndexedItem| item.item.details().dates.date().map(ContentDate::instant);
        match (date(a), date(b)) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.item.id().cmp(&b.item.id()))
    });
    posts.into_iter().map(|item| item.item.id()).collect()
}

/// Whether `described` of `index` gives `item` without its body.
pub(super) fn describes(index: &impl ContentIndex, item: &IndexedItem) -> bool {
    let described = IndexedItem {
        body: String::new(),
        ..item.clone()
    };
    index.described(&item.item.id()) == Ok(Some(described))
}

/// Whether every query of `index` answers as `items` say it should, for every kind.
fn answers(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    let every_item = items
        .iter()
        .all(|item| index.get(&item.item.id()).as_ref() == Ok(&Some(item.clone())))
        && items.iter().all(|item| describes(index, item));
    let slugs = items.iter().all(|item| {
        let slug = &item.item.details().slug;
        let parent = match &item.item {
            ContentItem::Post(_) => None,
            ContentItem::Page(page) => page.parent(),
        };
        let found = index.by_slug(item.item.kind(), parent, slug) == Ok(Some(item.clone()));
        // Never another kind's item, and a dated item never under a parent.
        let elsewhere = kinds(index).into_iter().all(|kind| {
            index
                .by_slug(kind, parent, slug)
                .is_ok_and(|found| found.is_none_or(|found| found.item.kind() == kind))
        });
        let under = dated(item)
            && index.by_slug(item.item.kind(), Some(item.item.path()), slug) != Ok(None);
        found && elsewhere && !under
    });
    kinds(index).into_iter().all(|kind| {
        let unknown = Slug::new("no-item-has-this-slug").is_ok_and(|slug| {
            index.by_slug(kind, None, &slug) == Ok(None)
                && items
                    .iter()
                    .all(|item| index.by_slug(kind, Some(item.item.path()), &slug) == Ok(None))
        });
        let expected = newest_first(items, kind);
        let newest = pages(&expected, &[1, 2, 7], |offset, limit| {
            index.newest_first(kind, offset, limit)
        });
        unknown && newest && lists_children(index, items, kind)
    }) && every_item
        && slugs
}

/// The items of a dated `kind` of `items` visible at `moment` that `which` takes, newest first:
/// by the instant they became visible descending, then by identity. None for a hierarchical
/// kind.
fn visible_at(
    items: &[IndexedItem],
    moment: Timestamp,
    kind: ContentKind,
    which: Sticky,
) -> Vec<ContentId> {
    let mut posts: Vec<_> = items
        .iter()
        .filter_map(|item| match &item.item {
            ContentItem::Post(post)
                if post.kind() == kind
                    && item.visible_from.at(moment)
                    && which.takes(post.sticky()) =>
            {
                Some((std::cmp::Reverse(item.visible_from), item.item.id()))
            }
            _ => None,
        })
        .collect();
    posts.sort();
    posts.into_iter().map(|(_, id)| id).collect()
}

/// The moments worth asking about: every instant an item becomes visible, the nanosecond before
/// it, and the first and last instants there are, in order and each once.
pub(super) fn moments(items: &[IndexedItem]) -> Vec<Timestamp> {
    items
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(|instant| {
            [
                instant.checked_sub(SignedDuration::from_nanos(1)).ok(),
                Some(instant),
            ]
        })
        .flatten()
        .chain([Timestamp::MIN, Timestamp::MAX])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Whether `visible` lists, at every moment worth asking about, for each kind and each filter,
/// the items of the kind visible then, whole and in consecutive windows without repeats or gaps, and
/// `visible_count` says how many there are.
fn lists_visible(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    moments(items).into_iter().all(|moment| {
        kinds(index).into_iter().all(|kind| {
            let all = visible_at(items, moment, kind, Sticky::Any).len();
            let counted = index.visible_count(moment, kind);
            counted == Ok(u64::try_from(all).unwrap_or(u64::MAX))
                && [Sticky::Any, Sticky::Only, Sticky::Not]
                    .into_iter()
                    .all(|which| {
                        let expected = visible_at(items, moment, kind, which);
                        pages(&expected, &[1, 2, 7], |offset, limit| {
                            index.visible(moment, kind, which, offset, limit)
                        })
                    })
        })
    })
}

/// Whether `around` gives, at every moment worth asking about, the items before and after each of
/// `items` in the list of its kind, whole of which `visible` is shown to give, and none for an item
/// that is not in it.
fn finds_neighbours(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    let unknown = ContentPath::new("no-such-item")
        .into_iter()
        .flat_map(|path| {
            kinds(index)
                .into_iter()
                .map(move |kind| (kind, path.clone()))
        })
        .map(|(kind, path)| ContentId::new(kind, path));
    let asked: Vec<ContentId> = { items.iter().map(|item| item.item.id()) }
        .chain(unknown)
        .collect();
    moments(items).into_iter().all(|moment| {
        kinds(index).into_iter().all(|kind| {
            let listed = visible_at(items, moment, kind, Sticky::Any);
            let mut expected: BTreeMap<&ContentId, Around> = BTreeMap::new();
            for (newer, older) in listed.iter().zip(listed.iter().skip(1)) {
                expected.entry(newer).or_default().older = Some(older.clone());
                expected.entry(older).or_default().newer = Some(newer.clone());
            }
            { asked.iter().filter(|id| id.kind() == kind) }.all(|id| {
                let expected = expected.get(id).cloned().unwrap_or_default();
                index.around(moment, id) == Ok(expected)
            })
        })
    })
}

/// Whether `next_change` answers, at every moment worth asking about, the earliest instant after
/// it that any item becomes visible.
fn finds_next_change(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    moments(items).into_iter().all(|after| {
        let expected = items
            .iter()
            .filter_map(|item| item.visible_from.instant())
            .filter(|instant| *instant > after)
            .min();
        index.next_change(after) == Ok(expected)
    })
}

/// Whether every query of `index` about terms answers as `terms` say it should: `terms` in path
/// order for each taxonomy and none for one without terms, and `term` for each and for none.
fn answers_terms(index: &impl ContentIndex, terms: &[IndexedTerm]) -> bool {
    let taxonomies: BTreeSet<&TaxonomySlug> =
        terms.iter().map(|t| t.term.id().taxonomy()).collect();
    let listed = taxonomies.into_iter().all(|taxonomy| {
        let mut expected: Vec<IndexedTerm> = terms
            .iter()
            .filter(|term| term.term.id().taxonomy() == taxonomy)
            .cloned()
            .collect();
        expected.sort_by(|a, b| a.term.id().cmp(b.term.id()));
        index.terms(taxonomy) == Ok(expected)
    });
    let found = terms
        .iter()
        .all(|term| index.term(term.term.id()) == Ok(Some(term.clone())));
    let nothing = unknown_term().is_some_and(|unknown| {
        index.term(&unknown) == Ok(None) && index.terms(unknown.taxonomy()) == Ok(Vec::new())
    });
    listed && found && nothing
}

/// A term no sample has, in a taxonomy none has.
fn unknown_term() -> Option<TermId> {
    TaxonomySlug::new("no-taxonomy")
        .ok()
        .zip(TermPath::new("no-term").ok())
        .map(|(taxonomy, path)| TermId::new(taxonomy, path))
}

/// The items of `kind` of `items` visible at `moment` holding every one of `terms`, each counting
/// the terms below it: a dated kind's newest first, a hierarchical kind's by path; none when a
/// term is not in `known`.
fn holding(
    items: &[IndexedItem],
    known: &[IndexedTerm],
    moment: Timestamp,
    terms: &[TermId],
    kind: ContentKind,
) -> Vec<ContentId> {
    let all_known = terms
        .iter()
        .all(|term| known.iter().any(|k| k.term.id() == term));
    let mut found: Vec<_> = items
        .iter()
        .filter(|item| all_known && item.item.kind() == kind && item.visible_from.at(moment))
        .filter(|item| {
            terms.iter().all(|term| {
                item.terms.iter().any(|held| {
                    held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())
                })
            })
        })
        .map(|item| {
            let newest = dated(item).then_some(std::cmp::Reverse(item.visible_from));
            (newest, item.item.id())
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, id)| id).collect()
}

/// Whether `query` gives `expected` whole, nothing for a limit of 0, and `expected` again in
/// consecutive windows of each size of `sizes`.
fn pages(
    expected: &[ContentId],
    sizes: &[u64],
    query: impl Fn(u64, u64) -> Result<Vec<ContentId>, IndexError>,
) -> bool {
    let whole = query(0, u64::MAX).as_deref() == Ok(expected);
    let none = query(0, 0).is_ok_and(|ids| ids.is_empty());
    let windows = sizes.iter().all(|&size| {
        let length = u64::try_from(expected.len()).unwrap_or(u64::MAX);
        let windows: Result<Vec<Vec<ContentId>>, _> = (0..=length / size)
            .map(|at| query(at * size, size))
            .collect();
        windows.map(|windows| windows.concat()).as_deref() == Ok(expected)
    });
    whole && none && windows
}

/// Whether `term_items` lists, at every moment worth asking about, for every term and one no item
/// has, and for each kind, the items holding it or a term below it visible then.
fn lists_term_items(
    index: &impl ContentIndex,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> bool {
    let asked: Vec<TermId> = terms
        .iter()
        .map(|term| term.term.id().clone())
        .chain(unknown_term())
        .collect();
    moments(items).into_iter().all(|moment| {
        asked.iter().all(|term| {
            kinds(index).into_iter().all(|kind| {
                let expected = holding(items, terms, moment, std::slice::from_ref(term), kind);
                pages(&expected, &[1, 2, 7], |offset, limit| {
                    index.term_items(moment, term, kind, offset, limit)
                })
            })
        })
    })
}

/// Whether `filtered` lists, at every moment worth asking about, for each kind, and for no term,
/// each pair of terms, all of them, and a pair with one no item has, the items of a dated kind
/// holding all of them visible then; and nothing for a hierarchical kind.
fn lists_filtered(index: &impl ContentIndex, items: &[IndexedItem], terms: &[IndexedTerm]) -> bool {
    let ids: Vec<TermId> = terms.iter().map(|term| term.term.id().clone()).collect();
    let pairs = ids.iter().enumerate().flat_map(|(at, first)| {
        ids.iter()
            .skip(at + 1)
            .map(move |second| vec![first.clone(), second.clone()])
    });
    let unknown: Vec<TermId> = ids.iter().take(1).cloned().chain(unknown_term()).collect();
    let filters: Vec<Vec<TermId>> = [Vec::new(), ids.clone(), unknown]
        .into_iter()
        .chain(ids.iter().map(|id| vec![id.clone()]))
        .chain(pairs)
        .collect();
    let hierarchical = |kind| index.build().types.is_hierarchical(kind) != Some(false);
    moments(items).into_iter().all(|moment| {
        kinds(index).into_iter().all(|kind| {
            filters.iter().all(|filter| {
                let expected = if filter.is_empty() || hierarchical(kind) {
                    Vec::new()
                } else {
                    holding(items, terms, moment, filter, kind)
                };
                pages(&expected, &[2], |offset, limit| {
                    index.filtered(moment, kind, filter, offset, limit)
                })
            })
        })
    })
}

/// The kinds of [`crate::content::sample_field_types`], with queryable fields for posts
/// (`score`, and `marks`, a list of texts of any length) and docs (`version`, and `topic` with a default) besides the recipes'.
pub(super) fn query_types() -> ContentTypes {
    let field = |name: &str, field_type, options| {
        FieldName::new(name)
            .ok()
            .and_then(|name| FieldDeclaration::new(name, field_type, options).ok())
    };
    let queryable = FieldOptions {
        queryable: true,
        ..FieldOptions::default()
    };
    let topic = FieldOptions {
        default: Some(FieldValue::Choice("guide".to_owned())),
        rules: FieldRules {
            values: vec!["guide".to_owned(), "reference".to_owned()],
            ..FieldRules::default()
        },
        ..queryable.clone()
    };
    let marks = FieldOptions {
        list: true,
        ..queryable.clone()
    };
    let posts = [
        field("score", FieldType::Integer, queryable.clone()),
        field("marks", FieldType::Text, marks),
    ];
    let docs = [
        field("version", FieldType::Decimal, queryable),
        field("topic", FieldType::Choice, topic),
    ];
    TypeSlug::new("docs")
        .ok()
        .and_then(|docs_slug| {
            crate::content::sample_field_types()
                .with_fields(ContentKind::Post, posts.into_iter().flatten().collect())
                .and_then(|types| {
                    types.with_fields(
                        ContentKind::Custom(docs_slug),
                        docs.into_iter().flatten().collect(),
                    )
                })
                .ok()
        })
        .unwrap_or_default()
}

/// The values of the queryable fields of [`query_types`] for `item`, the `n`th item: they vary
/// with `n`, so that some items share a value, some have none, and some have a default.
fn query_values(item: &IndexedItem, n: usize, zone: &TimeZoneName) -> Fields {
    let integer = |value: usize| i64::try_from(value).ok().map(FieldValue::Integer);
    let decimal = |value: usize| {
        let half = f64::from(u8::try_from(value).unwrap_or(0)) * 0.5;
        Decimal::new(half).ok().map(FieldValue::Decimal)
    };
    let text = |value: String| FieldText::new(value).ok().map(FieldValue::Text);
    let date = WrittenDate::parse(&format!("2020-01-0{}", 1 + n % 3))
        .ok()
        .and_then(|written| ContentDate::new(written, zone).ok())
        .map(FieldValue::Date);
    let choice = |values: [&str; 2]| match n % 3 {
        0 => None,
        at => values
            .get(at - 1)
            .map(|value| FieldValue::Choice((*value).to_owned())),
    };
    let ingredients = [text("salt".to_owned()), text(format!("i{}", n % 3))]
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .map(FieldValue::List);
    let values: Vec<(&str, Option<FieldValue>)> = match item.item.kind().folder() {
        "posts" => vec![("score", integer(n % 4).filter(|_| n % 3 != 2))],
        "recipes" => vec![
            ("servings", integer(1 + n % 3).filter(|_| n % 5 != 4)),
            ("rating", decimal(n % 4).filter(|_| n % 6 != 5)),
            ("cooked_on", date.filter(|_| n % 7 != 6)),
            ("cuisine", choice(["thai", "french"])),
            (
                "vegan",
                n.is_multiple_of(2)
                    .then_some(FieldValue::Boolean(n.is_multiple_of(4))),
            ),
            ("ingredients", ingredients.filter(|_| n % 5 != 3)),
            (
                "related",
                (!n.is_multiple_of(2))
                    .then(|| FieldValue::List(vec![FieldValue::Reference(item.item.id())])),
            ),
        ],
        "docs" => vec![
            ("version", decimal(n % 3).filter(|_| n % 4 != 3)),
            ("topic", choice(["guide", "reference"])),
        ],
        _ => Vec::new(),
    };
    values
        .into_iter()
        .filter_map(|(name, value)| FieldName::new(name).ok().zip(value))
        .collect()
}

/// `items`, each with the values of [`query_values`].
pub(super) fn with_query_values(items: &[IndexedItem], zone: &TimeZoneName) -> Vec<IndexedItem> {
    items
        .iter()
        .zip(0_usize..)
        .map(|(item, n)| IndexedItem {
            item: item.item.clone().with_fields(query_values(item, n, zone)),
            ..item.clone()
        })
        .collect()
}

/// The items of `declared`'s kind of `items` visible at `moment` meeting every condition of
/// `query`, with the kind's defaults applied: in the kind's order (a dated kind's newest first
/// by when they became visible, then by identity; a hierarchical kind's by identity), then
/// sorted as `query` says, ties keeping that order.
fn queried(
    items: &[IndexedItem],
    declared: &ContentType,
    moment: Timestamp,
    query: &FieldQuery,
) -> Vec<ContentId> {
    let mut found: Vec<_> = items
        .iter()
        .filter(|item| item.item.kind() == declared.kind() && item.visible_from.at(moment))
        .map(|item| {
            let order = (!declared.hierarchical()).then_some(Reverse(item.visible_from));
            let fields = declared.complete(&item.item.details().fields);
            (order, item.item.id(), fields)
        })
        .filter(|(_, _, fields)| query.matches(fields))
        .collect();
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    found.sort_by(|a, b| query.compare(&a.2, &b.2));
    found.into_iter().map(|(_, id, _)| id).collect()
}

/// The queries asked about `declared`'s kind: one on an undeclared field; none at all; each queryable field sorted both
/// ways unless it is a list; equal to each value an item of the kind has, or for a list
/// containing it; for a field with ranges, between each two values next to each other, from the
/// least on, and up to the greatest; and the conditions every value of one item meets, eight of
/// them, sorted by its first field that is not a list.
pub(super) fn queries_of(declared: &ContentType, items: &[IndexedItem]) -> Vec<FieldQuery> {
    let on = |field: &FieldName, test| Condition {
        field: field.clone(),
        test,
    };
    let filter = |conditions| FieldQuery {
        conditions,
        sort: None,
    };
    let of_kind: Vec<Fields> = items
        .iter()
        .filter(|item| item.item.kind() == declared.kind())
        .map(|item| declared.complete(&item.item.details().fields).into_owned())
        .collect();
    // Nothing meets a condition on a field that is not declared.
    let undeclared = FieldName::new("undeclared").ok().map(|name| {
        let test = Test::Equals(FieldValue::Boolean(true));
        filter(vec![on(&name, test)])
    });
    let mut queries: Vec<FieldQuery> = undeclared.into_iter().collect();
    queries.push(FieldQuery::default());
    let mut together = Vec::new();
    for (_, field) in declared.queryable() {
        let name = field.name();
        let list = field.options().list;
        let held: BTreeSet<FieldValue> = of_kind
            .iter()
            .filter_map(|fields| fields.get(name).cloned())
            .flat_map(|value| match value {
                FieldValue::List(values) => values,
                value => vec![value],
            })
            .collect();
        let test = |value: &FieldValue| {
            if list {
                Test::Contains(value.clone())
            } else {
                Test::Equals(value.clone())
            }
        };
        queries.extend(held.iter().map(|value| filter(vec![on(name, test(value))])));
        together.extend(held.first().map(|value| on(name, test(value))));
        if !list {
            queries.extend(
                [Direction::Ascending, Direction::Descending].map(|direction| FieldQuery {
                    conditions: Vec::new(),
                    sort: Some((name.clone(), direction)),
                }),
            );
        }
        if !list && field.field_type().has_range() {
            let values: Vec<&FieldValue> = held.iter().collect();
            let between = |from: Option<&FieldValue>, to: Option<&FieldValue>| {
                filter(vec![on(
                    name,
                    Test::Between {
                        from: from.cloned(),
                        to: to.cloned(),
                    },
                )])
            };
            queries.extend(
                values
                    .iter()
                    .zip(values.iter().skip(1))
                    .map(|(from, to)| between(Some(from), Some(to))),
            );
            queries.extend(values.first().map(|first| between(Some(first), None)));
            queries.extend(values.last().map(|last| between(None, Some(last))));
        }
    }
    let sort = declared
        .queryable()
        .find(|(_, field)| !field.options().list)
        .map(|(_, field)| (field.name().clone(), Direction::Descending));
    let eight = together
        .iter()
        .cycle()
        .take(MAX_CONDITIONS)
        .cloned()
        .collect();
    queries.push(FieldQuery {
        conditions: eight,
        sort,
    });
    queries
}

/// A few of the moments worth asking about, from first to last.
fn query_moments(items: &[IndexedItem]) -> Vec<Timestamp> {
    let all = moments(items);
    let step = all.len() / 3 + 1;
    all.into_iter()
        .step_by(step)
        .chain([Timestamp::MAX])
        .collect()
}

/// Whether `query` answers, at a few moments and for every kind of the build, each query of
/// [`queries_of`] as [`queried`] says, whole and in consecutive windows, and nothing for a kind
/// the build does not have.
fn answers_queries(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    let unknown = TypeSlug::new("no-such-kind").is_ok_and(|slug| {
        let kind = ContentKind::Custom(slug);
        index.query(Timestamp::MAX, kind, &FieldQuery::default(), 0, u64::MAX) == Ok(Vec::new())
    });
    let moments = query_moments(items);
    unknown
        && index.build().types.iter().all(|declared| {
            let queries = queries_of(declared, items);
            moments.iter().all(|&moment| {
                queries.iter().all(|query| {
                    let expected = queried(items, declared, moment, query);
                    pages(&expected, &[3], |offset, limit| {
                        index.query(moment, declared.kind(), query, offset, limit)
                    })
                })
            })
        })
}

/// Whether a store fresh from `fresh`, given `items` and `terms` with the first item put once
/// changed and then again as it is, answers as `items` say.
fn later_put_wins<S: IndexStore>(
    fresh: &impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> bool {
    items.first().is_some_and(|item| {
        let mut changed = item.clone();
        changed.body.push_str("changed\n");
        let store = fresh();
        replace(&store, [&changed].into_iter().chain(items), terms, build).is_ok()
            && store.open().is_ok_and(|index| answers(&index, items))
    })
}

/// Whether a store fresh from `fresh`, given `items` with values of queryable fields
/// ([`with_query_values`]) and `terms`, answers every query by field as [`answers_queries`] says.
fn queries_hold<S: IndexStore>(
    fresh: &impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    zone: &TimeZoneName,
) -> bool {
    let valued = with_query_values(items, zone);
    let valued_build = IndexBuild {
        types: query_types(),
        ..build(FIRST, zone, &valued)
    };
    let store = fresh();
    replace(&store, &valued, terms, &valued_build).is_ok()
        && store
            .open()
            .is_ok_and(|index| answers_queries(&index, &valued))
}

/// The dated ones of `items`, each with a path of almost the most bytes that one can have, and with
/// two of the longest texts, which differ in their last character, for the posts, which have a list of them.
fn longest(items: &[IndexedItem], zone: &TimeZoneName) -> Vec<IndexedItem> {
    let folders = vec!["\u{6f22}".repeat(100); 13].join("/");
    let text = |last: &str| {
        let start = "\u{10348}".repeat(FieldText::MAX - 1);
        FieldText::new(start + last).ok().map(FieldValue::Text)
    };
    let texts: Option<Vec<FieldValue>> = ["a", "b"].into_iter().map(text).collect();
    let marks = FieldName::new("marks")
        .ok()
        .zip(texts.map(FieldValue::List));
    with_query_values(items, zone)
        .into_iter()
        .enumerate()
        .filter_map(|(n, indexed)| {
            let ContentItem::Post(post) = &indexed.item else {
                return None;
            };
            let long = marks.clone().filter(|_| post.kind() == ContentKind::Post);
            let fields = post
                .details()
                .fields
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .chain(long)
                .collect();
            ContentPath::new(&format!("{folders}/{n}"))
                .and_then(|path| {
                    Post::new(post.kind(), path, post.details().clone(), post.sticky())
                })
                .ok()
                .map(|post| IndexedItem {
                    item: ContentItem::Post(post).with_fields(fields),
                    ..indexed
                })
        })
        .collect()
}

/// Checks that a store fresh from `fresh`, given `items` and `terms` as [`check`] takes them, but
/// with the longest paths and values, answers as any other. Such keys are slow to read, so once is
/// enough.
///
/// # Errors
///
/// A message when it does not hold.
pub fn check_longest<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let items = longest(items, zone);
    let build = IndexBuild {
        types: query_types(),
        ..build(FIRST, zone, &items)
    };
    let store = fresh();
    let long = replace(&store, &items, terms, &build).is_ok()
        && store.open().is_ok_and(|index| {
            answers(&index, &items)
                && lists_visible(&index, &items)
                && lists_by_author(&index, &items)
                && answers_queries(&index, &items)
        });
    verdict(
        "IndexStore",
        [(
            long,
            "items with the longest paths and values must be found as any other",
        )],
    )
}

/// Whether two stores fresh from `fresh`, given `items` and `terms` in opposite orders, answer
/// the same.
fn order_free<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> bool {
    let in_order = fresh();
    let reversed = fresh();
    let backwards: Vec<IndexedTerm> = terms.iter().rev().cloned().collect();
    replace(&in_order, items, terms, build).is_ok()
        && replace(&reversed, items.iter().rev(), &backwards, build).is_ok()
        && in_order.open().and_then(|index| snapshot(&index))
            == reversed.open().and_then(|index| snapshot(&index))
}

/// Whether `index`, built from `items`, `terms`, and the addresses [`stored`] gives for them
/// as `build`, answers `by_address`, `between`, and `by_author` as the contract says; every rule
/// fails when there is no index.
///
/// # Errors
///
/// A message naming each rule that does not hold.
fn addresses_hold(
    index: Option<&impl ContentIndex>,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> Result<(), String> {
    let addresses = stored(build, items.iter(), terms);
    let (resolved, between, authored) = index.map_or((false, false, false), |index| {
        (
            answers_addresses(index, &addresses),
            lists_between(index, items),
            lists_by_author(index, items),
        )
    });
    verdict(
        "IndexStore",
        [
            (
                resolved,
                "by_address must answer each stored address's key with its target, and nothing for a key not stored",
            ),
            (
                between,
                "between must list the items of a dated kind visible at the moment that became visible in the range, its end excluded, newest first, in windows without repeats or gaps",
            ),
            (
                authored,
                "by_author must list the author's items of a dated kind visible at the moment, newest first, in windows without repeats or gaps",
            ),
        ],
    )
}

/// Whether `reader`, opened on `store`, keeps what it has while later rebuilds commit, and what
/// readers and other rebuilds find while one runs. `items` are those of the build `first`, and all
/// but the first of them those of the build `second`.
///
/// # Errors
///
/// A message naming each rule that does not hold.
fn rebuilds_hold<S: IndexStore>(
    store: &S,
    opened: Option<&S::Index>,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    (first, second): (&IndexBuild, &IndexBuild),
) -> Result<(), String> {
    let fewer = items.get(1..).unwrap_or_default();
    // Three rebuilds, as what one leaves of the state before it, the next may remove.
    let kept = opened.is_some_and(|reader| {
        [second, first, second]
            .into_iter()
            .all(|build| replace(store, fewer, terms, build).is_ok())
            && reader.build() == first
            && answers(reader, items)
            && store
                .open()
                .is_ok_and(|index| index.build() == second && answers(&index, fewer))
    });
    let before = store.open().and_then(|index| snapshot(&index));
    let beside = store.rebuild(&first.types).is_ok_and(|mut rebuild| {
        items.iter().all(|item| rebuild.put(item, None).is_ok())
            && store.open().and_then(|index| snapshot(&index)) == before
    });
    let dropped = store
        .rebuild(&first.types)
        .is_ok_and(|mut rebuild| items.iter().all(|item| rebuild.put(item, None).is_ok()))
        && store.open().and_then(|index| snapshot(&index)) == before;
    let in_use = store
        .rebuild(&first.types)
        .is_ok_and(|_running| matches!(store.rebuild(&first.types), Err(IndexError::InUse)))
        && store.rebuild(&first.types).is_ok();
    verdict(
        "IndexStore",
        [
            (
                kept,
                "a reader must keep the index it opened while later rebuilds commit, and a new reader must see the new one",
            ),
            (
                beside,
                "opening while a rebuild runs must give the last committed index",
            ),
            (
                dropped,
                "a rebuild dropped before its commit must change nothing",
            ),
            (
                in_use,
                "a second rebuild while one runs must fail with InUse, and succeed after it ends",
            ),
        ],
    )
}

/// Checks through the port only, with stores from `fresh` that each start empty, and `items`, a
/// valid set of at least three items of posts, pages, and the kinds of
/// [`crate::content::sample_types`] whose dates mean instants in `zone`: that a new
/// store has no index; that a built index answers every query as the contract says and has the
/// build record it was given; that a reader keeps the index it opened while later ones commit; that
/// the index opens as it was while a rebuild runs;
/// that a rebuild dropped before its commit changes nothing; that a second rebuild while one runs
/// is refused with `InUse`; that a later `put` of the same identity replaces the earlier one; that
/// the order of `put`s does not change what the index answers; that every query answers for
/// every kind of the build; and that `visible` and `next_change` answer, at every instant an item becomes visible and the nanosecond before it,
/// as a reference computed from every item does; and that `terms` and `term` find each of `terms`,
/// the terms of `items` with their counts, and that `term_items` and `filtered_posts` answer at
/// those moments, whole and in windows, as a reference computed from every item and term does.
/// A dated kind's items come newest first, a hierarchical kind's by path or slug.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let items = &addressed(items);
    let fewer: Vec<IndexedItem> = items.iter().skip(1).cloned().collect();
    let first = build(FIRST, zone, items);
    let second = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build(SECOND, zone, &fewer)
    };
    let store = fresh();
    let missing = matches!(store.open(), Err(IndexError::Missing));
    let built = replace(&store, items, terms, &first).is_ok();
    let opened = store.open();
    let (round_trip, visible, near, next) =
        opened
            .as_ref()
            .map_or((false, false, false, false), |index| {
                (
                    index.build() == &first && answers(index, items),
                    lists_visible(index, items),
                    finds_neighbours(index, items),
                    finds_next_change(index, items),
                )
            });
    let (termed, archived, filtered) = opened.as_ref().map_or((false, false, false), |index| {
        (
            answers_terms(index, terms),
            lists_term_items(index, items, terms),
            lists_filtered(index, items, terms),
        )
    });
    let addressed = addresses_hold(opened.as_ref().ok().filter(|_| built), items, terms, &first);
    let rebuilds = rebuilds_hold(
        &store,
        opened.as_ref().ok(),
        items,
        terms,
        (&first, &second),
    );
    let replaced = later_put_wins(&fresh, items, terms, &first);
    let same = order_free(&fresh, items, terms, &first);
    let queries = queries_hold(&fresh, items, terms, zone);
    let held = verdict(
        "IndexStore",
        [
            (
                missing,
                "a new store must have no index: open must fail with Missing",
            ),
            (
                built && round_trip,
                "a built index must answer every query as the contract says, with its build record",
            ),
            (
                built && visible,
                "visible must list the items of a dated kind visible at the moment, newest first, that the filter takes, in windows without repeats or gaps, and none of a hierarchical kind",
            ),
            (
                built && near,
                "around must give the items before and after a visible one in the list of its kind, and none for any other",
            ),
            (
                built && next,
                "next_change must give the earliest instant after the moment that an item becomes visible",
            ),
            (
                built && termed,
                "terms must list a taxonomy's terms in path order, and term must find each term by identity",
            ),
            (
                built && archived,
                "term_items must list the items of a term and the terms below it visible at the moment, each once, a dated kind's newest first and a hierarchical kind's by path, in windows without repeats or gaps",
            ),
            (
                built && filtered,
                "filtered must list the items of a dated kind visible at the moment holding every term, newest first, in windows without repeats or gaps, and none of a hierarchical kind",
            ),
            (
                replaced,
                "a later put of the same identity must replace the earlier one",
            ),
            (
                same,
                "the order of puts must not change what the index answers",
            ),
            (
                queries,
                "query must list the items of a kind visible at the moment meeting every condition, each once, in the kind's order or by the sort field with ties in the kind's order and items without a value last, in windows without repeats or gaps, and none of a kind the build does not have",
            ),
        ],
    );
    both(
        both(both(held, addressed), rebuilds),
        both(
            redirects_hold(&fresh, &first),
            contents_hold(&fresh, items, &first),
        ),
    )
}

/// Whether a store fresh from `fresh`, given [`crate::content::sample_redirects`], the first of them after another from
/// the same address, answers `redirect` and `redirects` as the contract says
/// (specs/015-redirects/contracts/library-api.md).
///
/// # Errors
///
/// A message naming each rule that does not hold.
fn redirects_hold<S: IndexStore>(fresh: &impl Fn() -> S, build: &IndexBuild) -> Result<(), String> {
    let redirects = &crate::content::sample_redirects();
    let store = fresh();
    // What the second says, from the address of the first.
    let both = redirects.first().zip(redirects.get(1));
    let earlier = both.and_then(|(first, second)| {
        StoredRedirect::new(first.address().clone(), None, second.holders().to_vec()).ok()
    });
    let written = store.rebuild(&build.types).and_then(|mut rebuild| {
        earlier
            .iter()
            .chain(redirects)
            .try_for_each(|redirect| rebuild.put_redirect(redirect))
            .and_then(|()| rebuild.commit(build))
    });
    let opened = written.and_then(|()| store.open()).ok();
    let mut sorted = redirects.clone();
    sorted.sort_by_key(|redirect| redirect.address().key());
    let (found, listed, replaced) = opened.map_or((false, false, false), |index| {
        let replaced = redirects
            .first()
            .map(|first| index.redirect(&first.address().key()))
            == Some(Ok(redirects.first().cloned()));
        let found = redirects.iter().skip(1).all(|redirect| {
            index.redirect(&redirect.address().key()) == Ok(Some(redirect.clone()))
        }) && [&[][..], &["no-such-address"], &["2025", "old", "below"]]
            .into_iter()
            .filter_map(|path| Address::new(path).ok())
            .all(|address| index.redirect(&address.key()) == Ok(None));
        let listed = [1, 2, 7, u64::MAX].into_iter().all(|limit| {
            let mut all = Vec::new();
            let mut whole = true;
            while let Some(page) = index
                .redirects(
                    all.last()
                        .map(|last: &StoredRedirect| last.address().key())
                        .as_ref(),
                    limit,
                )
                .ok()
                .filter(|page| !page.is_empty() && all.len() <= redirects.len())
            {
                whole &= u64::try_from(page.len()).is_ok_and(|length| length <= limit);
                all.extend(page);
            }
            // The first address is another rule's.
            let others = |list: &[StoredRedirect]| {
                list.iter()
                    .filter(|redirect| {
                        Some(redirect.address()) != redirects.first().map(StoredRedirect::address)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            };
            whole && others(&all) == others(&sorted)
        });
        (found, listed, replaced)
    });
    verdict(
        "IndexStore",
        [
            (
                found,
                "redirect must answer each stored address's key with its redirects, and nothing for a key not stored",
            ),
            (
                listed,
                "redirects must list the stored redirects after a key in the order of their keys, at most as many as asked",
            ),
            (
                replaced,
                "a later put_redirect from the same address must replace the earlier one",
            ),
        ],
    )
}

/// What the content of the `n`-th item shows of a component: something in its first line for some.
fn component(n: usize) -> Option<KeptUse> {
    let tag = ComponentTag::parse("acme-shop-notice").filter(|_| n % 4 == 1)?;
    let values = [("kind", Value::text("é")), ("time", Value::Integer(5))];
    Some(KeptUse {
        tag,
        values: values.map(|(name, value)| (name.to_owned(), value)).into(),
        whole: 0..3,
        inside: Some(3..3),
    })
}

/// The content that the suite stores for the `n`-th item: some of it with a heading, a moment, and
/// characters of several bytes.
fn content(n: usize) -> StoredContent {
    let text = format!("Größe {n}");
    let outline = (0..n % 3).map(|_| OutlineEntry {
        level: 2,
        text: text.clone(),
        anchor: Anchor::of(&text),
    });
    StoredContent {
        content: RenderedContent {
            html: format!("<p>{text}</p>\n").repeat(n),
            outline: outline.collect(),
            uses: component(n).into_iter().collect(),
        },
        from: Timestamp::from_second(i64::try_from(n).unwrap_or_default())
            .ok()
            .filter(|_| n.is_multiple_of(2)),
    }
}

/// The body of a pattern, with what records use to keep things apart.
const PATTERN: &str = "\0é\n\n<use-pattern name=\"b\" />\r\n";

/// Whether patterns, and the content of items, are stored as [`IndexRebuild::put_content`] and
/// [`ContentIndex::content`] say (specs/030-site-search contracts/library-api.md).
fn contents_hold<S: IndexStore>(
    fresh: &impl Fn() -> S,
    items: &[IndexedItem],
    build: &IndexBuild,
) -> Result<(), String> {
    let ids: Vec<ContentId> = items.iter().map(|item| item.item.id()).collect();
    let (without, with) = ids
        .split_last()
        .map_or((None, &[][..]), |(last, others)| (Some(last), others));
    let [pattern, other] = ["hours", "hours-2"].map(|name| PatternName::new(name).ok());
    let store = fresh();
    let stored = store.rebuild(&build.types).is_ok_and(|mut rebuild| {
        // Before the items, and all but the last one twice, of which the later counts.
        let twice = (1..).zip(with).all(|(n, id)| {
            rebuild.put_content(id, &content(n + 1)).is_ok()
                && rebuild.put_content(id, &content(n)).is_ok()
        });
        // One pattern twice, too.
        let named = pattern.as_ref().is_some_and(|name| {
            { ["before", PATTERN] }
                .iter()
                .all(|body| rebuild.put_pattern(name, body).is_ok())
        });
        twice
            && named
            && items.iter().all(|item| rebuild.put(item, None).is_ok())
            && rebuild.commit(build).is_ok()
    });
    let index = store.open().ok().filter(|_| stored);
    let given = index.as_ref().is_some_and(|index| {
        (1..)
            .zip(with)
            .all(|(n, id)| index.content(id) == Ok(Some(content(n))))
    });
    let patterns = index.as_ref().is_some_and(|index| {
        let body = |name: Option<&PatternName>| name.map(|name| index.pattern(name));
        body(pattern.as_ref()) == Some(Ok(Some(PATTERN.to_owned())))
            && body(other.as_ref()) == Some(Ok(None))
    });
    let none = index.is_some_and(|index| {
        without.is_some_and(|id| index.content(id) == Ok(None))
            && ContentPath::new("no/such-item").is_ok_and(|path| {
                index.content(&ContentId::new(ContentKind::Post, path)) == Ok(None)
            })
    });
    verdict(
        "IndexStore",
        [
            (
                given,
                "content must give what the last put_content for the item stored, byte for byte, with its outline and moment",
            ),
            (
                patterns,
                "pattern must give what the last put_pattern stored, byte for byte, and nothing for another name",
            ),
            (
                none,
                "content must give nothing for an item without it, and for one the index does not have",
            ),
        ],
    )
}

/// Every failure of `first` and of `second`.
fn both(first: Result<(), String>, second: Result<(), String>) -> Result<(), String> {
    match (first, second) {
        (Ok(()), other) | (other, Ok(())) => other,
        (Err(first), Err(second)) => Err(format!("{first}\n{second}")),
    }
}
