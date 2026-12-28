//! What an index says of each of its records, so that an update finds those that differ, and the digest of
//! all of them (specs/039-live-content-updates research R1 to R3).

use std::collections::{BTreeMap, BTreeSet};

use domain::address::{AddressKey, Segment, Target};
use domain::configuration::Fingerprint;
use domain::content::{ContentId, PatternName, TermId};
use domain::media::LibraryName;
use domain::repository::RepositoryPath;

use super::codec::encode_target;

/// What names a record of the index, other than its build record.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordName {
    /// An item, with its final HTML and its words.
    Item(ContentId),
    /// A pattern.
    Pattern(PatternName),
    /// A term.
    Term(TermId),
    /// What an address names.
    Address(AddressKey),
    /// The redirects from an address.
    Redirect(AddressKey),
    /// The addresses that an item, a term, or a listing had before.
    Former(Target),
}

impl RecordName {
    /// The mark of its sort, and its name within that.
    fn parts(&self) -> (u8, Vec<u8>) {
        match self {
            Self::Item(id) => (b'i', encode_target(&Target::Item(id.clone()))),
            Self::Pattern(name) => (b'q', name.as_str().as_bytes().to_vec()),
            Self::Term(id) => (b't', encode_target(&Target::Term(id.clone()))),
            Self::Address(key) => (b'a', key.as_str().as_bytes().to_vec()),
            Self::Redirect(key) => (b'r', key.as_str().as_bytes().to_vec()),
            Self::Former(target) => (b'f', encode_target(target)),
        }
    }
}

/// What the text of an item asks of its site while its HTML is made, whether the site has it or not.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Asked {
    /// An item that it links to.
    Item(ContentId),
    /// A pattern that it uses, itself or through another one.
    Pattern(PatternName),
    /// A file in `media/` that it shows.
    Medium(RepositoryPath),
}

/// What a file uses of plugins, as the build record sums it up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Used {
    /// How many of its uses are of components that the site does not have.
    pub missing: u64,
    /// The sources of media that it names.
    pub sources: BTreeSet<LibraryName>,
}

/// What an item was made from, apart from its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemState {
    /// The digest of what the site says of it: its record without its body, and the names of its terms.
    pub facts: Fingerprint,
    /// The digest of what a link to it depends on: from when visitors see it, and where.
    pub shown: Fingerprint,
    /// How many mistakes its components have.
    pub mistakes: u64,
    /// What it uses, by its file.
    pub used: Used,
}

/// What the index says of one record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordState {
    /// The digest of all that is stored of it.
    pub stored: Fingerprint,
    /// What it was made from, for an item.
    pub item: Option<ItemState>,
}

/// The digest of `part`, `marked` as what it is, after those digested as `before`.
fn after(before: &Fingerprint, marked: u8, part: &[u8]) -> Fingerprint {
    Fingerprint::of(&[before.as_bytes(), &[marked][..], part].concat())
}

/// The digest of an index with the `stored` digest of each record's state, and the page bases that earlier commits
/// had: the same however and in whatever order the records were written.
#[must_use]
pub fn digest_of(
    stored: &BTreeMap<RecordName, Fingerprint>,
    former_page_bases: &[Segment],
) -> Fingerprint {
    let start = Fingerprint::of(b"whispercms-index\n");
    let records = stored.iter().fold(start, |digest, (name, stored)| {
        let (marked, name) = name.parts();
        after(&after(&digest, marked, &name), b'=', stored.as_bytes())
    });
    former_page_bases.iter().fold(records, |digest, base| {
        after(&digest, b'p', base.as_str().as_bytes())
    })
}
