//! The in-memory fake of the `PackagePlace` port.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use application::extensions::{CheckError, PackagePlace, PlaceError};
use domain::extension::PackagePath;
use domain::repository::RepositoryPath;

/// The files of a placed package.
type Files = BTreeMap<String, Vec<u8>>;

/// A working copy in memory, of which it holds only the packages.
#[derive(Debug, Default)]
pub struct FakePackagePlace {
    busy: bool,
    // Interior mutability: the port writes through `&self`, and tests inspect the packages
    // afterwards. A `Mutex` keeps the fake `Sync`.
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    packages: BTreeMap<RepositoryPath, Files>,
    unfinished: Option<(RepositoryPath, Files)>,
}

impl FakePackagePlace {
    /// A working copy in which another install is at work.
    #[must_use]
    pub fn busy() -> Self {
        Self {
            busy: true,
            ..Self::default()
        }
    }

    /// A working copy in which an install was stopped while it replaced the package of `files` at
    /// `at`.
    #[must_use]
    pub fn interrupted(self, at: &RepositoryPath, files: Files) -> Self {
        self.lock().unfinished = Some((at.clone(), files));
        self
    }

    /// The files of the package at `at`.
    #[must_use]
    pub fn package(&self, at: &RepositoryPath) -> Option<Files> {
        self.lock().packages.get(at).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PackagePlace for FakePackagePlace {
    fn place(
        &self,
        at: &RepositoryPath,
        files: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>,
        replace: bool,
    ) -> Result<(), PlaceError> {
        // Never fails here.
        let _ = self.recover();
        if !replace && self.package(at).is_some() {
            return Err(PlaceError::Occupied);
        }
        files
            .map(|file| file.map(|(path, bytes)| (path.to_string(), bytes)))
            .collect::<Result<Files, _>>()
            .map(|files| drop(self.lock().packages.insert(at.clone(), files)))
            .map_err(PlaceError::Source)
    }

    fn recover(&self) -> Result<bool, PlaceError> {
        if self.busy {
            return Err(PlaceError::Busy);
        }
        let mut state = self.lock();
        let unfinished = state.unfinished.take();
        Ok(unfinished
            .map(|(at, files)| state.packages.entry(at).or_insert(files))
            .is_some())
    }

    fn unfinished(&self) -> Result<Option<RepositoryPath>, PlaceError> {
        let state = self.lock();
        Ok(state.unfinished.as_ref().map(|(at, _)| at.clone()))
    }
}
