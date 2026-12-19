//! Asking for a part of a file, or only for a changed one (RFC 9110 sections 13 and 14).

use std::ops::Range;

/// What a `Range` header asks of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// All of it: nothing was asked, or in a way that this server does not follow.
    Whole,
    /// These bytes of it.
    Bytes(Range<u64>),
    /// Bytes it does not have.
    Outside,
}

/// The part of a file of `size` bytes that `header` asks for. One range is followed, as
/// `bytes=0-99`, `bytes=100-`, or `bytes=-100`; anything else is ignored, which the standard
/// allows.
pub(crate) fn part(header: &str, size: u64) -> Part {
    let range = header
        .split_once('=')
        .filter(|(unit, _)| unit.trim().eq_ignore_ascii_case("bytes"))
        .and_then(|(_, range)| range.trim().split_once('-'));
    match range.map(|(first, last)| (number(first), number(last))) {
        Some((Number::Is(first), Number::Is(last))) if first <= last => {
            bytes(first, last.saturating_add(1).min(size), size)
        }
        Some((Number::Is(first), Number::Missing)) => bytes(first, size, size),
        Some((Number::Missing, Number::Is(length))) => {
            bytes(size.saturating_sub(length), size, size)
        }
        _ => Part::Whole,
    }
}

/// The bytes from `start` to before `end`, if a file of `size` bytes has the first of them.
const fn bytes(start: u64, end: u64, size: u64) -> Part {
    if start < size {
        Part::Bytes(start..end)
    } else {
        Part::Outside
    }
}

/// One side of a range.
enum Number {
    Missing,
    Is(u64),
    Malformed,
}

/// The number `text`; one too large to count is as large as can be, and past the end of any file.
fn number(text: &str) -> Number {
    if text.is_empty() {
        Number::Missing
    } else if text.bytes().all(|byte| byte.is_ascii_digit()) {
        Number::Is(text.parse().unwrap_or(u64::MAX))
    } else {
        Number::Malformed
    }
}

/// Whether one of the `headers`, each the value of an `If-None-Match`, names `tag`, as strong or
/// weak, or any version.
pub(crate) fn names<'a>(mut headers: impl Iterator<Item = &'a str>, tag: &str) -> bool {
    headers.any(|header| {
        header
            .split(',')
            .map(str::trim)
            .any(|named| named == "*" || named.strip_prefix("W/").unwrap_or(named) == tag)
    })
}
