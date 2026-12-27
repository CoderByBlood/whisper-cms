//! Whether the media that settings name are there (specs/037-media-references research R13).

use std::fmt;
use std::path::{Path, PathBuf};

use domain::media::{Library, MediaReference};
use domain::setting::FileValues;

use super::super::InstalledExtensions;
use super::place;
use crate::configuration::{Key, Node, Position, Problem};
use crate::content::{CheckedContent, ContentFiles, MediaFolder, Named, Wanted, not_there};

/// A medium that a settings file names.
#[derive(Clone, PartialEq, Eq)]
pub struct SettingMedium {
    /// The settings file.
    pub file: PathBuf,
    /// The setting, with the part of its value: `logo`, or `partners[2].logo`.
    pub setting: String,
    /// Where it is written.
    pub position: Position,
    /// The medium.
    pub reference: MediaReference,
}

impl fmt::Debug for SettingMedium {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // No value of a setting is shown where nobody asked for it.
        f.debug_struct("SettingMedium")
            .field("file", &self.file)
            .field("setting", &self.setting)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

impl SettingMedium {
    /// Those in `values`, which `given` has in `file`, in the order of the file.
    pub(super) fn all(file: &Path, given: &[(Key, Node)], values: &FileValues) -> Vec<Self> {
        let media = values.media().filter_map(|(name, part, reference)| {
            let found = given.iter().find(|(key, _)| key.name == name.as_str());
            found.map(|(_, node)| Self {
                file: file.to_owned(),
                setting: format!("{name}{part}"),
                position: place(node, part).1,
                reference: reference.clone(),
            })
        });
        let mut media: Vec<_> = media.collect();
        media.sort_by_key(|one| (one.position.line, one.position.column));
        media
    }
}

/// The problem of each medium that a setting of `installed` names and that is neither a file in `media/` which visitors
/// get nor of `library`. The site is in the folder `top`, read from `files`, and has `content`.
#[must_use]
pub fn review_media(
    (files, top): (&impl ContentFiles, &Path),
    installed: &InstalledExtensions,
    content: &CheckedContent,
    library: &Library,
) -> Vec<Problem> {
    let folder = MediaFolder::new(files, top, content.media.clone());
    let mut finder = None;
    let mut problems = Vec::new();
    for one in installed.settings.iter().flat_map(|one| &one.media) {
        let Some(wanted) = Wanted::of(&one.reference) else {
            continue;
        };
        let named = Named {
            wanted,
            at: one.position,
            in_front: true,
        };
        let named = std::slice::from_ref(&named);
        let found = not_there(&folder, library, &mut finder, &one.file, named);
        problems.extend(
            found
                .into_iter()
                .map(|problem| problem.setting(&one.setting)),
        );
    }
    problems
}
