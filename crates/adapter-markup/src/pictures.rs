//! The width and height of pictures, behind the `PictureReader` port (specs/037-media-references research R5).

use std::io::Cursor;

use application::media::PictureReader;
use domain::media::PictureSize;

use crate::Markdown;

/// Reads JPEG, PNG, GIF, WebP, AVIF, HEIC, BMP, and ICO.
///
/// ```
/// use adapter_markup::Markdown;
/// use application::media::PictureReader;
///
/// let gif = b"GIF89a\x40\x01\xF0\x00\x80\x00\x00";
/// let size = Markdown.size(gif).unwrap();
/// assert_eq!((size.width(), size.height()), (320, 240));
/// assert_eq!(Markdown.size(b"no picture"), None);
/// ```
impl PictureReader for Markdown {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        let mut bytes = Cursor::new(beginning);
        let size = imagesize::reader_size(&mut bytes).ok()?;
        // Read to the end of what there is, a larger one of several sizes may follow.
        let read = usize::try_from(bytes.position()).unwrap_or(usize::MAX);
        let number = |number: usize| u64::try_from(number).unwrap_or(u64::MAX);
        PictureSize::new(number(size.width), number(size.height)).filter(|_| read < beginning.len())
    }
}
