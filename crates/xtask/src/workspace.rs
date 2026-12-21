//! Reading the workspace's Rust sources and configuration files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::report::Finding;

/// A Rust source file of the workspace: its workspace-relative path, with `/` separators, and
/// its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Path relative to the workspace root, with `/` separators, e.g. `crates/domain/src/lib.rs`.
    pub path: String,
    /// The file's contents.
    pub text: String,
}

impl SourceFile {
    /// A source file at `path` (workspace-relative, `/` separators) containing `text`.
    #[must_use]
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
        }
    }

    /// The directory name of the crate the file belongs to (`crates/<name>/…`), if any.
    #[must_use]
    pub fn crate_name(&self) -> Option<&str> {
        let mut parts = self.path.split('/');
        (parts.next() == Some("crates"))
            .then(|| parts.next())
            .flatten()
    }

    /// The path inside the crate (`src/lib.rs`), if the file belongs to one.
    #[must_use]
    pub fn path_in_crate(&self) -> Option<&str> {
        self.path
            .splitn(3, '/')
            .nth(2)
            .filter(|_| self.crate_name().is_some())
    }

    /// Whether the file is library code: under `src/` of a workspace crate other than `xtask`,
    /// and neither `src/main.rs` nor under `src/bin/`. The library-only source rules
    /// (`untyped-error`, `direct-print`) apply to these files.
    #[must_use]
    pub fn is_library_code(&self) -> bool {
        self.crate_name().is_some_and(|name| name != "xtask")
            && self.path_in_crate().is_some_and(|path| {
                path.starts_with("src/") && path != "src/main.rs" && !path.starts_with("src/bin/")
            })
    }
}

/// A configuration file that may hold coverage settings: a `Cargo.toml`, `.cargo/config.toml`,
/// `Makefile.toml`, or a GitHub Actions workflow or action under `.github/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFile {
    /// Path relative to the workspace root, with `/` separators.
    pub path: String,
    /// The file's contents.
    pub text: String,
}

impl ConfigFile {
    /// A configuration file at `path` (workspace-relative, `/` separators) containing `text`.
    #[must_use]
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
        }
    }
}

/// The files the source guardrails read: every `.rs` file and `Cargo.toml` under `crates/`
/// (except build output, the test fixtures, and the starters' templates, which are other
/// projects), plus the root's configuration files.
pub(crate) struct WorkspaceFiles {
    pub sources: Vec<SourceFile>,
    pub config_files: Vec<ConfigFile>,
}

const ROOT_CONFIG_FILES: [&str; 3] = ["Cargo.toml", ".cargo/config.toml", "Makefile.toml"];

/// Reads the workspace at `root`. Every file or directory that cannot be read is a finding.
pub(crate) fn read_workspace(root: &Path) -> Result<WorkspaceFiles, Vec<Finding>> {
    let github = root.join(".github");
    let workflows = if github.is_dir() {
        walk(root, &github)
    } else {
        Vec::new()
    };
    let (paths, mut errors): (Vec<_>, Vec<_>) = walk(root, &root.join("crates"))
        .into_iter()
        .chain(workflows)
        .partition(Result::is_ok);
    let mut sources = Vec::new();
    let mut config_files = Vec::new();
    let root_configs = ROOT_CONFIG_FILES
        .iter()
        .map(|name| root.join(name))
        .filter(|path| path.is_file());
    for path in paths.into_iter().flatten().chain(root_configs) {
        let relative = relative_path(root, &path);
        match fs::read_to_string(&path) {
            Ok(text) if is_rust(&relative) => sources.push(SourceFile::new(relative, text)),
            Ok(text) => config_files.push(ConfigFile::new(relative, text)),
            Err(error) => errors.push(Err(read_error(&relative, &error))),
        }
    }
    let findings: Vec<Finding> = errors.into_iter().filter_map(Result::err).collect();
    if findings.is_empty() {
        Ok(WorkspaceFiles {
            sources,
            config_files,
        })
    } else {
        Err(findings)
    }
}

fn walk(root: &Path, dir: &Path) -> Vec<Result<PathBuf, Finding>> {
    match fs::read_dir(dir) {
        Err(error) => visit(root, dir, Err(error)),
        Ok(entries) => entries
            .flat_map(|entry| visit(root, dir, entry.map(|entry| entry.path())))
            .collect(),
    }
}

/// The files under one directory entry; `parent` names the directory if the entry is unreadable.
fn visit(root: &Path, parent: &Path, entry: io::Result<PathBuf>) -> Vec<Result<PathBuf, Finding>> {
    let path = match entry {
        Ok(path) => path,
        Err(error) => return vec![Err(read_error(&relative_path(root, parent), &error))],
    };
    let relative = relative_path(root, &path);
    if path.is_dir() {
        if is_skipped_dir(&relative) {
            Vec::new()
        } else {
            walk(root, &path)
        }
    } else if is_rust(&relative) || relative.ends_with("/Cargo.toml") || is_workflow(&relative) {
        vec![Ok(path)]
    } else {
        Vec::new()
    }
}

/// A GitHub Actions workflow (`.github/workflows/*.yml`) or action (`.github/actions/**/action.yml`),
/// `.yaml` included.
pub(crate) fn is_workflow(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let yaml = |name: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|e| e == "yml" || e == "yaml")
    };
    match parts.as_slice() {
        [".github", "workflows", name] => yaml(name),
        [".github", "actions", .., name] => {
            yaml(name)
                && Path::new(name)
                    .file_stem()
                    .is_some_and(|stem| stem == "action")
        }
        _ => false,
    }
}

fn is_rust(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == "rs")
}

/// Build output, the test fixtures, and the templates of `whisper extension new`
/// (specs/024-extension-sdk/research.md R15), which are other projects.
fn is_skipped_dir(relative: &str) -> bool {
    let parts: Vec<&str> = relative.split('/').collect();
    parts.last() == Some(&"target")
        || matches!(
            parts.as_slice(),
            ["crates", _, "tests", "fixtures"] | ["crates", "whisper", "starters"]
        )
}

/// `path` relative to `root`, which every path read here is under, with `/` separators.
fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .iter()
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn read_error(path: &str, error: &io::Error) -> Finding {
    Finding::new(
        "workspace: unreadable file",
        path,
        format!("could not be read: {error}"),
    )
}
