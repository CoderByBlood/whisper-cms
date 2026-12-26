//! Contract tests of `cargo xtask default-theme` (specs/032-default-theme/contracts/whisper-cli.md), with
//! a runner that writes what the real commands would.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use xtask::{
    DEFAULT_THEME, DefaultTheme, ToolError, ToolOutput, ToolRunner, default_theme_command,
};

use crate::temp::temp_workspace;

const PACKAGE: &str =
    "crates/whisper/tests/fixtures/sdk/assemblyscript/target/default-theme/package";

const MANIFEST: &str =
    "crates/whisper/tests/fixtures/sdk/assemblyscript/target/default-theme/package.json";

/// Writes the manifest of a new project, and `files` when the package is sealed, and fails the command that has `failing` in it.
#[derive(Default)]
struct Builder {
    files: Vec<(&'static str, &'static str)>,
    failing: Option<&'static str>,
    /// Whether a new project has a manifest.
    project: bool,
    ran: Mutex<Vec<String>>,
}

impl ToolRunner for Builder {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        let line = format!("{program} {}", args.join(" "));
        self.ran.lock().unwrap().push(line.clone());
        if args.contains(&"new") && self.project {
            let manifest = "{\n  \"version\": \"0.1.0\",\n  \"sdk\": \"0.1.0\"\n}\n";
            let path = dir.join(MANIFEST);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, manifest).unwrap();
        }
        if args.contains(&"seal") {
            for (path, text) in &self.files {
                let path = dir.join(PACKAGE).join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
        }
        let failed = self.failing.is_some_and(|part| line.contains(part));
        Ok(ToolOutput {
            status: i32::from(failed),
            stdout: String::new(),
            stderr: "no such thing".to_owned(),
        })
    }
}

fn made() -> Builder {
    Builder {
        files: vec![
            ("extension.toml", "schema = 1\n"),
            ("templates/index.html", "<h1>a</h1>\n"),
            ("files.sha256", "list\n"),
        ],
        project: true,
        ..Builder::default()
    }
}

/// What is at `path` in the theme of `root`.
fn there(root: &Path, path: &str) -> Option<String> {
    fs::read_to_string(root.join(DEFAULT_THEME).join(path)).ok()
}

fn at(path: &str) -> String {
    format!("{DEFAULT_THEME}/{path}")
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let files: Vec<_> = files.iter().map(|(path, text)| (at(path), text)).collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    temp_workspace(name, &files).unwrap()
}

#[test]
fn the_package_is_made_from_the_starter_and_waits_for_its_signature() {
    let root = workspace(
        "theme-build",
        &[
            ("publisher.pub", "ssh-ed25519 AAAA whispercms\n"),
            ("files.sha256", "old\n"),
            ("files.sha256.sig", "old\n"),
            ("templates/old.html", "old"),
        ],
    );
    let left = root.join(PACKAGE).join("left.html");
    fs::create_dir_all(left.parent().unwrap()).unwrap();
    fs::write(&left, "left").unwrap();
    let builder = made();
    let said = default_theme_command(&root, DefaultTheme::Build, &builder).unwrap();
    assert!(said.starts_with("wrote 3 files to crates/whisper/default-theme;"));
    assert!(said.contains("ssh-keygen -Y sign -f KEY -n whispercms-extension crates/"));
    let ran = builder.ran.lock().unwrap().clone();
    let of = |part: &str| ran.iter().position(|line| line.contains(part));
    let order = [" ci ", " new ", " build ", " seal "].map(of);
    assert_eq!(order, [Some(0), Some(1), Some(2), Some(3)], "{ran:?}");
    assert!(ran[1].contains("--id whispercms/default --kind theme --language assemblyscript"));
    let manifest = fs::read_to_string(root.join(MANIFEST)).unwrap();
    // Only the version of the project is raised.
    assert_eq!(
        manifest,
        "{\n  \"version\": \"0.1.1\",\n  \"sdk\": \"0.1.0\"\n}\n"
    );
    assert_eq!(
        there(&root, "templates/index.html").unwrap(),
        "<h1>a</h1>\n"
    );
    assert_eq!(there(&root, "files.sha256").unwrap(), "list\n");
    let key = there(&root, "publisher.pub").unwrap();
    assert_eq!(key, "ssh-ed25519 AAAA whispercms\n", "the key stays");
    for gone in ["files.sha256.sig", "templates/old.html", "left.html"] {
        assert_eq!(there(&root, gone), None, "{gone}");
    }
}

