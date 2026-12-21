//! The escapers (research R3). Outputs in text are escaped by [`format`], the engine's formatter,
//! which writes straight into the page. Every other place has a filter whose name begins with `__`,
//! which only the guard writes; each returns a safe string, which the formatter writes unchanged.

use std::borrow::Cow;
use std::fmt;

use minijinja::value::{Object, Value};
use minijinja::{Environment, Error, Output, State};

use crate::object::Html;

/// What an address with a scheme that is not allowed becomes.
pub(crate) const INVALID: &str = "about:invalid#whisper";

/// The schemes an address may have; one without a scheme is relative.
const SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Adds the escapers to `environment`.
pub(crate) fn register(environment: &mut Environment<'_>) {
    environment.set_formatter(format);
    environment.add_filter("__rcdata", rcdata);
    environment.add_filter("__attr", rcdata);
    environment.add_filter("__url_start", url_start);
    environment.add_filter("__url_part", url_part);
    environment.add_filter("__srcset", srcset);
}

/// Charges the work of `bytes` bytes, as the engine does: one unit of fuel for each 64.
pub(crate) fn charge(state: &State<'_, '_>, bytes: usize) -> Result<(), Error> {
    state.consume_fuel(u64::try_from(bytes / 64).unwrap_or(u64::MAX))
}

/// The text of a value: cleaned HTML as its text, nothing for a missing value or `none`.
pub(crate) fn text(value: &Value) -> Cow<'_, str> {
    if value.is_undefined() || value.is_none() {
        return Cow::Borrowed("");
    }
    value
        .downcast_object_ref::<Html>()
        .map(|html| Cow::Borrowed(html.as_str()))
        .or_else(|| value.as_str().map(Cow::Borrowed))
        .unwrap_or_else(|| Cow::Owned(value.to_string()))
}

/// Writes `text` to `out` with `&`, `<`, `>`, `"`, and `'` as entities.
fn escape_into(out: &mut impl fmt::Write, text: &str) -> fmt::Result {
    let mut written = Ok(());
    let mut rest = text;
    while let (Ok(()), Some(at)) = (written, rest.find(['&', '<', '>', '"', '\''])) {
        let (before, after) = rest.split_at(at);
        let mut characters = after.chars();
        let entity = match characters.next() {
            Some('&') => "&amp;",
            Some('<') => "&lt;",
            Some('>') => "&gt;",
            Some('"') => "&quot;",
            _ => "&#39;",
        };
        written = out.write_str(before).and_then(|()| out.write_str(entity));
        rest = characters.as_str();
    }
    written.and_then(|()| out.write_str(rest))
}

/// Writes an output: cleaned HTML, and what an escaper made, unchanged; anything else, which is
/// in text, escaped. The guard gives every output that is not in text an escaper; `{{ super() }}`
/// writes its block's output directly, without the formatter.
pub(crate) fn format(
    out: &mut Output<'_>,
    _: &mut State<'_, '_>,
    value: &Value,
) -> Result<(), Error> {
    let written = if let Some(escaped) = value.downcast_object_ref::<Escaped>() {
        escaped.write(out)
    } else if let Some(html) = value.downcast_object_ref::<Html>() {
        out.write_str(html.as_str())
    } else {
        escape_into(out, &text(value))
    };
    written.map_err(Error::from)
}

/// How an output that is not in text is written.
#[derive(Clone, Copy, Debug)]
enum How {
    /// With entities.
    Entities,
    /// Percent-encoded for a later part of an address.
    Percent,
    /// As [`INVALID`]: an address with a scheme that is not allowed.
    Invalid,
}

/// An output that an escaper has checked for its place, which [`format`] writes straight into the
/// page as `how` says, so that nothing is copied for it.
#[derive(Debug)]
struct Escaped {
    value: Value,
    how: How,
}

impl Escaped {
    fn write(&self, out: &mut impl fmt::Write) -> fmt::Result {
        match self.how {
            How::Entities => escape_into(out, &text(&self.value)),
            How::Percent => percent_into(out, &text(&self.value), b"-._~/"),
            How::Invalid => out.write_str(INVALID),
        }
    }
}

/// Only the formatter reads it: the escaper is the last step of its output.
impl Object for Escaped {}

