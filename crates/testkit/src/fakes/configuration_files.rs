//! The in-memory fake of the `ConfigurationFiles` port.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::{
    ConfigurationFiles, Key, Links, Node, Position, Prepared, ReadError, SourceFile, Value,
    WriteError, WriteErrorKind,
};
use application::policy::Identities;
use domain::configuration::{InstanceSettings, RepositorySource, SiteConfiguration};
use domain::policy::{
    ExtensionSelector, IdentityName, POLICY_SCHEMA, PathPattern, Role, RoleName, SignerRule,
};

use crate::packages::document;

/// An operation of [`FakeConfigurationFiles`] that [`FakeConfigurationFiles::fail_on`] can make
/// fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// `prepare_directory`.
    PrepareDirectory,
    /// `create_directory`.
    CreateDirectory,
    /// `write_site_configuration`.
    WriteSiteConfiguration,
    /// `write_settings`.
    WriteSettings,
    /// `write_roles`.
    WriteRoles,
    /// `write_identities`.
    WriteIdentities,
    /// `write_signers`.
    WriteSigners,
}

/// What the fake holds at a path.
#[derive(Clone, Debug)]
enum Entry {
    Directory,
    File(Result<SourceFile, ReadError>),
    Text(String),
}

#[derive(Debug, Default)]
struct State {
    entries: BTreeMap<PathBuf, Entry>,
    links: BTreeSet<PathBuf>,
    documents: BTreeMap<String, Node>,
    flat: bool,
    failing: BTreeSet<Step>,
    refusing: BTreeSet<PathBuf>,
    calls: Vec<String>,
}

impl State {
    /// The document that `text` is, if the fake knows it.
    fn document(&self, text: &str) -> Option<Node> {
        let flat = || (self.flat && text.contains(" = ")).then(|| document(text));
        self.documents.get(text).cloned().or_else(flat)
    }
}

/// Files and directories in memory. Written configurations read back as documents that validate
/// to the same values, as the port requires.
#[derive(Debug, Default)]
pub struct FakeConfigurationFiles {
    // Interior mutability: the port writes through `&self`, and tests inspect the same fake
    // afterwards. A `Mutex` keeps the fake `Sync`.
    state: Mutex<State>,
}

impl FakeConfigurationFiles {
    /// A fake in which `directory` exists, empty.
    #[must_use]
    pub fn with_directory(self, directory: &Path) -> Self {
        self.lock()
            .entries
            .insert(directory.to_path_buf(), Entry::Directory);
        self
    }

    /// A fake in which reading `path` gives `root` as a parsed file.
    #[must_use]
    pub fn with_file(self, path: &Path, root: Node) -> Self {
        let file = SourceFile {
            path: path.to_path_buf(),
            root,
        };
        self.lock()
            .entries
            .insert(path.to_path_buf(), Entry::File(Ok(file)));
        self
    }

    /// A fake in which parsing `text` gives `root`. Any other text is a syntax error.
    #[must_use]
    pub fn with_document(self, text: &str, root: Node) -> Self {
        self.register(text, root);
        self
    }

    /// Makes parsing `text` give `root` from now on.
    pub fn register(&self, text: &str, root: Node) {
        self.lock().documents.insert(text.to_owned(), root);
    }

    /// A fake that also parses any text with a line `key = value` as [`crate::packages::document`]
    /// does, as manifests of packages are written. Every other text it does not know stays a syntax
    /// error.
    #[must_use]
    pub fn with_flat_documents(self) -> Self {
        self.lock().flat = true;
        self
    }

    /// A fake in which `path` is a file of `text`, as `read_text` gives it. Its parent
    /// directories exist.
    #[must_use]
    pub fn with_text(self, path: &Path, text: &str) -> Self {
        {
            let mut state = self.lock();
            for ancestor in path.ancestors().skip(1) {
                state
                    .entries
                    .entry(ancestor.to_path_buf())
                    .or_insert(Entry::Directory);
            }
            state
                .entries
                .insert(path.to_path_buf(), Entry::Text(text.to_owned()));
        }
        self
    }

