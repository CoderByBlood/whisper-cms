//! The conformance suite of updates of an index: the `IndexUpdate` port, `IndexStore::{update, tidy}`, and what
//! an index says of its records (specs/039-live-content-updates contracts/library-api.md).

use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    Asked, ContentIndex, FormerAddress, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexUpdate, IndexedItem, IndexedTerm, ItemState, RecordName, RecordState, StoredContent, Used,
};
use domain::address::{Address, Target};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::{ContentId, ContentKind, PatternName, Sticky};
use domain::html::RenderedContent;
use domain::redirect::StoredRedirect;
use domain::repository::{CommitId, RepositoryPath};
use jiff::Timestamp;

use super::index_store::{FIRST, build, describes};
use super::verdict;
use crate::content::{indexed_terms, sample_redirects};

/// The commit of an update.
const NEXT: [u8; 20] = [0x33; 20];

/// Everything that an index is given.
#[derive(Clone)]
struct Records {
    build: IndexBuild,
    items: BTreeMap<ContentId, IndexedItem>,
    terms: Vec<IndexedTerm>,
    redirects: Vec<StoredRedirect>,
    patterns: BTreeMap<PatternName, String>,
    former: BTreeMap<Target, Vec<FormerAddress>>,
    /// What the final HTML of each item says.
    text: &'static str,
}

/// What the item `id` asked for: itself, and a pattern and a medium that all ask for.
fn asked(id: &ContentId) -> BTreeSet<Asked> {
    let pattern = PatternName::new("note").ok().map(Asked::Pattern);
    let medium = RepositoryPath::new("media/tea.png").ok().map(Asked::Medium);
    let own = [Asked::Item(id.clone())];
    own.into_iter().chain(pattern).chain(medium).collect()
}

/// The final HTML of an item, which says `text`.
fn content(text: &str) -> StoredContent {
    StoredContent {
        content: RenderedContent {
            html: format!("<p>{text}</p>"),
            ..RenderedContent::default()
        },
        from: None,
    }
}

impl Records {
    /// What `commit` has, whose items are `items`.
    fn of(commit: [u8; 20], zone: &TimeZoneName, items: &[IndexedItem]) -> Self {
        let left = |name: &str, place| {
            Address::new([name]).ok().map(|address| FormerAddress {
                address,
                place,
                since: CommitId::from_bytes(FIRST),
            })
        };
        let listing = Target::Listing(ContentKind::Post);
        let former = [left("news", 3), left("archive", u64::MAX)];
        let patterns = [("note", "Tea"), ("other", "")];
        Self {
            build: build(commit, zone, items),
            items: (0_u64..)
                .zip(items)
                .map(|(place, item)| {
                    let address = Address::new([format!("item-{place}")]).ok();
                    let item = IndexedItem {
                        address,
                        ..item.clone()
                    };
                    (item.item.id(), item)
                })
                .collect(),
            terms: indexed_terms(items),
            redirects: sample_redirects(),
            patterns: { patterns.into_iter() }
                .filter_map(|(name, body)| {
                    PatternName::new(name)
                        .ok()
                        .map(|name| (name, body.to_owned()))
                })
                .collect(),
            former: BTreeMap::from([(listing, former.into_iter().flatten().collect())]),
            text: "one",
        }
    }

    /// The addresses, each with what it names.
    fn addresses(&self) -> Vec<(Address, Target)> {
        let items = self.items.iter();
        let items = items.filter_map(|(id, item)| {
            let target = Target::Item(id.clone());
            item.address.clone().map(|address| (address, target))
        });
        let terms = self.terms.iter();
        let terms = terms.map(|term| {
            let target = Target::Term(term.term.id().clone());
            (term.address.clone(), target)
        });
        items.chain(terms).collect()
    }

