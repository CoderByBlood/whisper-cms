//! The in-memory fake of the `ToldStore` port.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::live::{Told, ToldError, ToldStore};

/// Remembers the note as long as one of its clones is there.
#[derive(Clone, Debug, Default)]
pub struct FakeTold(Arc<Mutex<Held>>);

#[derive(Debug, Default)]
struct Held {
    told: Option<Told>,
    failure: Option<ToldError>,
}

impl FakeTold {
    /// Fails from now on with `failure`, or works again without one.
    pub fn fail(&self, failure: Option<ToldError>) {
        self.held().failure = failure;
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ToldStore for FakeTold {
    fn read(&self) -> Result<Option<Told>, ToldError> {
        let held = self.held();
        held.failure
            .clone()
            .map_or_else(|| Ok(held.told.clone()), Err)
    }

    fn write(&self, told: &Told) -> Result<(), ToldError> {
        let mut held = self.held();
        if let Some(failure) = &held.failure {
            return Err(failure.clone());
        }
        held.told = Some(told.clone());
        Ok(())
    }
}
