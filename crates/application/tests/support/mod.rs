//! Building parsed files by hand: each entry is written on its own line, its key at column 1 and
//! its value after ` = `.

#![expect(
    dead_code,
    reason = "each test file uses only part of the support module"
)]

use std::path::{Path, PathBuf};

use application::configuration::{Key, Node, Position, SourceFile, Value};

/// One `name = value` entry on `line`.
pub fn entry(line: u32, name: &str, value: Value) -> (Key, Node) {
    let column = name.chars().map(|_| 1).sum::<u32>() + 4;
    (
        Key {
            name: name.to_owned(),
            position: Position::new(line, 1),
        },
        Node {
            position: Position::new(line, column),
            value,
        },
    )
}

pub fn table(entries: Vec<(Key, Node)>) -> Value {
    Value::Table(entries)
}

pub fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

pub fn file(path: &str, entries: Vec<(Key, Node)>) -> SourceFile {
    SourceFile {
        path: PathBuf::from(path),
        root: Node {
            position: Position::new(1, 1),
            value: Value::Table(entries),
        },
    }
}

pub const SITE: &str = "/site/repository/site.toml";
pub const SETTINGS: &str = "/home/me/instance.toml";

/// The entries of the valid site configuration's `site` table.
pub fn site_table() -> Vec<(Key, Node)> {
    vec![
        entry(3, "title", text("Example")),
        entry(4, "base_address", text("https://example.com/")),
        entry(5, "time_zone", text("Europe/London")),
    ]
}

/// Replaces the entry named `name` in `entries` with `new`.
pub fn replace(entries: &mut [(Key, Node)], name: &str, new: (Key, Node)) {
    if let Some(slot) = entries.iter_mut().find(|(key, _)| key.name == name) {
        *slot = new;
    }
}

/// The top-level entries of a valid site configuration file.
pub fn site_entries() -> Vec<(Key, Node)> {
    vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site", table(site_table())),
        entry(
            6,
            "environments",
            table(vec![
                entry(7, "production", text("main")),
                entry(8, "staging", text("staging")),
            ]),
        ),
    ]
}

pub fn site_file() -> SourceFile {
    file(SITE, site_entries())
}

pub fn settings_file() -> SourceFile {
    file(
        SETTINGS,
        vec![
            entry(1, "schema", Value::Integer(1)),
            entry(2, "site_directory", text("/site")),
        ],
    )
}

pub fn path(value: &str) -> &Path {
    Path::new(value)
}