#[test]
fn a_package_that_is_the_same_keeps_its_signature() {
    let root = workspace("theme-same", &[]);
    let build = || default_theme_command(&root, DefaultTheme::Build, &made()).unwrap();
    assert!(build().starts_with("wrote 3 files"));
    assert!(build().starts_with("wrote 3 files"), "it is not signed");
    fs::write(root.join(at("files.sha256.sig")), "signed").unwrap();
    assert_eq!(
        build(),
        "the default theme is unchanged, and its signature stays\n"
    );
    assert_eq!(there(&root, "files.sha256.sig").unwrap(), "signed");
}

#[test]
fn what_cannot_be_made_leaves_the_package_as_it_was() {
    let root = workspace("theme-fail", &[("files.sha256", "old\n")]);
    let failing = Builder {
        failing: Some(" build "),
        ..made()
    };
    let said = default_theme_command(&root, DefaultTheme::Build, &failing).unwrap_err();
    assert!(said.contains(" extension build "), "{said}");
    assert!(said.ends_with("failed:\nno such thing"), "{said}");
    // Nothing is made.
    let said = default_theme_command(&root, DefaultTheme::Build, &Builder::default()).unwrap_err();
    assert!(said.contains("package"), "{said}");
    let empty = Builder {
        files: Vec::new(),
        ..made()
    };
    let said = default_theme_command(&root, DefaultTheme::Build, &empty).unwrap_err();
    assert!(said.contains("/package: "), "{said}");
    assert_eq!(there(&root, "files.sha256").unwrap(), "old\n");
    // What is in the way of the package cannot be removed.
    let root = temp_workspace("theme-file", &[(DEFAULT_THEME, b"a file")]).unwrap();
    let said = default_theme_command(&root, DefaultTheme::Build, &made()).unwrap_err();
    assert!(said.contains("default-theme: "), "{said}");
    // Neither what is in the way of the project.
    let root = temp_workspace(
        "theme-blocked",
        &[("crates/whisper/tests/fixtures/sdk/assemblyscript", b"")],
    )
    .unwrap();
    let said = default_theme_command(&root, DefaultTheme::Build, &made()).unwrap_err();
    assert!(said.contains("default-theme"), "{said}");
    let without = Builder {
        project: false,
        ..made()
    };
    let root = workspace("theme-no-project", &[("files.sha256", "old\n")]);
    let said = default_theme_command(&root, DefaultTheme::Build, &without).unwrap_err();
    assert!(said.contains("package.json: "), "{said}");
    assert_eq!(there(&root, "files.sha256").unwrap(), "old\n");
}

#[test]
fn the_check_runs_the_tests_of_the_merge_gates() {
    let root = workspace(
        "theme-check",
        &[("publisher.pub", "ssh-ed25519 AAAA whispercms\n")],
    );
    let runner = Builder::default();
    let said = default_theme_command(&root, DefaultTheme::Check, &runner).unwrap();
    assert!(said.starts_with("the default theme is what the starter gives"));
    let ran = runner.ran.lock().unwrap().clone();
    assert_eq!(ran.len(), 1);
    assert!(
        ran[0].ends_with("--package whisper -E test(/^(default_theme_package|theme_starter)::/)")
    );
    let failing = Builder {
        failing: Some("nextest"),
        ..Builder::default()
    };
    let said = default_theme_command(&root, DefaultTheme::Check, &failing).unwrap_err();
    assert!(said.contains("no such thing"), "{said}");
}

#[test]
fn a_throwaway_key_does_not_pass_and_neither_does_none() {
    let runner = Builder::default();
    let root = workspace(
        "theme-throwaway",
        &[("publisher.pub", "ssh-ed25519 AAAA throwaway\n")],
    );
    let said = default_theme_command(&root, DefaultTheme::Check, &runner).unwrap_err();
    assert!(said.contains("signed with a throwaway key"), "{said}");
    let root = workspace("theme-keyless", &[]);
    let said = default_theme_command(&root, DefaultTheme::Check, &runner).unwrap_err();
    assert!(said.contains("publisher.pub"), "{said}");
    assert!(runner.ran.lock().unwrap().is_empty());
}
