//! The in-memory fake of the `RepositoryInitializer` port.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::{InitializeError, RepositoryInitializer};

#[derive(Debug, Default)]
struct State {
    initialized: BTreeSet<PathBuf>,
    fail_next: bool,
}

/// Remembers the repositories it created. A path already created is refused, as the port
/// requires.
#[derive(Debug, Default)]
pub struct FakeRepositoryInitializer {
    // Interior mutability: the port creates through `&self`, and tests inspect the same fake
    // afterwards. A `Mutex` keeps the fake `Sync`.
    state: Mutex<State>,
}

impl FakeRepositoryInitializer {
    /// Makes the next call fail.
    #[must_use]
    pub fn failing(self) -> Self {
        self.lock().fail_next = true;
        self
    }

    /// The repositories created, in path order.
    #[must_use]
    pub fn initialized(&self) -> Vec<PathBuf> {
        self.lock().initialized.iter().cloned().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RepositoryInitializer for FakeRepositoryInitializer {
    fn initialize(&self, path: &Path) -> Result<(), InitializeError> {
        let mut state = self.lock();
        let failing = std::mem::take(&mut state.fail_next);
        if failing || !state.initialized.insert(path.to_path_buf()) {
            Err(InitializeError {
                path: path.to_path_buf(),
                reason: "a repository already exists there, or creation failed".to_owned(),
            })
        } else {
            Ok(())
        }
    }
}