    /// The state of each record, which says what is stored of it.
    fn states(&self) -> BTreeMap<RecordName, RecordState> {
        let plain = |stored: String| RecordState {
            stored: Fingerprint::of(stored.as_bytes()),
            item: None,
        };
        let items = self.items.iter().map(|(id, item)| {
            let state = RecordState {
                item: Some(ItemState {
                    facts: Fingerprint::of(b"facts"),
                    shown: Fingerprint::of(b"shown"),
                    mistakes: 1,
                    used: Used::default(),
                }),
                ..plain(format!("{item:?} {}", self.text))
            };
            (RecordName::Item(id.clone()), state)
        });
        let terms = self.terms.iter().map(|term| {
            let name = RecordName::Term(term.term.id().clone());
            (name, plain(format!("{term:?}")))
        });
        let redirects = self.redirects.iter().map(|redirect| {
            let name = RecordName::Redirect(redirect.address().key());
            (name, plain(format!("{redirect:?}")))
        });
        let patterns = self.patterns.iter();
        let patterns = patterns.map(|(name, body)| {
            let name = RecordName::Pattern(name.clone());
            (name, plain(body.clone()))
        });
        let former = self.former.iter().map(|(target, former)| {
            let name = RecordName::Former(target.clone());
            (name, plain(format!("{former:?}")))
        });
        let addresses = self.addresses().into_iter();
        let addresses = addresses.map(|(address, target)| {
            let name = RecordName::Address(address.key());
            (name, plain(format!("{target:?}")))
        });
        { items.chain(terms).chain(redirects) }
            .chain(patterns.chain(former).chain(addresses))
            .collect()
    }

    /// Puts the records that `chosen` takes into `writing`, each with its state.
    fn put(
        &self,
        writing: &mut impl IndexRebuild,
        chosen: impl Fn(&RecordName) -> bool,
    ) -> Result<(), IndexError> {
        let states = self.states();
        let mut chosen = states.iter().filter(|(name, _)| chosen(name));
        chosen.try_for_each(|(name, state)| {
            { writing.put_state(name, state) }.and_then(|()| self.put_one(writing, name))
        })
    }

    /// Puts the record `name` into `writing`.
    fn put_one(
        &self,
        writing: &mut impl IndexRebuild,
        name: &RecordName,
    ) -> Result<(), IndexError> {
        match name {
            RecordName::Item(id) => { self.items.get(id) }
                .map_or(Ok(()), |item| writing.put(item, None))
                .and_then(|()| writing.put_content(id, &content(self.text)))
                .and_then(|()| writing.put_asked(id, &asked(id))),
            RecordName::Pattern(pattern) => {
                let body = self.patterns.get(pattern);
                writing.put_pattern(pattern, body.map_or("", String::as_str))
            }
            RecordName::Term(id) => {
                let mut terms = self.terms.iter().filter(|term| term.term.id() == id);
                terms.try_for_each(|term| writing.put_term(term))
            }
            RecordName::Address(key) => {
                let all = self.addresses().into_iter();
                let mut named = all.filter(|(address, _)| address.key() == *key);
                named.try_for_each(|(address, target)| writing.put_address(&address, &target))
            }
            RecordName::Redirect(key) => {
                let all = self.redirects.iter();
                let mut from = all.filter(|redirect| redirect.address().key() == *key);
                from.try_for_each(|redirect| writing.put_redirect(redirect))
            }
            RecordName::Former(target) => {
                let former = self.former.get(target);
                writing.put_former(target, former.map_or(&[], Vec::as_slice))
            }
        }
    }