    /// A fake in which reading `path` fails with `error`.
    #[must_use]
    pub fn with_read_error(self, path: &Path, error: ReadError) -> Self {
        self.lock()
            .entries
            .insert(path.to_path_buf(), Entry::File(Err(error)));
        self
    }

    /// A fake in which `path` is a link.
    #[must_use]
    pub fn with_link(self, path: &Path) -> Self {
        self.lock().links.insert(path.to_path_buf());
        self
    }

    /// Makes the next call of `step` fail with an input or output error.
    #[must_use]
    pub fn fail_on(self, step: Step) -> Self {
        self.lock().failing.insert(step);
        self
    }

    /// Makes the next `write_text` or `replace_text` of the file at `path` fail with an input or output
    /// error.
    #[must_use]
    pub fn fail_at(self, path: &Path) -> Self {
        self.lock().refusing.insert(path.to_path_buf());
        self
    }

    /// Every path that exists, in order.
    #[must_use]
    pub fn paths(&self) -> Vec<PathBuf> {
        self.lock().entries.keys().cloned().collect()
    }

    /// The operations called so far, such as `create_directory /site/repository`, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        self.lock().calls.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records a call of `name` on `path`.
    fn record(&self, name: &str, path: &Path) {
        self.lock().calls.push(format!("{name} {}", path.display()));
    }

    /// Records a call of `step` on `path`, and fails it if it was set to fail.
    fn call(&self, name: &str, step: Step, path: &Path) -> Result<(), WriteError> {
        self.record(name, path);
        if self.lock().failing.remove(&step) {
            Err(io_error(path))
        } else {
            Ok(())
        }
    }

    /// Records a call of `name` on `path`, and fails it if the file was set to refuse it.
    fn call_at(&self, name: &str, path: &Path) -> Result<(), WriteError> {
        self.record(name, path);
        if self.lock().refusing.remove(path) {
            Err(io_error(path))
        } else {
            Ok(())
        }
    }

    /// Writes a new document at `path` whose parent is a directory.
    fn write(&self, path: &Path, root: Node, create_parents: bool) -> Result<(), WriteError> {
        let file = SourceFile {
            path: path.to_path_buf(),
            root,
        };
        self.enter(path, Entry::File(Ok(file)), create_parents)
    }

    /// Makes `entry` a new file at `path` whose parent is a directory.
    fn enter(&self, path: &Path, entry: Entry, create_parents: bool) -> Result<(), WriteError> {
        let mut state = self.lock();
        let parent = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if state.entries.contains_key(path) {
            return Err(error(path, WriteErrorKind::AlreadyExists));
        }
        if create_parents {
            // Like `create_dir_all`: only the missing ancestors, up to the nearest one there.
            let missing: Vec<PathBuf> = parent
                .ancestors()
                .take_while(|ancestor| !state.entries.contains_key(*ancestor))
                .map(Path::to_path_buf)
                .collect();
            for ancestor in missing {
                state.entries.insert(ancestor, Entry::Directory);
            }
        } else if !matches!(state.entries.get(&parent), Some(Entry::Directory)) {
            return Err(error(path, WriteErrorKind::NotADirectory));
        }
        state.entries.insert(path.to_path_buf(), entry);
        Ok(())
    }

    /// Removes `path` and, when `tree` is set, everything below it.
    fn remove(&self, path: &Path, tree: bool) -> Result<(), WriteError> {
        let mut state = self.lock();
        if !state.entries.contains_key(path) {
            return Err(error(path, WriteErrorKind::NotADirectory));
        }
        state
            .entries
            .retain(|entry, _| entry != path && !(tree && entry.starts_with(path)));
        Ok(())
    }
}

