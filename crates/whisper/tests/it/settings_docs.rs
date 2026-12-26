//! What docs/guide/extensions.md and docs/guide/themes.md say of settings is true: their plugin and their theme
//! build and pass their tests in both languages, with the same settings (specs/029-extension-configuration
//! FR-024).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use adapter_config::TomlFiles;
use application::extensions::parse_manifest;

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::write;

/// Builds the example of `docs`, of `kind`, in `language`, whose tests must end with `ending`, and gives what
/// its manifest says of its settings.
fn built(docs: &'static str, kind: &str, language: &str, ending: &str) -> String {
    let shop = Shop::new();
    let folder = project(&shop, kind, language);
    // What the documentation says to replace.
    for name in [
        "hello.toml",
        "hello.rs",
        "pages.toml",
        "front-page.toml",
        "menus.toml",
        "widgets.toml",
        "pages.rs",
    ] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(docs, "settings", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with(ending), "{tested}");
    let text = fs::read(folder.join("package/extension.toml")).unwrap();
    let manifest = parse_manifest(&TomlFiles, Path::new("extension.toml"), &text).unwrap();
    format!("{:?}{:?}", manifest.settings, manifest.capabilities)
}

/// The example of `docs` in both languages, which declares `setting`.
fn is_the_same(docs: &'static str, kind: &str, ending: &str, setting: &str) {
    let [rust, assemblyscript] = std::thread::scope(|scope| {
        let rust = scope.spawn(|| built(docs, kind, "rust", ending));
        let assemblyscript = built(docs, kind, "assemblyscript", ending);
        [rust.join().unwrap(), assemblyscript]
    });
    assert!(rust.contains(setting), "{rust}");
    assert_eq!(rust, assemblyscript);
}

#[test]
fn the_plugin_is_built_and_tested_in_both_languages() {
    let docs = include_str!("../../../../docs/guide/extensions.md");
    is_the_same(docs, "plugin", "5 tests, 0 failed\n", "currency");
}

#[test]
fn the_theme_is_built_and_tested_in_both_languages() {
    let docs = include_str!("../../../../docs/guide/themes.md");
    is_the_same(docs, "theme", "2 tests, 0 failed\n", "accent");
}
