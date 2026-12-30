//! Putting records into an index with their states, from which the digest of the index is made
//! (specs/039-live-content-updates research R3).

use std::collections::{BTreeMap, BTreeSet};

use domain::address::{Address, Target};
use domain::configuration::Fingerprint;
use domain::content::{ContentId, PatternName, VisibleFrom};
use domain::redirect::StoredRedirect;
use domain::search::{ItemWords, Place};

use super::codec::{
    encode_content, encode_former, encode_item, encode_redirect, encode_target, encode_term,
};
use super::ports::{
    FormerAddress, IndexBuild, IndexError, IndexRebuild, IndexUpdate, IndexedItem, IndexedTerm,
    StoredContent,
};
use super::states::{Asked, ItemState, RecordName, RecordState, digest_of};

/// What is made of an item, besides its record.
pub(super) struct MadeOf {
    /// Its final HTML, if it has one.
    pub(super) content: Option<StoredContent>,
    /// Its words, on a site with a search.
    pub(super) words: Option<ItemWords>,
    /// What its text asked for.
    pub(super) asked: BTreeSet<Asked>,
    /// What it was made from.
    pub(super) state: ItemState,
}

/// A rebuild or an update, into which each record is put with its state, unless it is there already.
pub(super) struct Digested<R> {
    into: R,
    /// The states of the records that are there and were neither put nor kept yet.
    before: BTreeMap<RecordName, RecordState>,
    /// The digest of what is stored of each record.
    stored: BTreeMap<RecordName, Fingerprint>,
    /// How many records were written or removed.
    written: u64,
}

/// The digest of `parts`, which differs also when only the border between two of them does.
pub(super) fn digest_of_parts<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Fingerprint {
    let each: Vec<u8> = { parts.into_iter() }
        .flat_map(|part| *Fingerprint::of(part).as_bytes())
        .collect();
    Fingerprint::of(&each)
}

/// The digest of what the site says of `item`, whose terms and those above them have `names`: of its record without
/// its body and what is known of its media, which its file and their files say.
pub(super) fn facts(item: &IndexedItem, names: &[&str]) -> Fingerprint {
    let record = encode_item(&IndexedItem {
        body: String::new(),
        media: Vec::new(),
        ..item.clone()
    });
    let names = names.iter().map(|name| name.as_bytes());
    digest_of_parts([&record[..]].into_iter().chain(names))
}

/// The digest of what a link to an item depends on: that visitors see it from `visible_from` on, at `address`.
pub(super) fn shown(visible_from: VisibleFrom, address: Option<&Address>) -> Fingerprint {
    let from = match visible_from {
        VisibleFrom::Always => "always".to_owned(),
        VisibleFrom::From(instant) => instant.as_nanosecond().to_string(),
        VisibleFrom::Never => "never".to_owned(),
    };
    let address = address.map(ToString::to_string);
    let address = address.iter().map(String::as_bytes);
    digest_of_parts([from.as_bytes()].into_iter().chain(address))
}

impl<R: IndexRebuild> Digested<R> {
    /// Puts records `into` an index whose records have the states `before`.
    pub(super) const fn new(into: R, before: BTreeMap<RecordName, RecordState>) -> Self {
        Self {
            into,
            before,
            stored: BTreeMap::new(),
            written: 0,
        }
    }

    /// Puts the record `name` with its `state` by `write`, unless it is there with the same.
    fn put(
        &mut self,
        name: &RecordName,
        state: &RecordState,
        write: impl FnOnce(&mut R) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        self.stored.insert(name.clone(), state.stored);
        if self.before.remove(name).as_ref() == Some(state) {
            return Ok(());
        }
        self.written += 1;
        write(&mut self.into).and_then(|()| self.into.put_state(name, state))
    }

    /// Puts the record `name`, which is stored as `bytes`.
    fn put_plain(
        &mut self,
        name: &RecordName,
        bytes: &[u8],
        write: impl FnOnce(&mut R) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let stored = Fingerprint::of(bytes);
        self.put(name, &RecordState { stored, item: None }, write)
    }