impl ConfigurationFiles for FakeConfigurationFiles {
    fn read(&self, path: &Path, links: Links) -> Result<SourceFile, ReadError> {
        let state = self.lock();
        if links == Links::Refused && state.links.contains(path) {
            return Err(ReadError::IsLink);
        }
        let no_document = || ReadError::Unreadable {
            reason: "it is not a configuration document".to_owned(),
        };
        match state.entries.get(path) {
            Some(Entry::File(result)) => result.clone(),
            Some(Entry::Text(text)) => state
                .document(text)
                .map(|root| SourceFile {
                    path: path.to_path_buf(),
                    root,
                })
                .ok_or_else(no_document),
            Some(Entry::Directory) => Err(no_document()),
            None => Err(ReadError::NotFound),
        }
    }

    fn read_text(&self, path: &Path, links: Links) -> Result<String, ReadError> {
        let state = self.lock();
        if links == Links::Refused && state.links.contains(path) {
            return Err(ReadError::IsLink);
        }
        match state.entries.get(path) {
            Some(Entry::Text(text)) => Ok(text.clone()),
            Some(Entry::File(Err(error))) => Err(error.clone()),
            Some(_) => Err(ReadError::Unreadable {
                reason: "it is not a text file".to_owned(),
            }),
            None => Err(ReadError::NotFound),
        }
    }

    fn parse(&self, path: &Path, bytes: &[u8]) -> Result<SourceFile, ReadError> {
        self.parse_text(bytes).and_then(|text| {
            let root = self.lock().document(&text);
            root.map(|root| SourceFile {
                path: path.to_path_buf(),
                root,
            })
            .ok_or_else(|| {
                ReadError::Syntax(vec![(
                    Position::new(1, 1),
                    "not a document this fake knows".to_owned(),
                )])
            })
        })
    }

    fn parse_text(&self, bytes: &[u8]) -> Result<String, ReadError> {
        if bytes.starts_with(b"\xEF\xBB\xBF") {
            return Err(ReadError::ByteOrderMark);
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| ReadError::NotUtf8 {
            position: Position::new(1, 1),
        })
    }

    fn list(&self, directory: &Path) -> Result<Vec<PathBuf>, ReadError> {
        let state = self.lock();
        match state.entries.get(directory) {
            Some(Entry::Directory) => Ok(state
                .entries
                .keys()
                .filter(|path| path.parent() == Some(directory))
                .cloned()
                .collect()),
            Some(_) => Err(ReadError::Unreadable {
                reason: "it is not a directory".to_owned(),
            }),
            None => Err(ReadError::NotFound),
        }
    }

    fn exists(&self, path: &Path) -> bool {
        self.lock().entries.contains_key(path)
    }

    fn prepare_directory(&self, path: &Path) -> Result<Prepared, WriteError> {
        self.call("prepare_directory", Step::PrepareDirectory, path)?;
        let mut state = self.lock();
        let parent = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let has_entries = state
            .entries
            .keys()
            .any(|entry| entry != path && entry.starts_with(path));
        let parent_is_directory = matches!(state.entries.get(&parent), Some(Entry::Directory));
        match state.entries.get(path) {
            Some(Entry::Directory) if has_entries => Err(error(path, WriteErrorKind::NotEmpty)),
            Some(Entry::Directory) => Ok(Prepared::ExistedEmpty),
            None if parent_is_directory => {
                state.entries.insert(path.to_path_buf(), Entry::Directory);
                Ok(Prepared::Created)
            }
            _ => Err(error(path, WriteErrorKind::NotADirectory)),
        }
    }

    fn create_directory(&self, path: &Path) -> Result<(), WriteError> {
        self.call("create_directory", Step::CreateDirectory, path)?;
        let mut state = self.lock();
        let parent = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if state.entries.contains_key(path) {
            Err(error(path, WriteErrorKind::AlreadyExists))
        } else if matches!(state.entries.get(&parent), Some(Entry::Directory)) {
            state.entries.insert(path.to_path_buf(), Entry::Directory);
            Ok(())
        } else {
            Err(error(path, WriteErrorKind::NotADirectory))
        }
    }

