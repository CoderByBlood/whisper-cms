//! Building parsed files by hand: each entry is written on its own line, its key at column 1 and
//! its value after ` = `.

#![expect(
    dead_code,
    reason = "each test file uses only part of the support module"
)]

pub mod packages;
pub mod settings;
pub mod telling;

use std::path::{Component, Path, PathBuf};

use application::configuration::{Key, Node, Position, SourceFile, Value};

/// Whether something is still wanted: the first `times` times that it is asked.
pub fn wanted(times: u32) -> impl Fn() -> bool {
    let left = std::cell::Cell::new(times);
    move || left.replace(left.get().saturating_sub(1)) > 0
}

/// `path`, which starts with `/`, made absolute on the host. On Windows an absolute path also
/// needs a drive, which is taken from the temporary directory; elsewhere there is none.
pub fn abs(path: &str) -> &'static str {
    let temporary = std::env::temp_dir();
    let drive = temporary
        .components()
        .next()
        .and_then(|first| match first {
            Component::Prefix(prefix) => prefix.as_os_str().to_str(),
            _ => None,
        })
        .unwrap_or_default();
    Box::leak(format!("{drive}{path}").into_boxed_str())
}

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

/// The site configuration file the tests use.
pub fn site() -> &'static str {
    abs("/site/repository/site.toml")
}
/// The settings file the tests use.
pub fn settings() -> &'static str {
    abs("/home/me/instance.toml")
}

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
    file(site(), site_entries())
}

pub fn settings_file() -> SourceFile {
    file(
        settings(),
        vec![
            entry(1, "schema", Value::Integer(1)),
            entry(2, "site_directory", text(abs("/site"))),
        ],
    )
}

pub fn path(value: &str) -> &Path {
    Path::new(value)
}

/// The default roles with the starter identities of `admin:ana` ("Ana Lima"), a disabled
/// `admin:old`, and `admin:bo` holding `author`.
pub fn policy_set() -> Result<domain::policy::PolicySet, String> {
    use application::policy::{Identities, default_roles, default_signers};
    use domain::policy::{AdminIdentity, DisplayName, IdentityName, PolicySet, RoleName};
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let mut identities = Identities::starter(
        IdentityName::new("ana").map_err(text)?,
        DisplayName::new("Ana Lima").map_err(text)?,
        Vec::new(),
    );
    for (name, display, disabled) in [("old", "Old Timer", true), ("bo", "Bo Brown", false)] {
        identities.admins.push(AdminIdentity::new(
            IdentityName::new(name).map_err(text)?,
            DisplayName::new(display).map_err(text)?,
            [RoleName::new(if disabled { "administrator" } else { "author" }).map_err(text)?]
                .into(),
            disabled,
        ));
    }
    PolicySet::new(
        default_roles(),
        identities.admins,
        identities.systems,
        identities.extensions,
        default_signers(),
    )
    .map_err(|e| format!("{e:?}"))
}

/// The policy directory of the repository the tests use.
pub fn policy_directory() -> PathBuf {
    PathBuf::from(abs("/site/repository/policy"))
}

/// A fake holding `set` as `policy/roles.toml`, `policy/identities.toml`, and
/// `policy/signers.toml`.
pub fn policy_files(set: &domain::policy::PolicySet) -> testkit::fakes::FakeConfigurationFiles {
    let roles: Vec<_> = set.roles().cloned().collect();
    let identities = application::policy::Identities::of(set);
    testkit::fakes::FakeConfigurationFiles::default()
        .with_directory(&policy_directory())
        .with_file(
            &policy_directory().join("roles.toml"),
            testkit::fakes::roles_document(&roles),
        )
        .with_file(
            &policy_directory().join("identities.toml"),
            testkit::fakes::identities_document(&identities),
        )
        .with_file(
            &policy_directory().join("signers.toml"),
            testkit::fakes::signers_document(set.signer_rules()),
        )
}
