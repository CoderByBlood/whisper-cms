//! The conformance suite of index updates against the fake, and against stores that each break one rule, so that
//! the suite is shown to catch every violation.

use std::cell::Cell;
use std::collections::BTreeSet;

use application::index::{
    Asked, ContentIndex as _, FormerAddress, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexUpdate, IndexedItem, IndexedTerm, RecordName, RecordState, StoredContent,
};
use domain::address::{Address, Target};
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentTypes, PatternName};
use domain::redirect::StoredRedirect;
use domain::search::ItemWords;
use testkit::conformance::index_update;
use testkit::content::sample_indexed_items;
use testkit::fakes::{FakeIndex, FakeIndexStore, FakeRebuild};

fn checked<S: IndexStore>(store: S) -> Result<(), String> {
    index_update::check(|| store, &sample_indexed_items(), &TimeZoneName::utc())
}

#[test]
fn the_fake_conforms() {
    assert_eq!(checked(FakeIndexStore::default()), Ok(()));
}

/// The rule that a [`Broken`] store breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// An update without an index makes one.
    MakesOne,
    /// Tidying needs an index.
    TidyNeedsOne,
    /// Dropping an update commits it.
    CommitsOnDrop,
    /// An update begins with nothing.
    Forgets,
    /// What is removed stays.
    KeepsRemoved,
    /// What is removed is so also if it is put afterwards.
    RemovesLast,
    /// Nobody who updates is told to wait.
    NoInUse,
    /// Tidying does not wait.
    TidiesDuringUpdates,
    /// Tidying loses the patterns.
    TidyLoses,
    /// States are not stored.
    NoStates,
    /// Former addresses are not stored.
    NoFormer,
}

struct Broken {
    inner: FakeIndexStore,
    fault: Fault,
    writing: Cell<bool>,
}

struct BrokenUpdate<'a> {
    store: &'a Broken,
    inner: Option<FakeRebuild>,
    removed: Vec<RecordName>,
}

impl BrokenUpdate<'_> {
    fn with(
        &mut self,
        write: impl FnOnce(&mut FakeRebuild) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        self.inner.as_mut().map_or(Ok(()), write)
    }
}

impl IndexRebuild for BrokenUpdate<'_> {
    fn put(&mut self, item: &IndexedItem, words: Option<&ItemWords>) -> Result<(), IndexError> {
        self.with(|inner| inner.put(item, words))
    }

    fn put_content(&mut self, id: &ContentId, content: &StoredContent) -> Result<(), IndexError> {
        self.with(|inner| inner.put_content(id, content))
    }

    fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError> {
        self.with(|inner| inner.put_pattern(name, body))
    }

    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        self.with(|inner| inner.put_term(term))
    }

    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError> {
        self.with(|inner| inner.put_address(address, target))
    }

    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        self.with(|inner| inner.put_redirect(redirect))
    }

    fn put_state(&mut self, name: &RecordName, state: &RecordState) -> Result<(), IndexError> {
        if self.store.fault == Fault::NoStates {
            return Ok(());
        }
        self.with(|inner| inner.put_state(name, state))
    }

    fn put_asked(&mut self, id: &ContentId, asked: &BTreeSet<Asked>) -> Result<(), IndexError> {
        self.with(|inner| inner.put_asked(id, asked))
    }

    fn put_former(&mut self, target: &Target, former: &[FormerAddress]) -> Result<(), IndexError> {
        if self.store.fault == Fault::NoFormer {
            return Ok(());
        }
        self.with(|inner| inner.put_former(target, former))
    }

    fn commit(mut self, build: &IndexBuild) -> Result<(), IndexError> {
        let removed = std::mem::take(&mut self.removed);
        self.with(|inner| removed.iter().try_for_each(|name| inner.remove(name)))?;
        self.inner
            .take()
            .map_or(Ok(()), |inner| inner.commit(build))
    }
}

impl IndexUpdate for BrokenUpdate<'_> {
    fn remove(&mut self, name: &RecordName) -> Result<(), IndexError> {
        match self.store.fault {
            Fault::KeepsRemoved => Ok(()),
            Fault::RemovesLast => {
                self.removed.push(name.clone());
                Ok(())
            }
            _ => self.with(|inner| inner.remove(name)),
        }
    }
}

impl Drop for BrokenUpdate<'_> {
    fn drop(&mut self) {
        self.store.writing.set(false);
        if self.store.fault == Fault::CommitsOnDrop
            && let Some(inner) = self.inner.take()
            && let Ok(index) = self.store.inner.open()
        {
            drop(inner.commit(index.build()));
        }
    }
}

impl<'a> Broken {
    fn writing(&'a self, inner: Option<FakeRebuild>) -> BrokenUpdate<'a> {
        self.writing.set(true);
        BrokenUpdate {
            store: self,
            inner,
            removed: Vec::new(),
        }
    }
}

impl<'a> IndexStore for &'a Broken {
    type Index = FakeIndex;
    type Rebuild = BrokenUpdate<'a>;
    type Update = BrokenUpdate<'a>;

    fn open(&self) -> Result<FakeIndex, IndexError> {
        self.inner.open()
    }

    fn rebuild(&self, types: &ContentTypes) -> Result<BrokenUpdate<'a>, IndexError> {
        let inner = self.inner.rebuild(types)?;
        Ok(self.writing(Some(inner)))
    }

    fn update(&self, types: &ContentTypes) -> Result<BrokenUpdate<'a>, IndexError> {
        let inner = match self.fault {
            Fault::MakesOne if self.inner.open().is_err() => self.inner.rebuild(types)?,
            Fault::Forgets => self.inner.rebuild(types)?,
            Fault::NoInUse if self.writing.get() => return Ok(self.writing(None)),
            _ => self.inner.update(types)?,
        };
        Ok(self.writing(Some(inner)))
    }

    fn tidy(&self) -> Result<(), IndexError> {
        match self.fault {
            Fault::TidyNeedsOne => self.inner.open().and_then(|_| self.inner.tidy()),
            Fault::TidiesDuringUpdates => Ok(()),
            Fault::TidyLoses => self.inner.open().map_or(Ok(()), |index| {
                let mut update = self.inner.update(&index.build().types)?;
                { PatternName::new("note").ok().map(RecordName::Pattern) }
                    .map_or(Ok(()), |name| update.remove(&name))
                    .and_then(|()| update.commit(index.build()))
            }),
            _ => self.inner.tidy(),
        }
    }
}

#[test]
fn each_broken_rule_is_found() {
    for (fault, rule) in [
        (Fault::MakesOne, "an update is `Missing`"),
        (Fault::TidyNeedsOne, "without an index, tidying"),
        (Fault::CommitsOnDrop, "dropped changes nothing"),
        (Fault::Forgets, "of nothing leaves every record"),
        (Fault::KeepsRemoved, "answers as one built of its records"),
        (Fault::RemovesLast, "put or removed last counts"),
        (Fault::NoInUse, "during a rebuild, an update is told"),
        (
            Fault::TidiesDuringUpdates,
            "during an update, whatever else",
        ),
        (Fault::TidyLoses, "tidying changes no answer"),
        (Fault::NoStates, "stores every record with its state"),
        (Fault::NoFormer, "stores every record with its state"),
    ] {
        let broken = Broken {
            inner: FakeIndexStore::default(),
            fault,
            writing: Cell::new(false),
        };
        let said = checked(&broken).unwrap_err();
        assert!(said.contains(rule), "{fault:?}: {said}");
    }
}
