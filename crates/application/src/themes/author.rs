//! What the author of a child theme can override of its parent, and the files to start from
//! (specs/033-child-themes FR-030, contracts/whisper-cli.md).

use std::collections::BTreeMap;
use std::iter;

use domain::extension::{FileRole, PackageLimits, PackagePath};

use super::{Parts, ResolvedTheme};
use crate::configuration::Invalid;
use crate::configuration::load::read_problems;
use crate::extensions::{PackageFiles, at, first_problem};

/// Whose a part of a child theme is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// The parent's.
    Inherited,
    /// The child's, in place of the parent's.
    Overridden,
    /// The child's, and the parent has none of that name.
    Added,
}

impl Share {
    /// The word that reports have.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inherited => "inherited",
            Self::Overridden => "overridden",
            Self::Added => "added",
        }
    }
}

/// A part that a site is shown with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// What it is: `template`, `asset`, or `setting`.
    pub kind: &'static str,
    /// The path of the file, or the name of the setting.
    pub name: String,
    /// Whose it is.
    pub share: Share,
}

/// Every template, asset, and setting of `theme`, whose parent is `parent`: the files in the order of their
/// paths, and then the settings as they are declared.
#[must_use]
pub fn listed<T>(theme: &ResolvedTheme<T>, parent: &Parts) -> Vec<Part> {
    let all = |share| move |path| (path, share);
    let mut files: BTreeMap<&PackagePath, Share> = BTreeMap::new();
    files.extend(parent.presentation().map(all(Share::Inherited)));
    files.extend(theme.overrides.iter().map(all(Share::Overridden)));
    files.extend(theme.adds.iter().map(all(Share::Added)));
    let files = files.into_iter().map(|(path, share)| Part {
        kind: if path.role() == Some(FileRole::Template) {
            "template"
        } else {
            "asset"
        },
        name: path.to_string(),
        share,
    });
    let theirs = parent.manifest.settings.names();
    let settings = theme.settings.all().iter().map(|setting| Part {
        kind: "setting",
        name: setting.name().to_string(),
        share: if !theirs.contains(&setting.name().as_str()) {
            Share::Added
        } else if theme.defaults.has(setting.name()) {
            Share::Overridden
        } else {
            Share::Inherited
        },
    });
    files.chain(settings).collect()
}

/// Why no file of a parent was taken.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TakeError {
    /// The parent has no such template or asset.
    #[error("the parent has no template or asset `{file}`{}", hint(closest.as_ref()))]
    NotInParent {
        /// What was asked for.
        file: String,
        /// The file of the parent whose path is most like it.
        closest: Option<PackagePath>,
    },
    /// A file of the parent cannot be read.
    #[error("a file of the parent cannot be read any more")]
    Unread(Invalid),
}

impl TakeError {
    /// The name of this for reports.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        match self {
            Self::NotInParent { .. } => "not-in-parent",
            Self::Unread(problems) => {
                first_problem(problems).map_or("unreadable", |one| one.code.as_str())
            }
        }
    }

    /// The problems of the file that cannot be read.
    #[must_use]
    pub fn into_problems(self) -> Option<Invalid> {
        match self {
            Self::NotInParent { .. } => None,
            Self::Unread(problems) => Some(problems),
        }
    }
}

/// What to say of the file that may be meant.
fn hint(closest: Option<&PackagePath>) -> String {
    closest.map_or_else(String::new, |path| format!("; the closest is `{path}`"))
}

/// The templates and assets of `parent` whose paths are `wanted`, each once, as they are.
///
/// # Errors
///
/// [`TakeError`] for the first that cannot be had: then none is given.
pub fn taken(
    files: &impl PackageFiles,
    parent: &Parts,
    wanted: &[String],
) -> Result<BTreeMap<PackagePath, Vec<u8>>, TakeError> {
    let bytes = |file: &String| {
        let found = parent.presentation().find(|path| path.as_str() == file);
        let path = found.ok_or_else(|| TakeError::NotInParent {
            file: file.clone(),
            closest: closest(file, parent.presentation()).cloned(),
        })?;
        let place = at(&parent.folder, path.as_str());
        let read = files.read(&place, PackageLimits::FILE);
        read.map(|bytes| (path.clone(), bytes))
            .map_err(|error| TakeError::Unread(Invalid::new(read_problems(&place, error))))
    };
    wanted.iter().map(bytes).collect()
}

/// The one of `paths` that is most like `file`.
fn closest<'p>(
    file: &str,
    paths: impl Iterator<Item = &'p PackagePath>,
) -> Option<&'p PackagePath> {
    paths.min_by_key(|path| distance(file, path.as_str()))
}

/// How many characters to add, leave out, or change to make `one` of `other`.
fn distance(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let first: Vec<usize> = (0..=other.len()).collect();
    let last = one.chars().zip(1..).fold(first, |above, (character, at)| {
        let mut left = at;
        let corners = above.iter().zip(above.iter().skip(1)).zip(&other);
        let costs = corners.map(|((corner, up), other)| {
            let changed = corner + usize::from(character != *other);
            left = changed.min(up + 1).min(left + 1);
            left
        });
        iter::once(at).chain(costs).collect()
    });
    last.last().copied().unwrap_or_default()
}
