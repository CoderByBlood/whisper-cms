//! Whether the files in `media/` that content names are there (specs/037-media-references research R4).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use domain::composed::composed;
use domain::media::MEDIA_DIRECTORY;

use super::{ContentFiles, EntryKind};
use crate::configuration::ReadError;
use crate::configuration::walk::suggestion;
use crate::repository::Beginning;

/// For how many names of one check a similar one is looked for in a folder, so that a site of wrong names cannot
/// make the check slow.
const SUGGESTIONS: usize = 100;

/// The files in `media/`, by their paths from the top of the repository, with composed accents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaFiles {
    /// Those that visitors get.
    served: BTreeSet<String>,
    /// Of those, the ones whose names are stored in another way, each with its path as it is stored.
    stored: BTreeMap<String, String>,
    /// Those that they do not: links, what is no file, and what has a part that starts with `.`.
    hidden: BTreeSet<String>,
    /// Why the folder could not be read, so that it seems to have none.
    failure: Option<ReadError>,
}

/// What is wrong with the name of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wrong {
    /// A file is there, and visitors do not get it.
    Hidden,
    /// Only this one is there, which differs in capitals.
    Capitals(String),
    /// There is none, and perhaps this one was meant.
    Missing(Option<String>),
}

impl MediaFiles {
    /// The files in `media/` of the repository at `top`: none if the folder is missing or cannot be read.
    fn list(files: &impl ContentFiles, top: &Path) -> Self {
        let mut stored_otherwise = BTreeMap::new();
        // Collected before they are put in order, which is quicker than one at a time.
        let (mut all_served, mut hidden) = (Vec::new(), Vec::new());
        let entries = files.entries(&top.join(MEDIA_DIRECTORY));
        let failure = { entries.as_ref().err() }.filter(|error| **error != ReadError::NotFound);
        let failure = failure.cloned();
        let entries = entries.unwrap_or_default();
        let entries = entries.into_iter();
        // One whose name is no text can be named nowhere.
        for entry in entries.filter(|entry| entry.path.to_str().is_some()) {
            let mut stored = MEDIA_DIRECTORY.to_owned();
            let mut served = entry.kind == EntryKind::File;
            for part in entry.path.iter().filter_map(OsStr::to_str) {
                served = served && !part.starts_with('.');
                stored.push('/');
                stored.push_str(part);
            }
            let path = composed(&stored);
            if served && path != stored {
                stored_otherwise.insert(path.clone(), stored);
            }
            if served {
                all_served.push(path);
            } else {
                hidden.push(path);
            }
        }
        Self {
            served: all_served.into_iter().collect(),
            stored: stored_otherwise,
            hidden: hidden.into_iter().collect(),
            failure,
        }
    }

    /// Why the folder could not be read, if so.
    pub(crate) const fn failure(&self) -> Option<&ReadError> {
        self.failure.as_ref()
    }

    /// Whether visitors get the file `path`.
    pub(crate) fn has(&self, path: &str) -> bool {
        self.served.contains(path)
    }

    /// The file `path` as it is stored, if visitors get it.
    fn stored<'a>(&'a self, path: &'a str) -> Option<&'a str> {
        let stored = || self.stored.get(path).map_or(path, String::as_str);
        self.has(path).then(stored)
    }
}

/// The folder `media/` of a site, which is listed when the first of its files is asked for, and never read.
pub(crate) struct MediaFolder<'a, F> {
    files: &'a F,
    top: &'a Path,
    listed: OnceCell<Arc<MediaFiles>>,
}

impl<'a, F: ContentFiles> MediaFolder<'a, F> {
    /// The folder of the repository at `top`, with what it has if that is `known`.
    pub(crate) fn new(files: &'a F, top: &'a Path, known: Option<Arc<MediaFiles>>) -> Self {
        let listed = known.map_or_else(OnceCell::new, OnceCell::from);
        Self { files, top, listed }
    }

    /// What it has.
    pub(crate) fn files(&self) -> &MediaFiles {
        self.listed
            .get_or_init(|| Arc::new(MediaFiles::list(self.files, self.top)))
    }

    /// Where the file `path` is, if visitors get it.
    pub(crate) fn place(&self, path: &str) -> Option<PathBuf> {
        let stored = self.files().stored(path);
        stored.map(|stored| {
            stored
                .split('/')
                .fold(self.top.to_owned(), |to, part| to.join(part))
        })
    }

    /// The first bytes of `file`, at most `most`, as [`ContentFiles::beginning`] gives them.
    pub(crate) fn beginning(&self, file: &Path, most: usize) -> Result<Beginning, ReadError> {
        self.files.beginning(file, most)
    }

    /// What it has, if that was asked for.
    pub(crate) fn known(self) -> Option<Arc<MediaFiles>> {
        self.listed.into_inner()
    }
}

/// Finds what is wrong with names, and which were meant.
pub(crate) struct Finder<'a> {
    files: &'a MediaFiles,
    /// The first file with each path, in small letters.
    paths: BTreeMap<String, &'a str>,
    /// The first file with each name, in small letters.
    names: BTreeMap<String, &'a str>,
    /// For how many names a similar one can still be looked for.
    left: usize,
}

/// The folder and the name of `path`.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

impl<'a> Finder<'a> {
    /// Finds names among `files`.
    pub(crate) fn new(files: &'a MediaFiles) -> Self {
        let mut paths = BTreeMap::new();
        let mut names = BTreeMap::new();
        for path in &files.served {
            let small = path.to_lowercase();
            names
                .entry(split(&small).1.to_owned())
                .or_insert(path.as_str());
            paths.entry(small).or_insert(path.as_str());
        }
        Self {
            files,
            paths,
            names,
            left: SUGGESTIONS,
        }
    }

    /// What is wrong with `path`, which visitors do not get.
    pub(crate) fn wrong(&mut self, path: &str) -> Wrong {
        if self.files.hidden.contains(path) {
            return Wrong::Hidden;
        }
        let small = path.to_lowercase();
        if let Some(found) = self.paths.get(&small) {
            return Wrong::Capitals((*found).to_owned());
        }
        let (folder, name) = split(&small);
        // `media/media/…` is written by those who take a name from the top of the repository.
        let doubled = small
            .strip_prefix("media/")
            .and_then(|below| self.paths.get(below));
        let near = doubled.or_else(|| self.names.get(name)).copied();
        let near = near.or_else(|| {
            self.left = self.left.checked_sub(1)?;
            let start = format!("{folder}/");
            let beside = { self.paths.range(start.clone()..) }
                .take_while(|(path, _)| path.starts_with(&start))
                .filter(|(path, _)| split(path).0 == folder);
            let beside: BTreeMap<_, _> = beside
                .map(|(path, found)| (split(path).1, *found))
                .collect();
            let near = suggestion(name, beside.keys().copied())?;
            beside.get(near).copied()
        });
        Wrong::Missing(near.map(str::to_owned))
    }
}