    fn write_site_configuration(
        &self,
        path: &Path,
        site: &SiteConfiguration,
    ) -> Result<(), WriteError> {
        self.call(
            "write_site_configuration",
            Step::WriteSiteConfiguration,
            path,
        )?;
        self.write(path, site_document(site), false)
    }

    fn write_settings(&self, path: &Path, settings: &InstanceSettings) -> Result<(), WriteError> {
        self.call("write_settings", Step::WriteSettings, path)?;
        self.write(path, settings_document(settings), true)
    }

    fn write_roles(&self, path: &Path, roles: &[Role]) -> Result<(), WriteError> {
        self.call("write_roles", Step::WriteRoles, path)?;
        self.write(path, roles_document(roles), true)
    }

    fn write_identities(&self, path: &Path, identities: &Identities) -> Result<(), WriteError> {
        self.call("write_identities", Step::WriteIdentities, path)?;
        self.write(path, identities_document(identities), true)
    }

    fn write_signers(&self, path: &Path, rules: &[SignerRule]) -> Result<(), WriteError> {
        self.call("write_signers", Step::WriteSigners, path)?;
        self.write(path, signers_document(rules), true)
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        self.call_at("write_text", path)?;
        self.enter(path, Entry::Text(text.to_owned()), true)
    }

    fn replace_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        self.call_at("replace_text", path)?;
        self.remove(path, false)?;
        self.enter(path, Entry::Text(text.to_owned()), false)
    }

    fn remove_file(&self, path: &Path) -> Result<(), WriteError> {
        self.record("remove_file", path);
        self.remove(path, false)
    }

    fn remove_directory(&self, path: &Path) -> Result<(), WriteError> {
        self.record("remove_directory", path);
        self.remove(path, true)
    }
}

fn error(path: &Path, kind: WriteErrorKind) -> WriteError {
    WriteError {
        path: path.to_path_buf(),
        kind,
    }
}

fn io_error(path: &Path) -> WriteError {
    error(
        path,
        WriteErrorKind::Io {
            reason: "injected failure".to_owned(),
        },
    )
}

/// A node at line 1, column 1.
fn node(value: Value) -> Node {
    Node {
        position: Position::new(1, 1),
        value,
    }
}

/// A table of `entries`.
fn table(entries: Vec<(&str, Value)>) -> Value {
    Value::Table(
        entries
            .into_iter()
            .map(|(name, value)| {
                (
                    Key {
                        name: name.to_owned(),
                        position: Position::new(1, 1),
                    },
                    node(value),
                )
            })
            .collect(),
    )
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// The document a written site configuration reads back as.
#[must_use]
pub fn site_document(site: &SiteConfiguration) -> Node {
    let mut fields = vec![("title", text(site.title().as_str()))];
    fields.extend(
        site.description()
            .map(|description| ("description", text(description.as_str()))),
    );
    fields.push(("base_address", text(site.base_address().as_str())));
    fields.push(("time_zone", text(site.time_zone().as_str())));
    let environments = site
        .environments()
        .iter()
        .map(|(name, branch)| (name.as_str(), text(branch.as_str())))
        .collect();
    node(table(vec![
        ("schema", Value::Integer(i64::from(site.schema()))),
        ("site", table(fields)),
        ("environments", table(environments)),
    ]))
}

/// The document written local instance settings read back as.
#[must_use]
pub fn settings_document(settings: &InstanceSettings) -> Node {
    let directory = settings
        .site_directory()
        .path()
        .to_string_lossy()
        .into_owned();
    let mut fields = vec![
        ("schema", Value::Integer(1)),
        ("site_directory", Value::String(directory)),
    ];
    fields.extend(settings.repository().map(|source| {
        let value = match source {
            RepositorySource::Local(path) => path.to_string_lossy().into_owned(),
            RepositorySource::Remote(address) => address.as_str().to_owned(),
        };
        ("repository", Value::String(value))
    }));
    fields.extend(
        settings
            .trusted_commit()
            .map(|commit| ("trusted_commit", Value::String(commit.to_string()))),
    );
    let server = settings.server();
    let listen = text(&server.listen.to_string());
    let environment = server.environment.as_ref();
    let environment = environment.map(|name| ("environment", text(name.as_str())));
    let server = [("listen", listen)].into_iter().chain(environment);
    fields.push(("server", table(server.collect())));
    node(table(fields))
}

/// An array of text values.
fn texts<'a>(values: impl Iterator<Item = &'a str>) -> Value {
    Value::Array(values.map(|v| node(text(v))).collect())
}

