//! The fake of the `ExtensionStates` port.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use application::extensions::{ExtensionState, ExtensionStates};
use domain::policy::ExtensionId;

use super::FakeShared;

/// Keeps every state behind one lock.
#[derive(Debug, Default)]
pub struct FakeExtensionStates {
    // Interior mutability: the port changes states through `&self`, from several threads.
    states: Mutex<BTreeMap<ExtensionId, ExtensionState>>,
}

impl ExtensionStates for FakeExtensionStates {
    type Shared<V: Send + fmt::Debug + 'static> = FakeShared<V>;

    fn update<T>(
        &self,
        extension: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        let state = states.remove(extension).unwrap_or_default();
        let (state, result) = change(state);
        states.insert(extension.clone(), state);
        result
    }
}
