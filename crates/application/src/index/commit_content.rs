//! The content files of one commit, read from its Git tree (specs/010-content-index research R6).

use std::path::{Component, Path, PathBuf};

use domain::repository::{CommitId, EntryKind as TreeKind, RepositoryPath};

use crate::configuration::ReadError;
use crate::content::{ContentEntry, ContentFiles, EntryKind};
use crate::repository::{Beginning, SiteRepository, TreeReadError};

/// [`ContentFiles`] over the tree of one commit of a repository: paths are relative to the top of
/// the repository, so the content folder is `content`. Files, executable or not, are files;
/// links are links and are never followed; submodules are other entries.
#[derive(Debug)]
pub struct CommitContent<'a, R> {
    pub(super) repository: &'a R,
    pub(super) commit: CommitId,
}

impl<'a, R: SiteRepository> CommitContent<'a, R> {
    /// The content of `commit` in `repository`.
    #[must_use]
    pub const fn new(repository: &'a R, commit: CommitId) -> Self {
        Self { repository, commit }
    }
}

/// The repository path of `path`, made of its plain components; `None` for a path that names
/// something outside the tree, such as one with `..` or a root.
fn tree_path(path: &Path) -> Option<RepositoryPath> {
    path.components()
        .try_fold(RepositoryPath::root(), |tree, part| match part {
            Component::Normal(name) => name.to_str().and_then(|name| tree.join(name).ok()),
            Component::CurDir => Some(tree),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => None,
        })
}

/// What the error of a tree read means to the content check.
fn read_error(error: TreeReadError) -> ReadError {
    match error {
        TreeReadError::NotFound => ReadError::NotFound,
        TreeReadError::NotAFile(TreeKind::Link) | TreeReadError::NotADirectory(TreeKind::Link) => {
            ReadError::IsLink
        }
        other => ReadError::Unreadable {
            reason: other.to_string(),
        },
    }
}

impl<R: SiteRepository> CommitContent<'_, R> {
    /// The entries below `root`, as [`ContentFiles::entries`] gives them, and whether these are all:
    /// it stops after `most` entries and after `most` folders, `root` not counted. `note` is told of
    /// each error of the repository.
    pub(crate) fn some_entries(
        &self,
        root: &Path,
        most: usize,
        note: impl Fn(&TreeReadError),
    ) -> Result<(Vec<ContentEntry>, bool), ReadError> {
        let top = tree_path(root).ok_or(ReadError::NotFound)?;
        let mut found = Vec::new();
        let mut next = vec![(top, PathBuf::new())];
        let mut folders = 0;
        let mut first = true;
        while let Some((folder, relative)) = next.pop().filter(|_| found.len().max(folders) <= most)
        {
            let listed = self
                .repository
                .list(&self.commit, &folder)
                .inspect_err(&note);
            let children = match listed {
                Ok(children) => children,
                Err(error) if first => return Err(read_error(error)),
                Err(error) => {
                    found.push(ContentEntry {
                        path: relative,
                        kind: EntryKind::Unreadable(error.to_string()),
                    });
                    continue;
                }
            };
            first = false;
            for child in children {
                let path = relative.join(&child.name);
                let kind = match child.kind {
                    TreeKind::Directory => {
                        folders += 1;
                        // A name the tree holds is always one valid component.
                        next.extend(folder.join(&child.name).ok().map(|inner| (inner, path)));
                        continue;
                    }
                    TreeKind::File | TreeKind::ExecutableFile => EntryKind::File,
                    TreeKind::Link => EntryKind::Link,
                    TreeKind::Submodule => EntryKind::Other,
                };
                found.push(ContentEntry { path, kind });
            }
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let all = found.len().max(folders) <= most;
        found.truncate(most);
        Ok((found, all))
    }
}

impl<R: SiteRepository> CommitContent<'_, R> {
    /// The file at `path`, as [`ContentFiles::read`] gives it. `note` is told of an error of the
    /// repository.
    pub(crate) fn read_noting(
        &self,
        path: &Path,
        limit: u64,
        note: impl Fn(&TreeReadError),
    ) -> Result<Vec<u8>, ReadError> {
        let path = tree_path(path).ok_or(ReadError::NotFound)?;
        self.repository
            .read(&self.commit, &path, limit)
            .inspect_err(note)
            .map_err(|error| match error {
                TreeReadError::TooLarge { .. } => ReadError::TooLarge { limit },
                other => read_error(other),
            })
    }
}

impl<R: SiteRepository> ContentFiles for CommitContent<'_, R> {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        self.some_entries(root, usize::MAX, |_| ())
            .map(|(found, _)| found)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.read_noting(path, limit, |_| ())
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        let path = tree_path(path).ok_or(ReadError::NotFound);
        path.and_then(|path| {
            let beginning = self.repository.beginning(&self.commit, &path, most);
            beginning.map_err(read_error)
        })
    }
}
