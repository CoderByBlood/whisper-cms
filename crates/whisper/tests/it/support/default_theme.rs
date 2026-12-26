//! The default theme as `whisper` holds it, and sites that show it (specs/032-default-theme).

use std::fs;
use std::path::{Path, PathBuf};

use testkit::packages::Package;

use crate::process::command;
use crate::sdk_serve::files_of;
use crate::site_repository::{ONE, Site, assert_status};

/// The id of the default theme.
pub const DEFAULT: &str = "whispercms/default";

/// Its version, which `cargo xtask default-theme build` gives it.
pub const VERSION: &str = "0.1.1";

/// The names of the list of its files and of the signature, which [`files_of`] leaves out.
const SIGNED: [&str; 2] = ["files.sha256", "files.sha256.sig"];

/// The folder with its package, which also has the public key of its publisher.
pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("default-theme")
}

/// The site that comes with the starter of themes.
pub fn test_site() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme/tests/site")
}

/// Its package, as it is in the repository, with its list and signature.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn packaged() -> Package {
    let folder = folder();
    let signed = SIGNED.map(|name| (name.to_owned(), fs::read(folder.join(name)).unwrap()));
    let files = files_of(&folder).into_iter().chain(signed);
    files.filter(|(path, _)| path != "publisher.pub").fold(
        Package::plugin(DEFAULT, "0.0.0"),
        |package, (path, bytes)| package.with(&path, &bytes),
    )
}

/// Commits the files of `folder` to `site`.
pub fn commit_files(site: &Site, folder: &Path) {
    let files = files_of(folder);
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

/// Has `whisper theme add` put the default theme in `site`, and commits what it wrote.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn add_to(site: &Site) {
    let origin = &site.origin;
    // Posts may have been imported past the working copy, whose files the next commit has.
    let reset = ["reset", "--hard", "--quiet"];
    site.git.run(origin, &reset).unwrap();
    let place = origin.display().to_string();
    let added = command(&["theme", "add", "--site", &place], &[]).output();
    assert_status(&added.unwrap(), 0);
    let list = ["ls-files", "--others", "--modified", "--exclude-standard"];
    let written = site.git.run(origin, &list).unwrap();
    let files: Vec<(&str, Vec<u8>)> = written
        .lines()
        .map(|path| (path, fs::read(origin.join(path)).unwrap()))
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (*path, bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

/// The site in `folder`, shown through the default theme.
pub fn shown_by_default(folder: &Path) -> Site {
    let site = Site::new(ONE);
    commit_files(&site, folder);
    add_to(&site);
    site
}

/// Writes the files of the folder `from` below `to`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn copy(from: &Path, to: &Path) {
    for (path, bytes) in files_of(from) {
        let path = path
            .split('/')
            .fold(to.to_path_buf(), |all, part| all.join(part));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}
