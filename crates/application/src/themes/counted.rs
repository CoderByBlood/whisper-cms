//! Whether what a theme does counts for whether it may go on.

use std::fmt;

use domain::policy::ExtensionId;

use crate::extensions::{ExtensionState, ExtensionStates};

/// The states of extensions, unless what is done is `uncounted`: then each change begins with a new state, and nothing is
/// remembered of it (specs/040-blue-green-swaps research R6).
pub(super) struct Counted<'a, T> {
    pub(super) states: &'a T,
    pub(super) uncounted: bool,
}

impl<S: ExtensionStates> ExtensionStates for Counted<'_, S> {
    type Shared<V: Send + fmt::Debug + 'static> = S::Shared<V>;

    fn update<T>(
        &self,
        extension: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T {
        if self.uncounted {
            change(ExtensionState::default()).1
        } else {
            self.states.update(extension, change)
        }
    }
}
