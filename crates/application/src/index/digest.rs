//! The digest of everything a build stores (specs/018-server-runtime research R5).

use domain::address::{Address, Segment, Target};
use domain::configuration::Fingerprint;
use domain::redirect::StoredRedirect;

use super::codec::{encode_item, encode_redirect, encode_target, encode_term};
use super::ports::{IndexBuild, IndexError, IndexRebuild, IndexedItem, IndexedTerm};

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

    pub(super) fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError> {
        self.add(b'i', &encode_item(item));
        self.rebuild.put(item)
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

/// `digest` with the former page bases, which numbered pages' redirects come from.
fn with_bases(digest: Fingerprint, bases: &[Segment]) -> Fingerprint {
    bases.iter().fold(digest, |digest, base| {
        after(&digest, b'p', base.as_str().as_bytes())
    })
}
