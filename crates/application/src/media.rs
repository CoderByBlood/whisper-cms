//! Media: the port that reads the width and height of a picture (specs/037-media-references).

use domain::media::PictureSize;

mod list;
mod site;

pub(crate) use list::files_by_source;
pub use list::{ListedSource, UnusableSource, list, review_library, unusable};
pub use site::site_library;

/// Reads the width and height that a picture says at its beginning.
pub trait PictureReader {
    /// The width and height in pixels of the picture that begins with `beginning`, as they are stored: a photo
    /// that lies on its side is not turned. `None` for what is no picture of a format it knows, is damaged, or
    /// does not say them within these bytes. A longer beginning of the same picture gives the same, if a shorter
    /// one gives something. It never fails, whatever the bytes are, and has no other effects.
    fn size(&self, beginning: &[u8]) -> Option<PictureSize>;
}
