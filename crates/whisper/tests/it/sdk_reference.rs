//! How soon the harness stops a handler that never ends: specs/024-extension-sdk US3 scenario 3.

use std::time::Duration;

use crate::forever::stopped;
use crate::sdk::LANGUAGES;

#[test]
fn a_handler_that_never_ends_is_stopped_within_one_second() {
    for language in LANGUAGES {
        let (_, took) = stopped(language);
        println!("{language}: the whole run took {took:?}");
        assert!(
            took < Duration::from_secs(1),
            "{language}: the whole run took {took:?}"
        );
    }
}
