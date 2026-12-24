//! The million settings files of specs/029-extension-configuration SC-003. This is no measurement: it is
//! here because it needs a release build, and runs with the profile `timing`.

use std::thread;

use crate::random_settings::read;

#[test]
fn of_a_million_settings_files_none_gives_what_breaks_a_rule() {
    let each: u64 = if cfg!(debug_assertions) {
        12_500
    } else {
        250_000
    };
    let given: u64 = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| scope.spawn(move || read(part * each, each)))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!(given > each, "{given}");
}
