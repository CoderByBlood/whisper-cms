//! The beginning of a file, without unpacking the rest of it (specs/037-media-references research R5). Git
//! keeps files compressed, so a photo of some megabytes costs time that its first bytes do not.

use std::cell::RefCell;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use application::repository::{Beginning, TreeReadError};
use gix::odb::pack::Bundle;
use gix::odb::pack::data::entry::Header;

use crate::tree;

/// The most bytes that Git writes before the content of a loose object, rounded up.
const LOOSE_HEADER: usize = 64;

/// The packs of a repository that were needed so far, which stay open.
#[derive(Default)]
pub struct Packs(Vec<(PathBuf, Bundle)>);

impl std::fmt::Debug for Packs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(path, _)| path))
            .finish()
    }
}

impl Packs {
    /// Opens the packs in `folder` that are not open yet, and says how many there were before.
    fn open_new(&mut self, folder: &Path) -> usize {
        let before = self.0.len();
        let listed = fs::read_dir(folder).into_iter().flatten().flatten();
        for path in listed.map(|entry| entry.path()) {
            let known = self.0.iter().any(|(known, _)| *known == path);
            if !known && path.extension().is_some_and(|ending| ending == "idx") {
                let bundle = Bundle::at(&path, gix::hash::Kind::Sha1);
                self.0.extend(bundle.ok().map(|bundle| (path, bundle)));
            }
        }
        before
    }

    /// The compressed bytes of `id` in one of the packs from the one at `first` on, about as many as hold
    /// `most` bytes. `None` if none has it, or has it only as its difference from another.
    fn compressed(&self, first: usize, id: gix::ObjectId, most: usize) -> Option<&[u8]> {
        let (pack, at) = self.0.iter().skip(first).find_map(|(_, bundle)| {
            let at = bundle.index.lookup(id)?;
            Some((&bundle.pack, bundle.index.pack_offset_at_index(at)))
        })?;
        let entry = pack.entry(at).ok();
        let entry = entry.filter(|entry| matches!(entry.header, Header::Blob));
        entry.and_then(|entry| {
            let end = entry.data_offset.saturating_add(count(window(most)));
            pack.entry_slice(entry.data_offset..end.min(count(pack.pack_end())))
        })
    }
}

/// How many compressed bytes hold `most` bytes, even of a file that cannot be made smaller.
const fn window(most: usize) -> usize {
    most.saturating_add(most / 1024).saturating_add(1024)
}

/// `bytes` as the size of a file.
fn count(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

/// The first bytes of what `compressed` begins: at most `most`, and none if it is damaged.
fn unpacked(compressed: &[u8], most: usize) -> Vec<u8> {
    let mut bytes = vec![0; most];
    let unpacked = gix::zlib::Inflate::default().prefix(compressed, &mut bytes);
    bytes.truncate(unpacked.map_or(0, |(_, _, count)| count));
    bytes
}

/// The first bytes of the loose object `id` in `objects`, at most `most` of its content.
fn loose(objects: &Path, id: gix::ObjectId, most: usize) -> Option<Vec<u8>> {
    let id = id.to_string();
    let (folder, name) = id.split_at(2);
    let mut compressed = Vec::new();
    fs::File::open(objects.join(folder).join(name))
        .and_then(|file| file.take(count(window(most))).read_to_end(&mut compressed))
        .ok()?;
    let mut bytes = unpacked(&compressed, most.saturating_add(LOOSE_HEADER));
    let header = bytes.iter().position(|byte| *byte == 0);
    bytes.drain(..header.map_or(bytes.len(), |end| end + 1));
    bytes.truncate(most);
    Some(bytes)
}

/// The first bytes of the file `id`, at most `most`, and its whole size. Whatever keeps this from reading only a
/// part, it reads all of it, so that the result never depends on how the repository keeps the file.
pub fn beginning(
    repository: &gix::Repository,
    packs: &RefCell<Packs>,
    id: gix::ObjectId,
    most: usize,
) -> Result<Beginning, TreeReadError> {
    let whole = repository.find_header(id).map_err(tree::git)?.size();
    let expected = usize::try_from(whole).unwrap_or(usize::MAX).min(most);
    if expected == 0 {
        let bytes = Vec::new();
        return Ok(Beginning { bytes, whole });
    }
    let objects = repository.objects.store_ref().path();
    let mut packs = packs.borrow_mut();
    let packed = |packs: &Packs, first| {
        { packs.compressed(first, id, most) }.map(|found| unpacked(found, most))
    };
    let found = packed(&packs, 0)
        .or_else(|| loose(objects, id, most))
        .or_else(|| {
            let first = packs.open_new(&objects.join("pack"));
            packed(&packs, first)
        });
    if let Some(bytes) = found.filter(|bytes| bytes.len() == expected) {
        return Ok(Beginning { bytes, whole });
    }
    let blob = repository.find_blob(id).map_err(tree::git)?;
    Ok(Beginning::of(blob.detach().data, most))
}
