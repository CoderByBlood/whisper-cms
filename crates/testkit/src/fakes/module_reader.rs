//! The fake of the `ModuleReader` port.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::extensions::{ModuleError, ModuleReader};

/// Accepts everything that starts like a module, but for what it was told to refuse, and records how
/// many bytes it was given at once.
#[derive(Debug, Default)]
pub struct FakeModuleReader {
    refused: BTreeMap<Vec<u8>, ModuleError>,
    // Interior mutability: the port checks through `&self`, and tests inspect the calls afterwards.
    // A `Mutex` keeps the fake `Sync`.
    calls: Mutex<Vec<Vec<usize>>>,
}

impl FakeModuleReader {
    /// A fake that refuses `module` with `error`.
    #[must_use]
    pub fn refusing(mut self, module: &[u8], error: ModuleError) -> Self {
        self.refused.insert(module.to_vec(), error);
        self
    }

    /// The sizes of the modules of every call so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Vec<usize>> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ModuleReader for FakeModuleReader {
    fn check(&self, modules: &[&[u8]]) -> Vec<Result<(), ModuleError>> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(modules.iter().map(|module| module.len()).collect());
        modules
            .iter()
            .map(|module| match self.refused.get(*module) {
                Some(error) => Err(error.clone()),
                None if module.starts_with(b"\0asm\x01\0\0\0") => Ok(()),
                None if module.starts_with(b"\0asm") => Err(ModuleError::Component),
                None => Err(ModuleError::Invalid {
                    offset: 0,
                    reason: "it does not start like a module".to_owned(),
                }),
            })
            .collect()
    }
}
