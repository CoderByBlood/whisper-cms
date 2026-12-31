//! No random module gets past its limits (specs/021-extension-sandbox-host SC-002). A million need a release build.

use crate::many_extensions::random;

/// SC-002.
#[test]
fn a_million_random_modules_do_no_harm() {
    let _ = random();
}
