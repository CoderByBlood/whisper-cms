//! What a server remembers about its extensions (research R10).

use std::collections::BTreeMap;
use std::fmt;
use std::mem::take;
use std::sync::{Mutex, PoisonError};

use application::extensions::{ExtensionState, ExtensionStates};
use domain::policy::ExtensionId;

use crate::shared::Locked;

/// Keeps the state of each extension in memory, for as long as this lives.
///
/// One lock is enough: a change is a few comparisons, and invocations are not among them.
#[derive(Debug, Default)]
pub struct MemoryStates {
    states: Mutex<BTreeMap<ExtensionId, ExtensionState>>,
}

impl ExtensionStates for MemoryStates {
    type Shared<V: Send + fmt::Debug + 'static> = Locked<V>;

    fn update<T>(
        &self,
        extension: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        // Where it is, as every handler asks for it: only the first time makes a place.
        if let Some(kept) = states.get_mut(extension) {
            let (state, result) = change(take(kept));
            *kept = state;
            return result;
        }
        let (state, result) = change(ExtensionState::default());
        states.insert(extension.clone(), state);
        result
    }
}
