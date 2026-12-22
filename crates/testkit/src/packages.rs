//! Extension packages for tests: built and signed in memory, and written to disk
//! (specs/020-extension-packages).

pub mod modules;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use application::configuration::{Key, Node, Position, Value};
use domain::extension::{Capability, Digest, FileList, Need, PackagePath};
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
         host_interface = \"^0.3\"\n"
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

    /// A theme with the fallback as its only route, the module [`modules::theme`], a template, and
    /// an asset, not sealed.
    #[must_use]
    pub fn theme(id: &str, version: &str) -> Self {
        Self::plugin(id, version)
            .with(
                PackagePath::MANIFEST,
                format!(
                    "{}template_language = \"jinja\"\nroutes = [\"GET fallback\"]\n",
                    manifest(id, version, "theme")
                )
                .as_bytes(),
            )
            .with(PackagePath::MODULE, &modules::theme())
            .with("templates/post.html", b"<h1>{{ title }}</h1>\r\n")
            .with("assets/css/site.css", b"body { margin: 0 }\n")
    }

    /// This package, whose manifest also requests `capability`, as `need` says.
    #[must_use]
    pub fn requesting(self, capability: Capability, need: Need) -> Self {
        let text = format!(
            "{}\n[capabilities.{capability}]\nneed = \"{}\"\n",
            self.text(PackagePath::MANIFEST),
            need.as_str()
        );
        self.with(PackagePath::MANIFEST, text.as_bytes())
    }

    /// This package, whose manifest also subscribes to `events`, which are written as they are, and
    /// whose module is [`modules::echoing`], at the level of information.
    #[must_use]
    pub fn subscribing(self, events: &[&str]) -> Self {
        let listed: Vec<String> = events.iter().map(|event| format!("\"{event}\"")).collect();
        let end = "host_interface = \"^0.3\"\n";
        self.manifest_with(end, &format!("{end}events = [{}]\n", listed.join(", ")))
            .with(PackagePath::MODULE, &modules::echoing(1))
    }

    /// This theme with `routes`, which are written as they are, in place of its own, and `module` to
    /// answer them.
    #[must_use]
    pub fn routing(self, routes: &[&str], module: &[u8]) -> Self {
        let listed: Vec<String> = routes.iter().map(|route| format!("\"{route}\"")).collect();
        let to = format!("routes = [{}]\n", listed.join(", "));
        self.manifest_with("routes = [\"GET fallback\"]\n", &to)
            .with(PackagePath::MODULE, module)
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
/// `[table]` or `[table.inner]`, whose keys follow; any other value is a boolean. For fakes of the
/// configuration files, which know no format.
#[must_use]
pub fn document(text: &str) -> Node {
    let mut top: Vec<(Key, Node)> = Vec::new();
    let mut table: Vec<&str> = Vec::new();
    for (line, text) in (1..).zip(text.lines()) {
        let at = |column| Position::new(line, column);
        if let Some(name) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            table = name.split('.').collect();
            put(&mut top, &table, at(1), None);
        } else if let Some((key, value)) = text.split_once(" = ") {
            let column = u32::try_from(key.len() + 4).unwrap_or(u32::MAX);
            let listed = value.strip_prefix('[').and_then(|v| v.strip_suffix(']'));
            let parsed = listed.map_or_else(
                || scalar(value),
                |inner| {
                    let mut next = column + 1;
                    let mut nodes = Vec::new();
                    for part in inner.split(", ").filter(|part| !part.is_empty()) {
                        nodes.push(Node {
                            position: at(next),
                            value: scalar(part),
                        });
                        next += u32::try_from(part.len() + 2).unwrap_or(u32::MAX);
                    }
                    Value::Array(nodes)
                },
            );
            put(
                &mut top,
                &table,
                at(1),
                Some(entry(key, at(1), at(column), parsed)),
            );
        }
    }
    Node {
        position: Position::new(1, 1),
        value: Value::Table(top),
    }
}

/// The value that `text` writes: a quoted string, a whole number, or `true` or `false`.
fn scalar(text: &str) -> Value {
    let quoted = text.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    quoted.map_or_else(
        || {
            text.parse()
                .map_or(Value::Boolean(text == "true"), Value::Integer)
        },
        |text| Value::String(text.to_owned()),
    )
}

/// The entry of `name` at `key_at` with `value` at `value_at`.
fn entry(name: &str, key_at: Position, value_at: Position, value: Value) -> (Key, Node) {
    (
        Key {
            name: name.to_owned(),
            position: key_at,
        },
        Node {
            position: value_at,
            value,
        },
    )
}

/// Adds `new` to the table at `path` below `entries`. Tables that are missing are made at `position`.
fn put(
    entries: &mut Vec<(Key, Node)>,
    path: &[&str],
    position: Position,
    new: Option<(Key, Node)>,
) {
    let Some((name, rest)) = path.split_first() else {
        entries.extend(new);
        return;
    };
    let found = entries.iter().position(|(key, _)| key.name == *name);
    let index = found.unwrap_or(entries.len());
    if found.is_none() {
        entries.push(entry(name, position, position, Value::Table(Vec::new())));
    }
    if let Some((_, node)) = entries.get_mut(index)
        && let Value::Table(inner) = &mut node.value
    {
        put(inner, rest, position, new);
    }
}
