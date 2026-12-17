//! The in-memory fake of the `ConfigurationFiles` port.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::{
    ConfigurationFiles, Key, Links, Node, Position, Prepared, ReadError, SourceFile, Value,
    WriteError, WriteErrorKind,
};
use domain::configuration::{InstanceSettings, RepositorySource, SiteConfiguration};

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
}

/// What the fake holds at a path.
#[derive(Clone, Debug)]
enum Entry {
    Directory,
    File(Result<SourceFile, ReadError>),
}

#[derive(Debug, Default)]
struct State {
    entries: BTreeMap<PathBuf, Entry>,
    links: BTreeSet<PathBuf>,
    failing: BTreeSet<Step>,
    calls: Vec<String>,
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

    /// Writes a new file at `path` whose parent is a directory.
    fn write(&self, path: &Path, root: Node, create_parents: bool) -> Result<(), WriteError> {
        let mut state = self.lock();
        let parent = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if state.entries.contains_key(path) {
            return Err(error(path, WriteErrorKind::AlreadyExists));
        }
        if create_parents {
            for ancestor in parent.ancestors() {
                state
                    .entries
                    .entry(ancestor.to_path_buf())
                    .or_insert(Entry::Directory);
            }
        } else if !matches!(state.entries.get(&parent), Some(Entry::Directory)) {
            return Err(error(path, WriteErrorKind::NotADirectory));
        }
        let file = SourceFile {
            path: path.to_path_buf(),
            root,
        };
        state
            .entries
            .insert(path.to_path_buf(), Entry::File(Ok(file)));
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
        match state.entries.get(path) {
            Some(Entry::File(result)) => result.clone(),
            Some(Entry::Directory) => Err(ReadError::Unreadable {
                reason: "it is a directory".to_owned(),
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
    node(table(fields))
}
