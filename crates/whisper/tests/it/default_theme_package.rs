//! The package of the default theme in the repository: what the starter gives, signed, and in `whisper`
//! as it is in its folder (specs/032-default-theme research R11). That both starters show the same pages
//! is in `theme_starter`, which builds them.

use std::fs;
use std::path::{Path, PathBuf};

use adapter_config::PackageFolder;
use adapter_signing::SshSignatures;
use application::content::{ContentEntry, EntryKind};
use application::repository::{SignatureVerifier, SignedContent};
use domain::policy::SigningKey;
use testkit::conformance::content_files::Tree;
use testkit::conformance::package_files;

use crate::default_theme::{DEFAULT, folder, packaged};
use crate::sdk_serve::files_of;

#[path = "../../src/extension/embedded.rs"]
mod embedded;

use embedded::{DEFAULT_THEME, Embedded, PACKAGE, PUBLISHER_KEY};

#[test]
fn whisper_holds_the_package_that_is_in_the_folder() {
    let package = packaged();
    let scratch = tempfile::tempdir().unwrap();
    fs::write(scratch.path().join("file"), "not a folder").unwrap();
    let files = package.files();
    let tree = Tree {
        root: Path::new(PACKAGE),
        entries: files
            .keys()
            .map(|path| ContentEntry {
                path: path.into(),
                kind: EntryKind::File,
            })
            .collect(),
        files: files
            .iter()
            .map(|(path, bytes)| (PathBuf::from(path), bytes.clone()))
            .collect(),
        missing: &scratch.path().join("missing"),
        linked_root: None,
        file_root: &scratch.path().join("file"),
    };
    package_files::check(&Embedded(PackageFolder), &tree, 3).unwrap();
    assert_eq!(DEFAULT_THEME, DEFAULT);
    let key = fs::read_to_string(folder().join("publisher.pub")).unwrap();
    assert_eq!(PUBLISHER_KEY, key);
}

#[test]
fn its_publisher_signed_the_list_of_its_files() {
    let package = packaged();
    let files = package.files();
    let list = files.get("files.sha256").unwrap();
    let signature = files.get("files.sha256.sig").unwrap();
    let signed = SshSignatures.verify(SignedContent::ExtensionPackage, signature, list);
    assert_eq!(signed, Ok(SigningKey::parse(PUBLISHER_KEY).unwrap()));
    assert_eq!(
        package.clone().sealed().files().get("files.sha256"),
        Some(list)
    );
}

#[test]
fn its_templates_and_assets_are_those_of_the_starter() {
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme");
    for part in ["assets", "templates"] {
        let (ours, starters) = (
            files_of(&folder().join(part)),
            files_of(&starter.join(part)),
        );
        assert!(
            ours == starters,
            "{part}: run `cargo xtask default-theme build`"
        );
    }
}

/// The key of the project signs what is shipped, and another may stand in for it only until then.
#[test]
fn it_is_signed_with_the_key_of_the_project() {
    assert!(!PUBLISHER_KEY.contains("throwaway"), "{PUBLISHER_KEY}");
}
