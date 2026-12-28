//! The in-memory fakes of the ports `ToldStore` and `ServedStore`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::live::{Told, ToldStore};
use application::note::NoteError;
use application::serving::{Served, ServedStore};

/// Remembers a note as long as one of its clones is there.
#[derive(Clone, Debug)]
pub struct FakeNote<T>(Arc<Mutex<Held<T>>>);

/// That of what was told.
pub type FakeTold = FakeNote<Told>;

/// That of what was served.
pub type FakeServed = FakeNote<Served>;

#[derive(Debug)]
struct Held<T> {
    note: Option<T>,
    failure: Option<NoteError>,
}

// Derived, it would ask that the note has a default too.
impl<T> Default for FakeNote<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Held {
            note: None,
            failure: None,
        })))
    }
}

impl<T: Clone> FakeNote<T> {
    /// Fails from now on with `failure`, or works again without one.
    pub fn fail(&self, failure: Option<NoteError>) {
        self.held().failure = failure;
    }

    fn held(&self) -> MutexGuard<'_, Held<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self) -> Result<Option<T>, NoteError> {
        let held = self.held();
        held.failure
            .clone()
            .map_or_else(|| Ok(held.note.clone()), Err)
    }

    fn set(&self, note: &T) -> Result<(), NoteError> {
        let mut held = self.held();
        if let Some(failure) = &held.failure {
            return Err(failure.clone());
        }
        held.note = Some(note.clone());
        Ok(())
    }
}

impl ToldStore for FakeTold {
    fn read(&self) -> Result<Option<Told>, NoteError> {
        self.get()
    }

    fn write(&self, told: &Told) -> Result<(), NoteError> {
        self.set(told)
    }
}

impl ServedStore for FakeServed {
    fn read(&self) -> Result<Option<Served>, NoteError> {
        self.get()
    }

    fn write(&self, served: &Served) -> Result<(), NoteError> {
        self.set(served)
    }
}
