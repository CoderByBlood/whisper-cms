//! The harness stops a handler that never ends: specs/024-extension-sdk US3 scenario 3.

use crate::forever::stopped;
use crate::sdk::LANGUAGES;

#[test]
fn a_handler_that_never_ends_is_stopped() {
    for language in LANGUAGES {
        let (outcome, _) = stopped(language);
        assert!(
            ["out-of-work", "out-of-time"].contains(&&*outcome),
            "{language}: {outcome}"
        );
    }
}
