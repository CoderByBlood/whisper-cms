//! What a rebuild learns of the files in `media/` that items reference: how large they are, and the width and height
//! of pictures (specs/037-media-references research R5).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use domain::content::{ContentItem, ContentType, FieldValue, Fields};
use domain::media::{LocalFacts, Medium, PictureSize, Sort, turned};
use domain::repository::RepositoryPath;

use super::rebuild::RebuildError;
use crate::configuration::ReadError;
use crate::content::{ContentFiles, MediaFiles, MediaFolder};
use crate::media::PictureReader;
use crate::repository::{Beginning, GitError};

/// How much of a picture is read first, and how much if its size is not within that, as after a large colour profile.
const BEGINNINGS: [usize; 2] = [64 << 10, 1 << 20];

/// A larger picture has no width and height, however Git keeps it.
const LARGEST: u64 = 64 << 20;

/// The files in `media/` of the site that is indexed, each read once.
pub(super) struct Files<'a, F, P> {
    folder: MediaFolder<'a, F>,
    pictures: &'a P,
    read: BTreeMap<RepositoryPath, Option<LocalFacts>>,
}

impl<'a, F: ContentFiles, P: PictureReader> Files<'a, F, P> {
    /// Those of the site in the folder `top` of `files`, which has `known` if that was looked at before, whose pictures
    /// `pictures` reads.
    pub(super) fn new(
        files: &'a F,
        top: &'a Path,
        known: Option<Arc<MediaFiles>>,
        pictures: &'a P,
    ) -> Self {
        Self {
            folder: MediaFolder::new(files, top, known),
            pictures,
            read: BTreeMap::new(),
        }
    }

    /// What is known of the file `path`; `None` if visitors do not get one there.
    fn facts(&mut self, path: &RepositoryPath) -> Result<Option<LocalFacts>, RebuildError> {
        if let Some(known) = self.read.get(path) {
            return Ok(known.clone());
        }
        let facts = self.look_at(path)?;
        self.read.insert(path.clone(), facts.clone());
        Ok(facts)
    }

    fn look_at(&self, path: &RepositoryPath) -> Result<Option<LocalFacts>, RebuildError> {
        let damaged = |error: &ReadError| GitError::Damaged {
            reason: format!("{path}: {error:?}"),
        };
        let Some(file) = self.folder.place(path.as_str()) else {
            // An update does not check again that it is there, so it must not seem to be gone.
            let failure = self.folder.files().failure().map(damaged);
            return failure.map_or(Ok(None), |failure| Err(failure.into()));
        };
        let beginning =
            |most: usize| { self.folder.beginning(&file, most) }.map_err(|error| damaged(&error));
        let is_picture = Sort::of(path.as_str()) == Sort::Picture;
        let mut facts = LocalFacts {
            path: path.clone(),
            bytes: 0,
            pixels: None,
        };
        // First only how long it is, which is all there is to know of what is no picture.
        for most in std::iter::once(0).chain(BEGINNINGS) {
            let Beginning { bytes: head, whole } = beginning(most)?;
            facts.bytes = whole;
            if !is_picture || whole > LARGEST {
                break;
            }
            facts.pixels = self.pictures.size(&head).map(|size| shown(size, &head));
            if facts.pixels.is_some() || head.len() < most {
                break;
            }
        }
        Ok(Some(facts))
    }
}

/// The size of the picture that begins with `head` and is stored with `size`, as browsers show it.
fn shown(size: PictureSize, head: &[u8]) -> PictureSize {
    if turned(head) {
        size.on_its_side()
    } else {
        size
    }
}

/// The files in `media/` that one item references.
pub(super) struct Referenced<'f, 'a, F, P> {
    files: &'f mut Files<'a, F, P>,
    facts: BTreeMap<RepositoryPath, LocalFacts>,
    /// Every file in `media/` that its front matter names.
    named: BTreeSet<RepositoryPath>,
    /// Why a file could not be read, if one could not.
    failed: Option<RebuildError>,
}

impl<'f, 'a, F: ContentFiles, P: PictureReader> Referenced<'f, 'a, F, P> {
    /// Those that the front matter of `item`, of the type `declared`, references.
    pub(super) fn of(
        files: &'f mut Files<'a, F, P>,
        item: &ContentItem,
        declared: Option<&ContentType>,
    ) -> Self {
        let mut referenced = Self {
            files,
            facts: BTreeMap::new(),
            named: BTreeSet::new(),
            failed: None,
        };
        let details = item.details();
        let fields = declared.map(|declared| declared.complete(&details.fields));
        let media = { details.featured_image.iter() }
            .chain(details.gallery.media())
            .chain(details.attachments.media())
            .chain(fields.as_deref().into_iter().flat_map(in_fields));
        for path in media.filter_map(|medium| medium.reference().file()) {
            referenced.facts(&path);
            referenced.named.insert(path);
        }
        referenced
    }

    /// What is known of the file `path`, which is one of these from now on.
    pub(super) fn facts(&mut self, path: &RepositoryPath) -> Option<LocalFacts> {
        let facts = self.files.facts(path).unwrap_or_else(|error| {
            self.failed = Some(error);
            None
        })?;
        self.facts.insert(path.clone(), facts.clone());
        Some(facts)
    }

    /// Those that the front matter names.
    pub(super) const fn named(&self) -> &BTreeSet<RepositoryPath> {
        &self.named
    }

    /// What is known of all of them, by their paths.
    pub(super) fn all(self) -> Result<Vec<LocalFacts>, RebuildError> {
        let facts = self.facts.into_values().collect();
        self.failed.map_or(Ok(facts), Err)
    }
}

/// The media in `fields`.
fn in_fields(fields: &Fields) -> impl Iterator<Item = &Medium> {
    let values = fields.iter().flat_map(|(_, value)| match value {
        FieldValue::List(values) => values.as_slice(),
        one => std::slice::from_ref(one),
    });
    values.filter_map(|value| match value {
        FieldValue::Media(medium) => Some(medium),
        _ => None,
    })
}