    /// Leaves the record of the item `id` as it is.
    pub(super) fn keep(&mut self, id: &ContentId) {
        let name = RecordName::Item(id.clone());
        let state = self.before.remove(&name);
        self.stored.extend(state.map(|state| (name, state.stored)));
    }

    pub(super) fn put_item(&mut self, item: &IndexedItem, made: MadeOf) -> Result<(), IndexError> {
        let id = item.item.id();
        let words = made.words.as_ref();
        let content = made.content.as_ref();
        let state = RecordState {
            stored: digest_of_parts([
                &encode_item(item)[..],
                &content.map_or_default(encode_content),
                &words.map_or_default(encode_words),
                &asked_bytes(&made.asked),
            ]),
            item: Some(made.state),
        };
        self.put(&RecordName::Item(id.clone()), &state, |into| {
            content
                .map_or(Ok(()), |content| into.put_content(&id, content))
                .and_then(|()| into.put(item, words))
                .and_then(|()| into.put_asked(&id, &made.asked))
        })
    }

    pub(super) fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError> {
        let of = RecordName::Pattern(name.clone());
        self.put_plain(&of, body.as_bytes(), |into| into.put_pattern(name, body))
    }

    pub(super) fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        let of = RecordName::Term(term.term.id().clone());
        self.put_plain(&of, &encode_term(term), |into| into.put_term(term))
    }

    pub(super) fn put_address(
        &mut self,
        address: &Address,
        target: &Target,
    ) -> Result<(), IndexError> {
        let of = RecordName::Address(address.key());
        self.put_plain(&of, &encode_target(target), |into| {
            into.put_address(address, target)
        })
    }

    pub(super) fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        let of = RecordName::Redirect(redirect.address().key());
        self.put_plain(&of, &encode_redirect(redirect), |into| {
            into.put_redirect(redirect)
        })
    }

    pub(super) fn put_former(
        &mut self,
        target: &Target,
        former: &[FormerAddress],
    ) -> Result<(), IndexError> {
        let of = RecordName::Former(target.clone());
        self.put_plain(&of, &encode_former(target, former), |into| {
            into.put_former(target, former)
        })
    }

    /// Commits what was put, with `build` holding its digest, and gives that record and how many records were
    /// written or removed.
    pub(super) fn commit(self, build: IndexBuild) -> Result<(IndexBuild, u64), IndexError> {
        let build = IndexBuild {
            digest: digest_of(&self.stored, &build.former_page_bases),
            ..build
        };
        self.into.commit(&build).map(|()| (build, self.written))
    }
}

impl<U: IndexUpdate> Digested<U> {
    /// Removes the records that were neither put nor kept.
    pub(super) fn remove_rest(&mut self) -> Result<(), IndexError> {
        let rest = std::mem::take(&mut self.before);
        rest.keys().try_for_each(|name| {
            self.written += 1;
            self.into.remove(name)
        })
    }
}

/// What tells `asked` from anything else that a text can ask for.
fn asked_bytes(asked: &BTreeSet<Asked>) -> Vec<u8> {
    let each = asked.iter().map(|asked| match asked {
        Asked::Item(id) => format!("i{id}\0"),
        Asked::Pattern(name) => format!("p{}\0", name.as_str()),
        Asked::Medium(path) => format!("m{path}\0"),
    });
    each.collect::<String>().into_bytes()
}

/// Every word of `words` with its place, its position, and its stems.
fn encode_words(words: &ItemWords) -> Vec<u8> {
    let mut record = Vec::new();
    for place in Place::ALL {
        for spot in words.spots(place) {
            let form = spot.form();
            record.extend(spot.position().to_le_bytes());
            record.extend_from_slice(form.word().as_str().as_bytes());
            for stem in form.stems() {
                // No word holds a separator.
                record.push(b' ');
                record.extend_from_slice(stem.as_str().as_bytes());
            }
            record.push(b'\n');
        }
        record.push(b'\n');
    }
    record
}
