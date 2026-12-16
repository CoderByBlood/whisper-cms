//! The fixture workspaces under `tests/fixtures`.

use std::path::{Path, PathBuf};

/// The path of a fixture workspace under `tests/fixtures`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}
