//! The `SitemapStore` conformance suite against the fake, and against stores that each break one rule,
//! so that the suite is shown to catch every violation.

use std::cell::RefCell;
use std::io::Cursor;

use application::discovery::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
use application::index::{IndexError, IndexStore as _};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::ContentTypes;
use domain::discovery::SitemapFile;
use jiff::Timestamp;
use testkit::conformance::sitemap_store;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::{FakeIndexStore, FakeSitemapWriting};

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn checked<S: SitemapStore>(store: impl FnOnce(FakeIndexStore) -> S) -> Result<(), String> {
    let index = FakeIndexStore::default();
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let fresh = || (index.clone(), store(index));
    sitemap_store::check(fresh, &sample_indexed_items(), &zone)
}

#[test]
fn the_fake_conforms() {
    assert_eq!(checked(|store| store), Ok(()));
}

/// The rule that a [`Broken`] store breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// Without a sitemap, reading is an error.
    Missing,
    /// A file is there as soon as it is put.
    Early,
    /// Dropping a writing commits it.
    CommitsOnDrop,
    /// A file of the former sitemap stays.
    KeepsFiles,
    /// The files are given for every key.
    AnyKey,
    /// The files are given also when the clock went back.
    AnyTime,
    /// The tag is not that of the text.
    WrongTag,
    /// Reading a text gives another.
    WrongText,
    /// A text is given for every tag.
    AnyTag,
    /// What went wrong is not kept.
    ForgetsReasons,
    /// Nobody is told to wait.
    NoInUse,
    /// A rebuild of the index takes the sitemap away.
    LostByRebuild,
    /// None is written while the index is rebuilt.
    WaitsForRebuild,
}

/// What a sitemap was made from, and its files.
type Last = (Made, Vec<(SitemapFile, Stored)>);

/// A store that breaks one rule. It remembers the last sitemap by itself.
struct Broken {
    inner: FakeIndexStore,
    fault: Fault,
    last: RefCell<Option<Last>>,
}

struct BrokenWriting<'a> {
    store: &'a Broken,
    inner: Option<FakeSitemapWriting>,
    files: Vec<(SitemapFile, String)>,
}

fn stored(text: &str) -> Stored {
    Stored::File(StoredFile {
        tag: Fingerprint::of(text.as_bytes()),
        length: text.len() as u64,
    })
}

impl Broken {
    /// Whether the last sitemap was made for `key`.
    fn is_for(&self, key: &Fingerprint) -> bool {
        let last = self.last.borrow();
        last.as_ref().is_some_and(|(made, _)| made.key == *key)
    }
}

impl<'a> SitemapStore for &'a Broken {
    type Writing = BrokenWriting<'a>;
    type Text = Cursor<Vec<u8>>;

    fn made(&self) -> Result<Option<Made>, IndexError> {
        let made = self.inner.made();
        match self.fault {
            Fault::Missing => made.and_then(|made| made.ok_or(IndexError::Missing).map(Some)),
            Fault::ForgetsReasons => made.map(|made| {
                made.map(|made| Made {
                    without: Vec::new(),
                    ..made
                })
            }),
            Fault::LostByRebuild if self.inner.commits() > 1 => Ok(None),
            _ => made,
        }
    }

    fn file(
        &self,
        key: &Fingerprint,
        now: Timestamp,
        file: &SitemapFile,
    ) -> Result<Stored, IndexError> {
        let last = self.last.borrow();
        let remembered = last.as_ref().and_then(|(_, files)| {
            let mut files = files.iter();
            files
                .find(|(name, _)| name == file)
                .map(|(_, text)| text.clone())
        });
        let found = self.inner.file(key, now, file);
        match (self.fault, found) {
            (Fault::KeepsFiles, Ok(Stored::NoFile))
            | (Fault::AnyKey | Fault::AnyTime | Fault::Early, Ok(Stored::NoSitemap))
                if self.fault != Fault::AnyTime || self.is_for(key) =>
            {
                Ok(remembered.unwrap_or(Stored::NoSitemap))
            }
            (Fault::WrongTag, Ok(Stored::File(mut found))) => {
                found.tag = Fingerprint::of(b"");
                Ok(Stored::File(found))
            }
            (_, found) => found,
        }
    }