    /// Whether `index` answers as one that was built of these records alone. `gone` are the names of records that
    /// others may have had.
    fn are_in(&self, index: &impl ContentIndex, gone: &BTreeSet<RecordName>) -> bool {
        let count = |redirects: Vec<StoredRedirect>| redirects.len();
        let states = self.states();
        let mut same = *index.build() == self.build
            && index.states().as_ref() == Ok(&states)
            && index.former().as_ref() == Ok(&self.former)
            && index.redirects(None, u64::MAX).map(count) == Ok(self.redirects.len());
        for (id, item) in &self.items {
            same &= index.get(id) == Ok(Some(item.clone())) && describes(index, item);
            same &= index.content(id) == Ok(Some(content(self.text)));
            same &= index.asked_for(&Asked::Item(id.clone())) == Ok([id.clone()].into());
        }
        let all: BTreeSet<ContentId> = self.items.keys().cloned().collect();
        let shared = all.first().map_or_default(asked);
        for one in shared.iter().filter(|one| !matches!(one, Asked::Item(_))) {
            same &= index.asked_for(one).as_ref() == Ok(&all);
        }
        for (name, body) in &self.patterns {
            same &= index.pattern(name) == Ok(Some(body.clone()));
        }
        for term in &self.terms {
            same &= index.term(term.term.id()) == Ok(Some(term.clone()));
        }
        for (address, target) in self.addresses() {
            same &= index.by_address(&address.key()) == Ok(Some(target));
        }
        for redirect in &self.redirects {
            same &= index.redirect(&redirect.address().key()) == Ok(Some(redirect.clone()));
        }
        // Each list has every item once, and nothing that was replaced or removed.
        for kind in self.build.types.kinds() {
            let of_kind = |ids: &Vec<ContentId>| {
                let found: BTreeSet<_> = ids.iter().cloned().collect();
                let own = all.iter().filter(|id| id.kind() == kind).cloned();
                found.len() == ids.len() && found.is_subset(&own.collect())
            };
            let posts = self.items.values();
            let posts = posts.filter(|item| {
                item.item.kind() == kind
                    && matches!(item.item, domain::content::ContentItem::Post(_))
            });
            let dated = index.newest_first(kind, 0, u64::MAX);
            let seen = index.visible(Timestamp::MAX, kind, Sticky::Any, 0, u64::MAX);
            same &= { dated.as_ref() }
                .is_ok_and(|dated| of_kind(dated) && dated.len() == posts.count());
            same &= seen.as_ref().is_ok_and(of_kind);
        }
        for name in gone.iter().filter(|name| !states.contains_key(name)) {
            same &= match name {
                RecordName::Item(id) => {
                    let asking = index.asked_for(&Asked::Item(id.clone()));
                    index.get(id) == Ok(None)
                        && index.described(id) == Ok(None)
                        && index.content(id) == Ok(None)
                        && asking == Ok(BTreeSet::new())
                }
                RecordName::Pattern(name) => index.pattern(name) == Ok(None),
                RecordName::Term(id) => index.term(id) == Ok(None),
                RecordName::Address(key) => index.by_address(key) == Ok(None),
                RecordName::Redirect(key) => index.redirect(key) == Ok(None),
                // All of them are compared above.
                RecordName::Former(_) => true,
            };
        }
        same
    }
}

/// Whether the committed index of `store` has just `records`, where others may have had those named `gone`.
fn holds<S: IndexStore>(store: &S, records: &Records, gone: &BTreeSet<RecordName>) -> bool {
    store.open().is_ok_and(|index| records.are_in(&index, gone))
}

/// Changes the index of `store` from `old` to `new`, and removes also what `new` puts again, first.
fn update<S: IndexStore>(store: &S, old: &Records, new: &Records) -> Result<(), IndexError> {
    let (before, after) = (old.states(), new.states());
    let differs = |name: &RecordName| before.get(name) != after.get(name);
    store.update(&new.build.types).and_then(|mut update| {
        { before.keys() }
            .filter(|name| differs(name))
            .try_for_each(|name| update.remove(name))
            .and_then(|()| new.put(&mut update, differs))
            .and_then(|()| update.commit(&new.build))
    })
}

/// Replaces the index of `store` by `records`.
fn rebuild<S: IndexStore>(store: &S, records: &Records) -> Result<(), IndexError> {
    store.rebuild(&records.build.types).and_then(|mut rebuild| {
        { records.put(&mut rebuild, |_| true) }.and_then(|()| rebuild.commit(&records.build))
    })
}

