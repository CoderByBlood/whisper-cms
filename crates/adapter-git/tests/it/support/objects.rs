//! Loose objects and packs of a clone, for tests that damage them.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::support::GitFixture;
use testkit::conformance::repository::RepositoryFixture;

/// The clone's packs, unpacked into loose objects.
pub fn unpack(fixture: &GitFixture, clone: &Path) {
    for pack in packs(clone) {
        let moved = fixture.destination("moved.pack");
        fs::rename(&pack, &moved).unwrap();
        for extension in ["idx", "rev"] {
            let _ = fs::remove_file(pack.with_extension(extension));
        }
        let status = fixture
            .git
            .command(clone)
            .arg("unpack-objects")
            .arg("-q")
            .stdin(fs::File::open(&moved).unwrap())
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
}

/// The pack files of the clone at `clone`.
pub fn packs(clone: &Path) -> Vec<PathBuf> {
    fs::read_dir(clone.join(".git/objects/pack"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "pack"))
        .collect()
}

/// The file of the loose object `id` (hexadecimal).
pub fn loose(clone: &Path, id: &str) -> PathBuf {
    let (directory, file) = id.split_at(2);
    clone.join(".git/objects").join(directory).join(file)
}

/// The id of `revision` in the clone, from the `git` program.
pub fn id(fixture: &GitFixture, clone: &Path, revision: &str) -> String {
    fixture.git.run(clone, &["rev-parse", revision]).unwrap()
}

/// Lets the file at `path`, which Git made read-only, be written.
pub fn writable(path: &Path) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the tests damage object files Git made read-only"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).unwrap();
}