    fn text(
        &self,
        file: &SitemapFile,
        tag: &Fingerprint,
    ) -> Result<Option<Self::Text>, IndexError> {
        let text = self.inner.text(file, tag);
        match self.fault {
            Fault::WrongText => text.map(|text| text.map(|_| Cursor::default())),
            Fault::AnyTag => text.map(|text| text.or_else(|| Some(Cursor::default()))),
            _ => text,
        }
    }

    fn write(&self) -> Result<BrokenWriting<'a>, IndexError> {
        if self.fault == Fault::WaitsForRebuild {
            self.inner.rebuild(&ContentTypes::default()).map(drop)?;
        }
        let inner = match self.inner.write() {
            Err(IndexError::InUse) if self.fault == Fault::NoInUse => None,
            writing => Some(writing?),
        };
        Ok(BrokenWriting {
            store: self,
            inner,
            files: Vec::new(),
        })
    }
}

impl SitemapWriting for BrokenWriting<'_> {
    fn put(&mut self, file: &SitemapFile, text: &str) -> Result<(), IndexError> {
        self.files.push((file.clone(), text.to_owned()));
        if self.store.fault == Fault::Early {
            let made = early();
            let mut last = self.store.last.borrow_mut();
            let (_, files) = last.get_or_insert_with(|| (made, Vec::new()));
            files.push((file.clone(), stored(text)));
        }
        self.inner
            .as_mut()
            .map_or(Ok(()), |inner| inner.put(file, text))
    }

    fn commit(mut self, made: &Made) -> Result<(), IndexError> {
        let mut last = self.store.last.borrow_mut();
        let (last, files) = last.get_or_insert_with(|| (made.clone(), Vec::new()));
        *last = made.clone();
        let new = self.files.drain(..);
        files.extend(new.map(|(file, text)| (file, stored(&text))));
        self.inner.take().map_or(Ok(()), |inner| inner.commit(made))
    }
}

impl Drop for BrokenWriting<'_> {
    fn drop(&mut self) {
        if self.store.fault == Fault::CommitsOnDrop
            && let Some(inner) = self.inner.take()
        {
            drop(inner.commit(&early()));
        }
    }
}

/// What a sitemap says that nobody committed.
const fn early() -> Made {
    Made {
        key: Fingerprint::from_bytes([0; 32]),
        at: jiff::Timestamp::UNIX_EPOCH,
        until: None,
        entries: 0,
        without: Vec::new(),
    }
}

#[test]
fn each_broken_rule_is_found() {
    for (fault, rule) in [
        (Fault::Missing, "no sitemap, and no error"),
        (Fault::Early, "before its commit"),
        (Fault::CommitsOnDrop, "dropped changes nothing"),
        (Fault::KeepsFiles, "takes away every file"),
        (Fault::AnyKey, "for its key only"),
        (Fault::AnyTime, "given after the clock went back"),
        (Fault::WrongTag, "stores every file"),
        (Fault::WrongText, "stores every file"),
        (Fault::AnyTag, "stores every file"),
        (Fault::ForgetsReasons, "stores every file"),
        (Fault::NoInUse, "no other is"),
        (Fault::LostByRebuild, "leaves the sitemap as it is"),
        (Fault::WaitsForRebuild, "while the index is rebuilt"),
    ] {
        let index = FakeIndexStore::default();
        let broken = Broken {
            inner: index.clone(),
            fault,
            last: RefCell::default(),
        };
        let zone = TimeZoneName::utc();
        let found = sitemap_store::check(|| (index, &broken), &sample_indexed_items(), &zone);
        let said = found.unwrap_err();
        assert!(said.contains(rule), "{fault:?}: {said}");
    }
}

#[test]
fn a_store_can_be_told_to_fail() {
    let said = checked(FakeIndexStore::failing_sitemap).unwrap_err();
    assert!(said.contains("a commit stores every file"), "{said}");
}
