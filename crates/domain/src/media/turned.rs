//! Whether a photo lies on its side: a telephone stores what its sensor sees, with a note on how to turn
//! it, which browsers follow (specs/037-media-references research R5).

/// The tag of the note in the EXIF data of a photo.
const ORIENTATION: u16 = 0x0112;

/// Whether browsers show the JPEG that begins with `head` turned by 90 or 270 degrees, so that its width and
/// height change places. `false` for whatever is no JPEG, has no such note, or is damaged.
///
/// ```
/// assert!(!domain::media::turned(b"no picture"));
/// ```
#[must_use]
pub fn turned(head: &[u8]) -> bool {
    let mut rest = head.strip_prefix(&[0xFF, 0xD8]).unwrap_or_default();
    while let Some((&[0xFF, marker], after)) = rest.split_first_chunk() {
        // A marker may have any number of these before it.
        if marker == 0xFF {
            rest = rest.get(1..).unwrap_or_default();
            continue;
        }
        let Some((length, _)) = after.split_first_chunk() else {
            return false;
        };
        let length = usize::from(u16::from_be_bytes(*length));
        // What comes after the start of the picture itself is no longer a list of segments.
        let Some(segment) = after.get(2..length).filter(|_| marker != 0xDA) else {
            return false;
        };
        if marker == 0xE1
            && let Some(tiff) = segment.strip_prefix(b"Exif\0\0")
        {
            return orientation(tiff).is_some_and(|turn| (5..=8).contains(&turn));
        }
        rest = after.get(length..).unwrap_or_default();
    }
    false
}

/// The note in `tiff`, the EXIF data of a photo, if it has one.
fn orientation(tiff: &[u8]) -> Option<u16> {
    let (order, rest) = tiff.split_first_chunk::<4>()?;
    let big = match order {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let two = |at: usize| {
        let bytes = *tiff.get(at..)?.first_chunk()?;
        Some(if big {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    };
    let bytes = *rest.first_chunk()?;
    let first = if big {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    };
    let list = usize::try_from(first).unwrap_or(usize::MAX);
    let entries = usize::from(two(list)?);
    (0..entries)
        .map(|entry| list.saturating_add(2 + entry * 12))
        .find(|at| two(*at) == Some(ORIENTATION))
        .and_then(|at| two(at.saturating_add(8)))
}
