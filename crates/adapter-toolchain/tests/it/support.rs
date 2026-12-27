//! Where the fixtures are, and projects made for one test.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use application::extensions::ToolchainError;
use domain::extension::project::Built;
use domain::extension::{EventName, HostInterface};
use wasmparser::{Parser, Payload};

/// The fixture project `name` of `language`, `rust` or `assemblyscript`.
pub fn fixture(language: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../whisper/tests/fixtures/sdk")
        .join(language)
        .join(name)
}

/// A folder of its own below the workspace's target directory, where the workspace's pinned
/// toolchain applies.
pub fn scratch() -> Result<tempfile::TempDir, String> {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).map_err(|error| error.to_string())
}

/// Writes `files`, each a path below `root` and its text.
pub fn write(root: &Path, files: &[(&str, &str)]) -> Result<(), String> {
    files.iter().try_for_each(|(path, text)| {
        let path = root.join(path);
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, text))
            .map_err(|error| format!("{}: {error}", path.display()))
    })
}

/// What `module` imports, as `module.name`; what it exports; and whether it has a start section.
pub fn shape(module: &[u8]) -> (Vec<String>, Vec<String>, bool) {
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut start = false;
    for payload in Parser::new(0).parse_all(module).flatten() {
        match payload {
            Payload::ImportSection(section) => imports.extend(
                section
                    .into_iter()
                    .flatten()
                    .map(|import| format!("{}.{}", import.module, import.name)),
            ),
            Payload::ExportSection(section) => exports.extend(
                section
                    .into_iter()
                    .flatten()
                    .map(|export| export.name.to_owned()),
            ),
            Payload::StartSection { .. } => start = true,
            _ => {}
        }
    }
    imports.sort();
    exports.sort();
    (imports, exports, start)
}

/// The imports that an extension without settings can have, as [`shape`] names them.
pub fn host_functions() -> Vec<String> {
    let all = HostInterface::FUNCTIONS
        .iter()
        .filter(|one| one.only.is_none())
        .filter(|one| {
            !matches!(
                one.module,
                "whispercms:settings" | "whispercms:content" | "whispercms:sitemap"
            )
        });
    let mut names: Vec<String> = all
        .map(|one| format!("{}.{}", one.module, one.name))
        .collect();
    names.sort();
    names
}

/// Builds the fixtures of `language` that decide about the sitemap, and looks at what they handle.
pub fn decides_about_the_sitemap(
    language: &str,
    compile: impl Fn(&Path) -> Result<Built, ToolchainError>,
) -> Result<(), ToolchainError> {
    for (name, more) in [
        ("seo", Some(EventName::ContentResolved)),
        ("theme-seo", None),
    ] {
        let built = compile(&fixture(language, name))?;
        let handled: BTreeSet<_> = EventName::OF_THEMES.into_iter().chain(more).collect();
        let expected = if name == "seo" {
            // It leaves out only.
            &handled - &[EventName::SitemapAdditions].into()
        } else {
            handled
        };
        assert_eq!(built.handled, expected, "{name}");
        let (imports, exports, _) = shape(&built.module);
        let answers = "whispercms:sitemap.answer".to_owned();
        assert!(imports.contains(&answers), "{name}: {imports:?}");
        let entry = "whispercms_event".to_owned();
        assert!(exports.contains(&entry), "{name}: {exports:?}");
    }
    Ok(())
}
