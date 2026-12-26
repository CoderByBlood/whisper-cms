//! Extension packages for tests: built and signed in memory, and written to disk
//! (specs/020-extension-packages).

pub mod modules;
pub mod services;
pub mod settings;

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

    /// A theme whose parent is `parent`, of the versions `versions`, without any file but its manifest, not
    /// sealed.
    #[must_use]
    pub fn child(id: &str, version: &str, (parent, versions): (&str, &str)) -> Self {
        let text = manifest(id, version, "theme").replace("\"^0.3\"", "\"^0.3.10\"");
        Self {
            files: BTreeMap::new(),
        }
        .with(PackagePath::MANIFEST, text.as_bytes())
        .stating(&format!(
            "[parent]\nid = \"{parent}\"\nversion = \"{versions}\"\n"
        ))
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

    /// This package, whose manifest also has the tables `toml` at its end.
    #[must_use]
    pub fn stating(self, toml: &str) -> Self {
        let text = format!("{}\n{toml}", self.text(PackagePath::MANIFEST));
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

/// Parses `text` as [`manifest`] writes it, a value a line: `key = "text"`, or a line `[table]`,
/// `[table."inner"]`, or `[[entries]]`, whose keys follow. A value is a text, a
/// number, `true` or `false`, a date and time, or a list or a table, as in `{ key = 1 }`, of such. A text can
/// also have several lines, after a line that ends with `'''` and up to the next `'''`. For
/// fakes of the configuration files, which know no format.
#[must_use]
pub fn document(text: &str) -> Node {
    let mut top: Vec<(Key, Node)> = Vec::new();
    let mut table: Vec<&str> = Vec::new();
    let mut lines = (1..).zip(text.lines());
    while let Some((line, text)) = lines.next() {
        let at = |column| Position::new(line, column);
        let named = |begin, end| text.strip_prefix(begin).and_then(|t| t.strip_suffix(end));
        if let Some(name) = named("[[", "]]") {
            table = parts(name);
            put(&mut top, &table, at(1), New::Entry);
        } else if let Some(name) = named("[", "]") {
            table = parts(name);
            put(&mut top, &table, at(1), New::Table);
        } else if let Some((key, value)) = text.split_once(" = ") {
            let column = columns(key) + 4;
            let value = if value == "'''" {
                Node {
                    position: at(column),
                    value: Value::String(several(lines.by_ref().map(|(_, text)| text))),
                }
            } else {
                value_at(value, line, column)
            };
            let new = entry(key.trim_matches('"'), at(1), value);
            put(&mut top, &table, at(1), New::Value(new));
        }
    }
    Node {
        position: Position::new(1, 1),
        value: Value::Table(top),
    }
}

/// The text of `lines` up to the one that ends with `'''`, which it takes.
fn several<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for line in lines {
        if let Some(last) = line.strip_suffix("'''") {
            text.push_str(last);
            break;
        }
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// How many columns `text` takes.
fn columns(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

/// The value that `text` writes at `column` of `line`.
fn value_at(text: &str, line: u32, column: u32) -> Node {
    let within = |begin, end| text.strip_prefix(begin).and_then(|v| v.strip_suffix(end));
    let value = if let Some(inner) = within('[', ']') {
        let nodes = listed(inner, column + 1);
        Value::Array(nodes.map(|(at, part)| value_at(part, line, at)).collect())
    } else if let Some(inner) = within('{', '}') {
        let entries = listed(inner.trim(), column + 2).filter_map(|(at, part)| {
            part.split_once(" = ").map(|(key, value)| {
                let value = value_at(value, line, at + columns(key) + 3);
                entry(key, Position::new(line, at), value)
            })
        });
        Value::Table(entries.collect())
    } else {
        scalar(text)
    };
    Node {
        position: Position::new(line, column),
        value,
    }
}

/// The parts of the name of a table, which are joined by `.`, and in quotes if they have one.
fn parts(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for (at, text) in name.split('"').enumerate() {
        if at % 2 == 1 {
            parts.push(text);
        } else {
            parts.extend(text.split('.').filter(|part| !part.is_empty()));
        }
    }
    parts
}

/// The parts of `inner`, which are separated by `, ` outside of lists, tables, and texts, each with its
/// column; the first is at `first`.
fn listed(inner: &str, first: u32) -> impl Iterator<Item = (u32, &str)> {
    let mut parts = Vec::new();
    let (mut begin, mut depth, mut quoted) = (0, 0_i32, false);
    for (at, character) in inner.char_indices() {
        match character {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => depth += 1,
            ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push((begin, inner.get(begin..at).unwrap_or_default()));
                begin = at + 2;
            }
            _ => {}
        }
    }
    parts.push((begin, inner.get(begin..).unwrap_or_default()));
    let filled = parts.into_iter().filter(|(_, part)| !part.is_empty());
    filled.map(move |(at, part)| (first + columns(inner.get(..at).unwrap_or_default()), part))
}

/// The value that `text` writes: a quoted string, a number, a date and time, or `true` or `false`.
fn scalar(text: &str) -> Value {
    let quoted = text.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    let date = |text: &str| text.as_bytes().get(4) == Some(&b'-') && !text.starts_with('-');
    match quoted {
        Some(text) => Value::String(text.replace("\\\"", "\"").replace("\\\\", "\\")),
        None if date(text) => Value::DateTime(text.to_owned()),
        None => text
            .parse()
            .map(Value::Integer)
            .or_else(|_| text.parse().map(Value::Float))
            .unwrap_or(Value::Boolean(text == "true")),
    }
}

/// The entry of `name` at `key_at` with `value`.
fn entry(name: &str, key_at: Position, value: Node) -> (Key, Node) {
    (
        Key {
            name: name.to_owned(),
            position: key_at,
        },
        value,
    )
}

/// What a line adds.
enum New {
    /// A table, if it is not there.
    Table,
    /// One more table of a list.
    Entry,
    /// A value of the table.
    Value((Key, Node)),
}

/// Adds `new` to the table at `path` below `entries`, where a list means its last table. Tables that are
/// missing are made at `position`.
fn put(entries: &mut Vec<(Key, Node)>, path: &[&str], position: Position, new: New) {
    let Some((name, rest)) = path.split_first() else {
        if let New::Value(new) = new {
            entries.push(new);
        }
        return;
    };
    let node = |value| Node { position, value };
    let found = entries.iter().position(|(key, _)| key.name == *name);
    let index = found.unwrap_or(entries.len());
    let is_entry = rest.is_empty() && matches!(new, New::Entry);
    if found.is_none() {
        let empty = if is_entry {
            Value::Array(Vec::new())
        } else {
            Value::Table(Vec::new())
        };
        entries.push(entry(name, position, node(empty)));
    }
    match entries.get_mut(index).map(|(_, node)| &mut node.value) {
        Some(Value::Array(items)) if is_entry => items.push(node(Value::Table(Vec::new()))),
        Some(Value::Table(inner)) => put(inner, rest, position, new),
        Some(Value::Array(items)) => {
            if let Some(Value::Table(inner)) = items.last_mut().map(|item| &mut item.value) {
                put(inner, rest, position, new);
            }
        }
        _ => {}
    }
}