/// Checks the store that `fresh` gives, which has no index yet, with `items` whose zone is `zone`.
///
/// # Errors
///
/// A message that names each rule that the store breaks.
pub fn check<S: IndexStore>(
    fresh: impl FnOnce() -> S,
    items: &[IndexedItem],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let store = fresh();
    let all = Records::of(FIRST, zone, items);
    // Every second item goes, and with them terms and addresses; all others say something else.
    let half: Vec<IndexedItem> = items.iter().step_by(2).cloned().collect();
    let mut fewer = Records {
        text: "two",
        former: BTreeMap::new(),
        ..Records::of(NEXT, zone, &half)
    };
    fewer.redirects.truncate(1);
    fewer.patterns.pop_last();
    fewer.terms.pop();
    let same = Records {
        build: fewer.build.clone(),
        ..all.clone()
    };
    let every: BTreeSet<RecordName> = all.states().into_keys().collect();
    let none = BTreeSet::new();
    let types = &all.build.types;
    let in_use = |error: Option<IndexError>| error == Some(IndexError::InUse);

    let missing = matches!(store.update(types).err(), Some(IndexError::Missing));
    let nothing = store.tidy() == Ok(()) && store.open().err() == Some(IndexError::Missing);
    let built = rebuild(&store, &all).is_ok() && holds(&store, &all, &none);
    let dropped = {
        let begun = store.update(types).is_ok_and(|mut update| {
            let removed = every.iter().all(|name| update.remove(name).is_ok());
            removed && fewer.put(&mut update, |_| true).is_ok() && holds(&store, &all, &none)
        });
        begun && holds(&store, &all, &none)
    };
    let alone = store.update(types).is_ok_and(|_update| {
        in_use(store.update(types).err())
            && in_use(store.rebuild(types).err())
            && in_use(store.tidy().err())
    });
    let waits = store
        .rebuild(types)
        .is_ok_and(|_rebuild| in_use(store.update(types).err()));
    let before = store.open();
    let empty = store
        .update(types)
        .is_ok_and(|update| update.commit(&same.build).is_ok())
        && holds(&store, &same, &none);
    let changed = update(&store, &same, &fewer).is_ok() && holds(&store, &fewer, &every);
    let kept = before.is_ok_and(|index| all.are_in(&index, &none));
    let last = store.update(types).is_ok_and(|mut update| {
        let twice = every.iter().all(|name| update.remove(name).is_ok())
            && fewer.put(&mut update, |_| true).is_ok()
            && all.put(&mut update, |_| true).is_ok()
            && fewer.put(&mut update, |_| true).is_ok();
        let left = |name: &&RecordName| !fewer.states().contains_key(name);
        let removed = { every.iter().filter(left) }.all(|name| update.remove(name).is_ok());
        twice && removed && update.commit(&fewer.build).is_ok()
    }) && holds(&store, &fewer, &every);
    let open = store.open();
    let tidied = store.tidy() == Ok(()) && holds(&store, &fewer, &every);
    let through = open.is_ok_and(|index| fewer.are_in(&index, &every));
    let again = store.tidy() == Ok(()) && holds(&store, &fewer, &every);
    let back = update(&store, &fewer, &all).is_ok() && holds(&store, &all, &none);
    let whole = rebuild(&store, &fewer).is_ok() && holds(&store, &fewer, &every);

    verdict(
        "IndexUpdate",
        [
            (missing, "without an index, an update is `Missing`"),
            (nothing, "without an index, tidying does nothing"),
            (built, "a rebuild stores every record with its state"),
            (dropped, "an update that is dropped changes nothing"),
            (
                alone,
                "during an update, whatever else writes is told `InUse`",
            ),
            (waits, "during a rebuild, an update is told `InUse`"),
            (empty, "an update of nothing leaves every record"),
            (
                changed,
                "an updated index answers as one built of its records",
            ),
            (kept, "a reader keeps the state that it opened"),
            (last, "what is put or removed last counts"),
            (tidied, "tidying changes no answer"),
            (through, "a reader that is open stays right through tidying"),
            (again, "tidying again changes nothing"),
            (back, "what was removed can come back"),
            (whole, "a rebuild replaces what updates left"),
        ],
    )
}