/// The document written roles read back as.
#[must_use]
pub fn roles_document(roles: &[Role]) -> Node {
    let roles = roles
        .iter()
        .map(|role| {
            let mut fields = Vec::new();
            fields.extend(
                role.description()
                    .map(|d| ("description", text(d.as_str()))),
            );
            fields.push((
                "includes",
                texts(role.includes().iter().map(RoleName::as_str)),
            ));
            let grants = role
                .grants()
                .map(|grant| {
                    let condition = grant.condition();
                    node(table(vec![
                        ("action", text(grant.action().as_str())),
                        ("own", Value::Boolean(condition.own)),
                        ("kinds", texts(condition.kinds.iter().map(|k| k.as_str()))),
                        (
                            "statuses",
                            texts(condition.statuses.iter().map(|s| s.as_str())),
                        ),
                    ]))
                })
                .collect();
            fields.push(("grants", Value::Array(grants)));
            (role.name().as_str(), table(fields))
        })
        .collect();
    node(table(vec![
        ("schema", Value::Integer(i64::from(POLICY_SCHEMA))),
        ("kind", text("roles")),
        ("roles", table(roles)),
    ]))
}

/// The document written identities read back as.
#[must_use]
pub fn identities_document(identities: &Identities) -> Node {
    let admins = identities
        .admins
        .iter()
        .map(|admin| {
            (
                admin.name().as_str(),
                table(vec![
                    ("name", text(admin.display().as_str())),
                    ("roles", texts(admin.roles().iter().map(RoleName::as_str))),
                    ("disabled", Value::Boolean(admin.disabled())),
                    (
                        "keys",
                        Value::Array(
                            admin
                                .keys()
                                .iter()
                                .map(|key| node(Value::String(key.to_string())))
                                .collect(),
                        ),
                    ),
                ]),
            )
        })
        .collect();
    let systems = identities
        .systems
        .iter()
        .map(|(system, roles)| {
            (
                system.as_str(),
                table(vec![("roles", texts(roles.iter().map(RoleName::as_str)))]),
            )
        })
        .collect();
    let names: Vec<(String, Value)> = identities
        .extensions
        .iter()
        .map(|(selector, roles)| {
            let name = match selector {
                ExtensionSelector::All => "*".to_owned(),
                ExtensionSelector::One(id) => id.to_string(),
            };
            (
                name,
                table(vec![("roles", texts(roles.iter().map(RoleName::as_str)))]),
            )
        })
        .collect();
    let extensions = names
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    node(table(vec![
        ("schema", Value::Integer(i64::from(POLICY_SCHEMA))),
        ("kind", text("identities")),
        ("admins", table(admins)),
        ("systems", table(systems)),
        ("extensions", table(extensions)),
    ]))
}

/// The document written signer rules read back as.
#[must_use]
pub fn signers_document(rules: &[SignerRule]) -> Node {
    let rules = rules
        .iter()
        .map(|rule| {
            node(table(vec![
                ("paths", texts(rule.paths().iter().map(PathPattern::as_str))),
                ("roles", texts(rule.roles().iter().map(RoleName::as_str))),
                (
                    "admins",
                    texts(rule.admins().iter().map(IdentityName::as_str)),
                ),
            ]))
        })
        .collect();
    node(table(vec![
        ("schema", Value::Integer(i64::from(POLICY_SCHEMA))),
        ("kind", text("signers")),
        ("rules", Value::Array(rules)),
    ]))
}
