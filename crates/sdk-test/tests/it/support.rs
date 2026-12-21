//! The `whisper` beside the tests, and the fixture plugins.

use std::path::{Path, PathBuf};

use whispercms_test::{Plugin, Whisper};

/// The `whisper` that was built with these tests: in the nearest folder above theirs that has
/// one, which is the profile's folder of the target directory.
pub fn whisper() -> Whisper {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = format!("whisper{}", std::env::consts::EXE_SUFFIX);
    let found = exe
        .ancestors()
        .map(|folder| folder.join(&name))
        .find(|program| program.is_file());
    let Some(program) = found else {
        panic!(
            "`whisper` is not built beside {}; build it first: cargo build -p whisper",
            exe.display()
        );
    };
    Whisper::at(program)
}

/// The fixture project `name` of `language`.
pub fn fixture(language: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../whisper/tests/fixtures/sdk")
        .join(language)
        .join(name)
}

/// The fixture `name` of `language`, built.
pub fn built(language: &str, name: &str) -> Plugin {
    match Plugin::build_with(whisper(), fixture(language, name)) {
        Ok(plugin) => plugin,
        Err(error) => panic!("{error}"),
    }
}
