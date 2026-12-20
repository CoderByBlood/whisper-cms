//! Extension packages for tests: built and signed in memory, and written to disk
//! (specs/020-extension-packages).

pub mod modules;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use application::configuration::{Key, Node, Position, Value};
use domain::extension::{Digest, FileList, PackagePath};
use domain::policy::SigningKey;

use crate::fakes::{FakePackageFiles, FakeSignatures};
use crate::git::Signer;

/// The files of a package, which may be as wrong as a test wants them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    files: BTreeMap<String, Vec<u8>>,
}

/// The manifest of the extension `id`.
#[must_use]
pub fn manifest(id: &str, version: &str, kind: &str) -> String {
    format!(
        "schema = 1\nid = \"{id}\"\nversion = \"{version}\"\nkind = \"{kind}\"\n\
         host_interface = \"^0.1\"\n"
    )
}

impl Package {
    /// A plugin with a small module, not sealed.
    #[must_use]
    pub fn plugin(id: &str, version: &str) -> Self {
        let files = [
            (
                PackagePath::MANIFEST.to_owned(),
                manifest(id, version, "plugin").into_bytes(),
            ),
            (PackagePath::MODULE.to_owned(), modules::small()),
        ];
        Self {
            files: files.into(),
        }
    }

    /// A theme with a small module, a template, and an asset, not sealed.
    #[must_use]
    pub fn theme(id: &str, version: &str) -> Self {
        Self::plugin(id, version)
            .with(
                PackagePath::MANIFEST,
                manifest(id, version, "theme").as_bytes(),
            )
            .with("templates/post.html", b"<h1>{{ title }}</h1>\r\n")
            .with("assets/css/site.css", b"body { margin: 0 }\n")
    }

    /// This package with `bytes` as the file at `path`.
    #[must_use]
    pub fn with(mut self, path: &str, bytes: &[u8]) -> Self {
        self.files.insert(path.to_owned(), bytes.to_vec());
        self
    }

    /// This package without the file at `path`.
    #[must_use]
    pub fn without(mut self, path: &str) -> Self {
        self.files.remove(path);
        self
    }

    /// This package with the text `from` in its manifest replaced by `to`.
    #[must_use]
    pub fn manifest_with(self, from: &str, to: &str) -> Self {
        let text = self.text(PackagePath::MANIFEST).replace(from, to);
        self.with(PackagePath::MANIFEST, text.as_bytes())
    }

    /// The file at `path` as text, empty if there is none.
    #[must_use]
    pub fn text(&self, path: &str) -> String {
        self.files
            .get(path)
            .map_or_default(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// The files.
    #[must_use]
    pub const fn files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.files
    }

    /// This package with the list of its files, as sealing writes it. Files that cannot be in a list
    /// are left out of it.
    #[must_use]
    pub fn sealed(self) -> Self {
        let entries = self
            .files
            .iter()
            .filter(|(path, _)| {
                ![PackagePath::LIST, PackagePath::SIGNATURE].contains(&path.as_str())
            })
            .filter_map(|(path, bytes)| {
                let path = PackagePath::new(path).ok()?;
                Some((path, Digest::of(bytes)))
            })
            .collect();
        let text = FileList::new(entries).map_or_default(|list| list.text());
        self.with(PackagePath::LIST, text.as_bytes())
    }

    /// This package, sealed and signed by `signer` as `ssh-keygen` signs.
    ///
    /// # Errors
    ///
    /// As [`Signer::sign`].
    pub fn signed(self, signer: &Signer) -> Result<Self, String> {
        let sealed = self.sealed();
        let list = sealed.text(PackagePath::LIST);
        signer
            .sign("whispercms-extension", list.as_bytes())
            .map(|signature| sealed.with(PackagePath::SIGNATURE, signature.as_bytes()))
    }

    /// This package, sealed, with a signature by `key` that [`FakeSignatures`] accepts.
    #[must_use]
    pub fn signed_for_fakes(self, key: &SigningKey) -> Self {
        let sealed = self.sealed();
        let list = sealed.text(PackagePath::LIST);
        let signature = FakeSignatures::sign_package(key, list.as_bytes());
        sealed.with(PackagePath::SIGNATURE, &signature)
    }

    /// Writes this package to the folder `folder`, which is created if it is missing.
    ///
    /// # Errors
    ///
    /// The operating system's.
    pub fn write(&self, folder: &Path) -> io::Result<()> {
        let mut files = self.files.iter();
        fs::create_dir_all(folder).and_then(|()| {
            files.try_for_each(|(path, bytes)| {
                let file = folder.join(path);
                file.parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&file, bytes))
            })
        })
    }

    /// `files` with this package at `folder`.
    #[must_use]
    pub fn add_to(&self, files: FakePackageFiles, folder: &Path) -> FakePackageFiles {
        self.files.iter().fold(files, |files, (path, bytes)| {
            files.with_file(&folder.join(path), bytes.clone())
        })
    }
}

/// Parses `text` as [`manifest`] writes it, a value a line: `key = "text"`, `key = 1`, or a line
/// `[table]`, whose keys follow; any other value is a boolean. For fakes of the configuration files,
/// which know no format.
#[must_use]
pub fn document(text: &str) -> Node {
    let mut top: Vec<(Key, Node)> = Vec::new();
    let mut inside = false;
    for (line, text) in (1..).zip(text.lines()) {
        let at = |column| Position::new(line, column);
        let name = text.strip_prefix('[').and_then(|t| t.strip_suffix(']'));
        let entry = if let Some(name) = name {
            inside = true;
            let table = (at(1), name.to_owned(), at(1), Value::Table(Vec::new()));
            Some((table, false))
        } else {
            text.split_once(" = ").map(|(key, value)| {
                let column = u32::try_from(key.len() + 4).unwrap_or(u32::MAX);
                let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
                let parsed = quoted.map_or_else(
                    || {
                        value
                            .parse()
                            .map_or(Value::Boolean(value == "true"), Value::Integer)
                    },
                    |text| Value::String(text.to_owned()),
                );
                ((at(1), key.to_owned(), at(column), parsed), inside)
            })
        };
        let Some(((key_at, name, value_at, value), inside)) = entry else {
            continue;
        };
        let entry = (
            Key {
                name,
                position: key_at,
            },
            Node {
                position: value_at,
                value,
            },
        );
        match top.last_mut() {
            Some((
                _,
                Node {
                    value: Value::Table(entries),
                    ..
                },
            )) if inside => entries.push(entry),
            _ => top.push(entry),
        }
    }
    Node {
        position: Position::new(1, 1),
        value: Value::Table(top),
    }
}
