//! The conformance suite of the `PictureReader` port.

use application::media::PictureReader;

use super::verdict;

/// A picture for [`check`]: what it is, its first bytes, and its width and height.
pub type Known = (&'static str, Vec<u8>, (u16, u16));

/// The pieces of `parts`, one after the other.
fn joined(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// A box of a HEIC or AVIF picture.
fn boxed(name: [u8; 4], inside: &[u8]) -> Vec<u8> {
    let length = u32::try_from(inside.len() + 8).unwrap_or(u32::MAX);
    joined(&[&length.to_be_bytes(), &name, inside])
}

/// The width and height of one of the pictures in a HEIC or AVIF file.
fn extent(width: u32, height: u32) -> Vec<u8> {
    let inside = joined(&[&[0; 4], &width.to_be_bytes(), &height.to_be_bytes()]);
    boxed(*b"ispe", &inside)
}

/// A HEIC or AVIF file of `brand` with `properties`.
fn heif(brand: [u8; 4], properties: &[Vec<u8>]) -> Vec<u8> {
    let properties = boxed(*b"iprp", &boxed(*b"ipco", &properties.concat()));
    let meta = joined(&[&[0; 4], &boxed(*b"hdlr", &[0; 24]), &properties]);
    joined(&[
        &boxed(*b"ftyp", &joined(&[&brand, &[0; 4], b"mif1"])),
        &boxed(*b"meta", &meta),
        &boxed(*b"mdat", &[7; 128]),
    ])
}

/// A WebP file with one `chunk` called `name`.
fn webp(name: [u8; 4], chunk: &[u8]) -> Vec<u8> {
    let length = |more: usize| u32::try_from(chunk.len() + more).unwrap_or(u32::MAX);
    joined(&[
        b"RIFF",
        &length(12).to_le_bytes(),
        b"WEBP",
        &name,
        &length(0).to_le_bytes(),
        chunk,
    ])
}

/// The beginning of a PNG picture.
#[must_use]
pub fn png(width: u32, height: u32) -> Vec<u8> {
    joined(&[
        b"\x89PNG\r\n\x1a\n\0\0\0\x0DIHDR",
        &width.to_be_bytes(),
        &height.to_be_bytes(),
        &[8, 2, 0, 0, 0, 1, 2, 3, 4],
        b"\0\0\0\0IDAT",
    ])
}

/// A picture of each format that has to be known. None says its size in its last bytes.
#[must_use]
pub fn known() -> Vec<Known> {
    let jpeg = |start: u8| {
        joined(&[
            b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0",
            &[0xFF, start, 0, 11, 8],
            b"\x0B\xB8\x0F\xA0\x01\x01\x11\0",
            &[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 1, 2, 3],
        ])
    };
    let turned = boxed(*b"irot", &[1]);
    let end = [9; 16];
    vec![
        ("a JPEG", jpeg(0xC0), (4000, 3000)),
        ("a progressive JPEG", jpeg(0xC2), (4000, 3000)),
        ("a PNG", png(800, 600), (800, 600)),
        (
            "a GIF",
            joined(&[b"GIF89a\x40\x01\xF0\0\x80\0\0", &end]),
            (320, 240),
        ),
        (
            "a WebP",
            webp(
                *b"VP8 ",
                &joined(&[b"\x30\x01\0\x9D\x01\x2A\x20\x03\x58\x02", &end]),
            ),
            (800, 600),
        ),
        (
            "a lossless WebP",
            // 14 bits each, one less than the size.
            webp(*b"VP8L", &joined(&[b"\x2F\x1F\xC3\x95\0", &end])),
            (800, 600),
        ),
        (
            "a WebP with more in it",
            webp(
                *b"VP8X",
                &joined(&[b"\x10\0\0\0\x1F\x03\0\x57\x02\0", &end]),
            ),
            (800, 600),
        ),
        (
            "an AVIF of tiles",
            heif(*b"avif", &[extent(512, 512), extent(4032, 3024)]),
            (4032, 3024),
        ),
        (
            "a HEIC that says it is turned",
            heif(*b"heic", &[extent(4032, 3024), turned]),
            (3024, 4032),
        ),
        (
            "a BMP",
            joined(&[
                b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x20\x03\0\0\x58\x02\0\0",
                &end,
            ]),
            (800, 600),
        ),
        (
            "an ICO",
            joined(&[
                b"\0\0\x01\0\x01\0\x30\x20\0\0\x01\0\x20\0\x10\0\0\0\x16\0\0\0",
                &end,
            ]),
            (48, 32),
        ),
    ]
}

/// Checks through the port only that `reader` knows the size of each of [`known`]; that each beginning of
/// them gives that size or none; and that what is no picture, is empty, has a side of 0 or of more than 65,535, or is damaged
/// in any one byte ends without a panic, and without a size where none is said.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold, and the format.
pub fn check(reader: &impl PictureReader) -> Result<(), String> {
    let size = |bytes: &[u8]| { reader.size(bytes) }.map(|size| (size.width(), size.height()));
    for (what, bytes, expected) in known() {
        let beginnings = (0..bytes.len()).filter_map(|end| bytes.get(..end));
        let consistent = { beginnings.filter_map(size) }.all(|found| found == expected);
        for index in 0..bytes.len() {
            for wrong in [0, 0x7F, 0xFF] {
                let mut damaged = bytes.clone();
                damaged.splice(index..=index, [wrong]);
                let _ = reader.size(&damaged);
            }
        }
        verdict(
            &format!("PictureReader, for {what},"),
            [
                (size(&bytes) == Some(expected), "its size must be known"),
                (
                    consistent,
                    "the beginning of a picture must give the size of the whole, or none",
                ),
            ],
        )?;
    }
    let none = [
        Vec::new(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>".to_vec(),
        b"no picture, but long enough to have the beginning of one".to_vec(),
        png(0, 10),
        png(10, 65_536),
        vec![0; 64],
        vec![0xFF; 64],
    ];
    verdict(
        "PictureReader",
        [(
            none.iter().all(|bytes| size(bytes).is_none()),
            "what is no picture, or has a side of 0 or of more than 65,535, must have no size",
        )],
    )
}
