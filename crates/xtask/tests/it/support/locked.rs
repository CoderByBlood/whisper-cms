//! What the scripted machines noted, as tools may be run from several threads.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// What `noted` holds.
pub fn locked<T>(noted: &Mutex<T>) -> MutexGuard<'_, T> {
    noted.lock().unwrap_or_else(PoisonError::into_inner)
}
