//! The conformance suite of the `SitemapStore` port (specs/038-sitemaps-discovery
//! contracts/library-api.md).

use std::io;
use std::num::NonZeroU32;

use application::discovery::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
use application::index::{IndexError, IndexRebuild, IndexStore, IndexedItem, snapshot};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::ContentKind;
use domain::discovery::{Section, SitemapFile};
use domain::policy::ExtensionId;
use jiff::{SignedDuration, Timestamp};

use super::index_store::{FIRST, build};
use super::verdict;

/// A moment after that of every sitemap here.
const NOW: Timestamp = Timestamp::MAX;

/// What was made for `key`, with everything that can be in it.
fn made(key: &str) -> Made {
    let extension = ExtensionId::parse("acme/tour").ok();
    let reason = "it stopped: \"no such address\"".to_owned();
    Made {
        key: Fingerprint::of(key.as_bytes()),
        at: Timestamp::UNIX_EPOCH + SignedDuration::from_nanos(1),
        until: Some(Timestamp::MAX),
        entries: u64::MAX,
        without: extension.map(|id| (id, reason)).into_iter().collect(),
    }
}

/// The part `number` of the posts.
fn part(number: NonZeroU32) -> SitemapFile {
    SitemapFile::Part {
        section: Section::Items(ContentKind::Post),
        number,
    }
}

/// Writes a sitemap that was `made`, with `files`.
fn write<S: SitemapStore>(
    store: &S,
    made: &Made,
    files: &[(SitemapFile, String)],
) -> Result<(), IndexError> {
    store.write().and_then(|mut writing| {
        files
            .iter()
            .try_for_each(|(file, text)| writing.put(file, text))
            .and_then(|()| writing.commit(made))
    })
}

/// Whether `store` has the sitemap that was `made`, with `files` and without `others`, and has it for
/// no other key.
fn holds<S: SitemapStore>(
    store: &S,
    made: &Made,
    files: &[(SitemapFile, String)],
    others: &[SitemapFile],
) -> bool {
    let has = |(file, text): &(SitemapFile, String)| {
        let stored = StoredFile {
            tag: Fingerprint::of(text.as_bytes()),
            length: text.len() as u64,
        };
        let read = store.text(file, &stored.tag).ok().flatten();
        let read = read.and_then(|text| io::read_to_string(text).ok());
        let outdated = store.text(file, &Fingerprint::of(b"a former text"));
        read.as_deref() == Some(text)
            && outdated.is_ok_and(|text| text.is_none())
            && store.file(&made.key, NOW, file) == Ok(Stored::File(stored))
    };
    let lacks = |file: &SitemapFile| {
        let text = store.text(file, &Fingerprint::of(b""));
        text.is_ok_and(|text| text.is_none())
            && store.file(&made.key, NOW, file) == Ok(Stored::NoFile)
    };
    let other = Fingerprint::of(b"another site");
    store.made() == Ok(Some(made.clone()))
        && files.iter().all(has)
        && others.iter().all(lacks)
        && files
            .iter()
            .all(|(file, _)| store.file(&other, NOW, file) == Ok(Stored::NoSitemap))
}

/// Checks the store that `fresh` gives with the index that it is beside, which does not exist yet and is
/// then built with `items`.
///
/// # Errors
///
/// A message that names each rule that is broken.
pub fn check<I: IndexStore, S: SitemapStore>(
    fresh: impl FnOnce() -> (I, S),
    items: &[IndexedItem],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let (index, store) = fresh();
    let record = build(FIRST, zone, items);
    let rebuild_all = || {
        index.rebuild(&record.types).and_then(|mut rebuild| {
            items
                .iter()
                .try_for_each(|item| rebuild.put(item, None))
                .and_then(|()| rebuild.commit(&record))
        })
    };
    let (whole, one) = (SitemapFile::Whole, NonZeroU32::MIN);
    let none = |file: &SitemapFile| {
        store.made() == Ok(None) && store.file(&made("one").key, NOW, file) == Ok(Stored::NoSitemap)
    };

    let missing = none(&whole)
        && store
            .text(&whole, &made("one").key)
            .is_ok_and(|text| text.is_none());
    let ready = rebuild_all().is_ok();
    let empty = none(&whole);
    let content = index.open();
    let before = content.as_ref().ok().and_then(|index| snapshot(index).ok());

    // The first sitemap: small files, and one as large as there can be.
    let first = [
        (whole.clone(), "<urlset>é&amp;</urlset>\n".to_owned()),
        (part(one), "ü".repeat(512 * 1024)),
        (part(one.saturating_add(1)), String::new()),
    ];
    let hidden = store.write().is_ok_and(|mut writing| {
        let put = first
            .iter()
            .all(|(file, text)| writing.put(file, text).is_ok());
        let hidden = put && none(&whole);
        hidden && writing.commit(&made("one")).is_ok()
    });
    let stored = holds(&store, &made("one"), &first, &[part(NonZeroU32::MAX)]);

    // One that is given up, then a smaller one.
    let second = [(whole.clone(), "<urlset></urlset>\n".to_owned())];
    let begun = store.write().is_ok_and(|mut writing| {
        let put = second
            .iter()
            .all(|(file, text)| writing.put(file, text).is_ok());
        put && holds(&store, &made("one"), &first, &[])
    });
    let given_up = begun && holds(&store, &made("one"), &first, &[]);
    let simple = Made {
        until: None,
        without: Vec::new(),
        ..made("two")
    };
    let replaced = write(&store, &simple, &second).is_ok()
        && holds(
            &store,
            &simple,
            &second,
            &[part(one), part(one.saturating_add(1))],
        );
    let early = store.file(&simple.key, Timestamp::UNIX_EPOCH, &whole);
    let not_yet = early == Ok(Stored::NoSitemap);

    let after = index.open().ok().and_then(|index| snapshot(&index).ok());
    let still = content.ok().and_then(|index| snapshot(&index).ok());
    let beside = before.is_some() && before == after && before == still;

    let in_use = |found: Option<IndexError>| found == Some(IndexError::InUse);
    let alone = store
        .write()
        .is_ok_and(|_writing| in_use(store.write().err()));
    let kept = rebuild_all().is_ok() && holds(&store, &simple, &second, &[]);
    let both = store.write().is_ok_and(|mut writing| {
        let put = first
            .iter()
            .all(|(file, text)| writing.put(file, text).is_ok());
        put && rebuild_all().is_ok() && writing.commit(&made("one")).is_ok()
    });
    let during = index
        .rebuild(&record.types)
        .is_ok_and(|_rebuild| write(&store, &simple, &second).is_ok());
    let together = both && during && holds(&store, &simple, &second, &[]);

    verdict(
        "SitemapStore",
        [
            (missing, "at first there is no sitemap, and no error"),
            (ready, "the index can be built"),
            (empty, "a new index has no sitemap"),
            (hidden, "a sitemap is not there before its commit"),
            (stored, "a commit stores every file, for its key only"),
            (not_yet, "it is not given after the clock went back"),
            (given_up, "one that is dropped changes nothing"),
            (replaced, "a commit takes away every file of the former one"),
            (
                beside,
                "the content is the same, also for a reader from before",
            ),
            (alone, "while one is written, no other is: `InUse`"),
            (kept, "a rebuild of the index leaves the sitemap as it is"),
            (together, "it is written while the index is rebuilt"),
        ],
    )
}
