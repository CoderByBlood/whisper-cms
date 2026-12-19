//! The conformance suite of the `MediaFiles` port.

use std::io::{Read, Seek, SeekFrom};

use application::serving::{MediaError, MediaFile, MediaFiles};
use domain::address::{Address, RequestPath};
use domain::media::MediaPath;
use domain::repository::{BlobId, EntryKind};

use super::verdict;

/// A file larger than the pieces files are read in.
static LARGE: [u8; 200_000] = [0xA7; 200_000];

/// The entries of the commit that the implementation under test must be of.
pub const ENTRIES: [(&str, EntryKind, &[u8]); 9] = [
    ("media/a.jpg", EntryKind::File, b"the bytes\r\n\0of a"),
    (
        "media/2026/copy.jpg",
        EntryKind::File,
        b"the bytes\r\n\0of a",
    ),
    ("media/2026/empty.txt", EntryKind::File, b""),
    ("media/2026/large.bin", EntryKind::File, &LARGE),
    ("media/run.sh", EntryKind::ExecutableFile, b"#!/bin/sh\n"),
    // Accents written as characters of their own.
    ("media/zu\u{308}ge/o\u{308}l.txt", EntryKind::File, b"oil"),
    ("media/link.jpg", EntryKind::Link, b"a.jpg"),
    ("media/theirs", EntryKind::Submodule, b""),
    ("content/posts/a.md", EntryKind::File, b"not media"),
];

/// The media path of `path`, such as `media/a.jpg`.
#[must_use]
pub fn media_path(path: &str) -> Option<MediaPath> {
    Address::new(path.split('/'))
        .ok()
        .and_then(|address| MediaPath::of(&RequestPath::of(&address, false)))
}

/// The file at `path`, when the implementation finds it.
fn found(media: &impl MediaFiles, path: &str) -> Option<MediaFile> {
    media_path(path).and_then(|path| media.find(&path).ok().flatten())
}

/// What `file` reads as, from its byte `from` on.
fn read<M: MediaFiles>(media: &M, file: &MediaFile, from: u64) -> Option<Vec<u8>> {
    media.open(file).ok().and_then(|mut opened| {
        let mut bytes = Vec::new();
        opened
            .seek(SeekFrom::Start(from))
            .and_then(|_| opened.read_to_end(&mut bytes))
            .ok()
            .map(|_| bytes)
    })
}

/// Whether two files opened at once are read independently.
fn independent<M: MediaFiles>(media: &M, file: &MediaFile) -> bool {
    let first_byte = |opened: &mut M::File| {
        let mut byte = [0; 1];
        opened.read_exact(&mut byte).ok().map(|()| byte)
    };
    let both = media.open(file).ok().zip(media.open(file).ok());
    both.is_some_and(|(mut one, mut another)| {
        let first = first_byte(&mut one);
        first.is_some() && first_byte(&mut another) == first
    })
}

/// Checks through the port only that `media`, which is of a commit with [`ENTRIES`], follows the
/// rules of specs/018-server-runtime contracts/library-api.md.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(media: &impl MediaFiles) -> Result<(), String> {
    let files: Vec<(&str, &[u8])> = ENTRIES
        .iter()
        .take(5)
        .map(|(path, _, bytes)| (*path, *bytes))
        .collect();
    let sizes = files.iter().all(|(path, bytes)| {
        found(media, path).map(|file| file.size) == u64::try_from(bytes.len()).ok()
    });
    let blob = |path| found(media, path).map(|file| file.blob);
    let whole = |(path, bytes): &(&str, &[u8])| {
        found(media, path)
            .and_then(|file| read(media, &file, 0))
            .as_deref()
            == Some(*bytes)
    };
    let at_once = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| files.iter().all(whole)))
            .collect();
        readers
            .into_iter()
            .all(|reader| reader.join().unwrap_or(false))
    });
    let again = files.iter().all(whole);
    let a = found(media, "media/a.jpg");
    let part = a.as_ref().and_then(|file| read(media, file, 9));
    let unknown = MediaFile {
        blob: BlobId::from_bytes([0xEE; 20]),
        size: 3,
    };
    verdict(
        "MediaFiles",
        [
            (sizes, "a file must be found with its size"),
            (
                a.is_some() && blob("media/a.jpg") == blob("media/2026/copy.jpg"),
                "files with the same bytes must have the same blob",
            ),
            (
                blob("media/a.jpg") != blob("media/run.sh"),
                "files with different bytes must have different blobs",
            ),
            (
                [
                    "media/link.jpg",
                    "media/theirs",
                    "media/2026",
                    "media/b.jpg",
                ]
                .into_iter()
                .filter_map(media_path)
                .all(|path| media.find(&path) == Ok(None)),
                "a link, a submodule, a folder, and nothing must not be found",
            ),
            (
                found(media, "media/z\u{fc}ge/\u{f6}l.txt")
                    .and_then(|file| read(media, &file, 0))
                    .as_deref()
                    == Some(b"oil"),
                "a file must be found by its composed name however its own is written",
            ),
            (
                at_once,
                "files opened at the same time must read as exactly their bytes",
            ),
            (again, "a file opened again must read as exactly its bytes"),
            (
                part.as_deref() == Some(b"\r\n\0of a"),
                "a file must be readable from any of its bytes",
            ),
            (
                a.as_ref().is_some_and(|file| independent(media, file)),
                "each opened file must have a place of its own",
            ),
            (
                matches!(media.open(&unknown), Err(MediaError::Damaged { .. })),
                "a blob the repository does not have must be refused as damaged",
            ),
        ],
    )
}