/// `value`, to be written as `how` says, charging the work of its text.
fn escaped(state: &State<'_, '_>, value: &Value, length: usize, how: How) -> Result<Value, Error> {
    charge(state, length).map(|()| {
        Value::from_object(Escaped {
            value: value.clone(),
            how,
        })
    })
}

/// In RCDATA, inside `<svg>` or `<math>`, and in quoted attributes: escaped.
fn rcdata(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    escaped(state, value, text(value).len(), How::Entities)
}

/// At the start of an address: refused unless its scheme is allowed, then escaped.
fn url_start(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    let address = text(value);
    let how = if allowed(&address) {
        How::Entities
    } else {
        How::Invalid
    };
    escaped(state, value, address.len(), how)
}

/// Later in an address: everything but letters, digits, `-`, `.`, `_`, `~`, and `/` percent-encoded,
/// so that a value cannot begin a scheme.
fn url_part(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    escaped(state, value, text(value).len(), How::Percent)
}

/// In `srcset`: each address is checked as at the start.
fn srcset(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    let set = text(value);
    let valid = set.split(',').all(|candidate| {
        let candidate = candidate.trim_matches(|c: char| c.is_ascii_whitespace());
        let (address, descriptor) = candidate
            .split_once(|c: char| c.is_ascii_whitespace())
            .unwrap_or((candidate, ""));
        allowed(address)
            && descriptor_valid(descriptor.trim_matches(|c: char| c.is_ascii_whitespace()))
    });
    let how = if valid { How::Entities } else { How::Invalid };
    escaped(state, value, set.len(), how)
}

/// Whether a descriptor of `srcset` is nothing, or a number followed by `w` or `x`.
fn descriptor_valid(descriptor: &str) -> bool {
    let number = descriptor.strip_suffix(['w', 'x']).unwrap_or("");
    descriptor.is_empty() || (!number.is_empty() && number.parse::<f64>().is_ok_and(f64::is_finite))
}

/// Whether an address has an allowed scheme or none, as a browser reads it: without the controls
/// and spaces at its start, and without tabs and line breaks anywhere.
pub(crate) fn allowed(address: &str) -> bool {
    let mut scheme = [0_u8; 6];
    let mut length = 0;
    let read = address
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'));
    for character in read {
        match character {
            ':' => {
                let named = scheme.get(..length).unwrap_or_default();
                return SCHEMES.iter().any(|allowed| allowed.as_bytes() == named);
            }
            '/' | '?' | '#' => return true,
            _ => {
                // A scheme longer than any allowed one, or not ASCII, is none of them.
                let byte = u8::try_from(character).unwrap_or(b' ');
                if let Some(slot) = scheme.get_mut(length) {
                    *slot = byte.to_ascii_lowercase();
                }
                length = length.saturating_add(1);
            }
        }
    }
    true
}

/// The hexadecimal digit of `nibble`, which is below 16.
fn hex(nibble: u8) -> char {
    char::from_digit(u32::from(nibble), 16).map_or('0', |digit| digit.to_ascii_uppercase())
}

/// Writes `text` to `out` with every byte but ASCII letters, digits, and those in `kept` as `%XX`.
fn percent_into(out: &mut impl fmt::Write, text: &str, kept: &[u8]) -> fmt::Result {
    let mut written = Ok(());
    let mut rest = text;
    while let (Ok(()), Some(at)) = (
        written,
        rest.bytes()
            .position(|byte| !byte.is_ascii_alphanumeric() && !kept.contains(&byte)),
    ) {
        let (before, after) = rest.split_at(at);
        let mut characters = after.chars();
        let mut bytes = [0; 4];
        let encoded = characters
            .next()
            .unwrap_or_default()
            .encode_utf8(&mut bytes);
        written = out.write_str(before).and_then(|()| {
            encoded.bytes().try_for_each(|byte| {
                out.write_char('%')
                    .and_then(|()| out.write_char(hex(byte >> 4)))
                    .and_then(|()| out.write_char(hex(byte & 15)))
            })
        });
        rest = characters.as_str();
    }
    written.and_then(|()| out.write_str(rest))
}

/// `text` with every byte but ASCII letters, digits, and those in `kept` as `%XX`.
pub(crate) fn percent(text: &str, kept: &[u8]) -> String {
    let mut encoded = String::with_capacity(text.len());
    percent_into(&mut encoded, text, kept).unwrap_or_default();
    encoded
}
