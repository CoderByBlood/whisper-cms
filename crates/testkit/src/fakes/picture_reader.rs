//! The fake of the `PictureReader` port.

use application::media::PictureReader;
use domain::media::PictureSize;

use crate::conformance::picture_reader::known;

/// Knows any PNG, and of every other format the pictures of the suite.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakePictureReader;

impl PictureReader for FakePictureReader {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        let number = |at: usize| {
            let bytes = beginning.get(at..)?.first_chunk()?;
            Some(u64::from(u32::from_be_bytes(*bytes)))
        };
        if beginning.starts_with(b"\x89PNG") {
            return PictureSize::new(number(16)?, number(20)?);
        }
        { known().into_iter() }
            .find(|(_, bytes, _)| beginning.starts_with(bytes))
            .and_then(|(.., (width, height))| PictureSize::new(width.into(), height.into()))
    }
}
