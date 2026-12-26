//! The digest of everything a build stores (specs/018-server-runtime research R5).

use domain::address::{Address, Segment, Target};
use domain::configuration::Fingerprint;
use domain::content::{ContentId, PatternName};
use domain::redirect::StoredRedirect;
use domain::search::{ItemWords, Place};

use super::codec::{encode_content, encode_item, encode_redirect, encode_target, encode_term};
use super::ports::{IndexBuild, IndexError, IndexRebuild, IndexedItem, IndexedTerm, StoredContent};

/// A rebuild that also digests what is put, in order. Each record is digested with a mark of what it
/// is and the digest of the records before it, so neither can be taken for the other.
pub(super) struct Digested<R> {
    rebuild: R,
    digest: Fingerprint,
}

/// The digest of a record `marked` as what it is, after those digested as `before`.
fn after(before: &Fingerprint, marked: u8, record: &[u8]) -> Fingerprint {
    Fingerprint::of(&[before.as_bytes(), &[marked][..], record].concat())
}

impl<R: IndexRebuild> Digested<R> {
    /// `rebuild`, into which nothing has been put.
    pub(super) fn new(rebuild: R) -> Self {
        Self {
            rebuild,
            digest: Fingerprint::of(b"whispercms-index\n"),
        }
    }

    fn add(&mut self, marked: u8, record: &[u8]) {
        self.digest = after(&self.digest, marked, record);
    }

    pub(super) fn put(
        &mut self,
        item: &IndexedItem,
        words: Option<&ItemWords>,
    ) -> Result<(), IndexError> {
        self.add(b'i', &encode_item(item));
        if let Some(words) = words {
            self.add(b'w', &encode_words(words));
        }
        self.rebuild.put(item, words)
    }

    pub(super) fn put_content(
        &mut self,
        id: &ContentId,
        content: &StoredContent,
    ) -> Result<(), IndexError> {
        self.add(b'o', &encode_target(&Target::Item(id.clone())));
        self.add(b'h', &encode_content(content));
        self.rebuild.put_content(id, content)
    }

    pub(super) fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError> {
        self.add(b'q', name.as_str().as_bytes());
        self.add(b'm', body.as_bytes());
        self.rebuild.put_pattern(name, body)
    }

    pub(super) fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        self.add(b't', &encode_term(term));
        self.rebuild.put_term(term)
    }

    pub(super) fn put_address(
        &mut self,
        address: &Address,
        target: &Target,
    ) -> Result<(), IndexError> {
        self.add(b'a', address.to_string().as_bytes());
        self.add(b'n', &encode_target(target));
        self.rebuild.put_address(address, target)
    }

    pub(super) fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        self.add(b'r', &encode_redirect(redirect));
        self.rebuild.put_redirect(redirect)
    }

    /// Commits what was put, with `build` holding its digest, and gives that record.
    pub(super) fn commit(self, build: IndexBuild) -> Result<IndexBuild, IndexError> {
        let build = IndexBuild {
            digest: with_bases(self.digest, &build.former_page_bases),
            ..build
        };
        self.rebuild.commit(&build).map(|()| build)
    }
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

/// `digest` with the former page bases, which numbered pages' redirects come from.
fn with_bases(digest: Fingerprint, bases: &[Segment]) -> Fingerprint {
    bases.iter().fold(digest, |digest, base| {
        after(&digest, b'p', base.as_str().as_bytes())
    })
}
