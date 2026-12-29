//! Contract tests of the note that says how a photo is turned (specs/037-media-references research R5).

use domain::media::turned;
use proptest::prelude::*;

/// A number of two or four bytes in the order `big` or not.
fn number(value: u32, bytes: usize, big: bool) -> Vec<u8> {
    let mut all = value.to_le_bytes().to_vec();
    all.truncate(bytes);
    if big {
        all.reverse();
    }
    all
}

/// The EXIF data with the note `turn`, after two other entries, in one byte order.
fn exif(turn: u32, big: bool) -> Vec<u8> {
    let mut data = b"Exif\0\0".to_vec();
    data.extend(if big { b"MM\0*" } else { b"II*\0" });
    data.extend(number(8, 4, big));
    data.extend(number(3, 2, big));
    for (tag, value) in [(0x0100, 7), (0x0101, 7), (0x0112, turn)] {
        data.extend(number(tag, 2, big));
        data.extend(number(3, 2, big));
        data.extend(number(1, 4, big));
        data.extend(number(value, 2, big));
        data.extend([0, 0]);
    }
    data
}

/// A segment of a JPEG.
fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len() + 2).unwrap_or(u16::MAX);
    [&[0xFF, marker], &length.to_be_bytes()[..], data].concat()
}

fn jpeg(segments: &[Vec<u8>]) -> Vec<u8> {
    [&[0xFF, 0xD8][..], &segments.concat()].concat()
}

#[test]
fn photos_that_lie_on_their_side_are_known_by_their_note() {
    for big in [true, false] {
        for turn in 0..12 {
            let photo = jpeg(&[segment(0xE0, b"JFIF\0"), segment(0xE1, &exif(turn, big))]);
            assert_eq!(turned(&photo), (5..=8).contains(&turn), "{turn} {big}");
        }
    }
    // Fill bytes before a marker, and another note of the same kind of segment.
    let note = [vec![0xFF, 0xFF], segment(0xE1, &exif(6, true))].concat();
    assert!(turned(&jpeg(&[
        segment(0xE1, b"http://ns.adobe.com/"),
        note
    ])));
}

#[test]
fn whatever_has_no_such_note_is_not_turned() {
    let note = segment(0xE1, &exif(6, true));
    let mut cut = jpeg(std::slice::from_ref(&note));
    assert!(turned(&cut));
    for length in 0..cut.len() {
        assert!(!turned(cut.get(..length).unwrap_or_default()), "{length}");
    }
    cut.remove(0);
    for (what, bytes) in [
        ("no JPEG", cut),
        (
            "nothing after the picture begins",
            jpeg(&[segment(0xDA, b""), note.clone()]),
        ),
        (
            "a segment that is too short",
            jpeg(&[vec![0xFF, 0xE0, 0, 1], note.clone()]),
        ),
        ("no marker", jpeg(&[vec![0, 0], note])),
        (
            "another byte order",
            jpeg(&[segment(0xE1, b"Exif\0\0XX\0*\0\0\0\x08")]),
        ),
        (
            "no entries",
            jpeg(&[segment(0xE1, b"Exif\0\0MM\0*\0\0\0\x08\0\0")]),
        ),
        (
            "nothing after the note begins",
            jpeg(&[segment(0xE1, b"Exif\0\0MM")]),
        ),
        (
            "no place of the entries",
            jpeg(&[segment(0xE1, b"Exif\0\0MM\0*\0\0")]),
        ),
        (
            "half of the number of entries",
            jpeg(&[segment(0xE1, b"Exif\0\0MM\0*\0\0\0\x08\0")]),
        ),
        (
            "entries far away",
            jpeg(&[segment(0xE1, b"Exif\0\0MM\0*\xFF\xFF\xFF\xFF\0\0")]),
        ),
    ] {
        assert!(!turned(&bytes), "{what}");
    }
}

proptest! {
    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = turned(&bytes);
        let _ = turned(&jpeg(&[segment(0xE1, &[b"Exif\0\0MM\0*", &bytes[..]].concat())]));
        let _ = turned(&jpeg(&[bytes]));
    }
}
