//! The escapers (research R3). Outputs in text are escaped by [`format`], the engine's formatter,
//! which writes straight into the page. Every other place has a filter whose name begins with `__`,
//! which only the guard writes; each returns a safe string, which the formatter writes unchanged.

use std::borrow::Cow;
use std::fmt;

use domain::setting::Color;
use minijinja::value::{Object, Value};
use minijinja::{Environment, Error, Output, State};

use crate::filters::wrong;
use crate::object::Html;

/// What an address with a scheme that is not allowed becomes.
pub(crate) const INVALID: &str = "about:invalid#whisper";

/// The schemes an address may have; one without a scheme is relative.
pub(crate) const SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Adds the escapers to `environment`.
pub(crate) fn register(environment: &mut Environment<'_>) {
    environment.set_formatter(format);
    environment.add_filter("__rcdata", rcdata);
    environment.add_filter("__attr", rcdata);
    environment.add_filter("__url_start", url_start);
    environment.add_filter("__url_part", url_part);
    environment.add_filter("__srcset", srcset);
    environment.add_filter("__css", css);
    environment.add_filter("__xml", xml);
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

/// Writes `text` to `out` with each byte that is one of the `special` ones, which are of ASCII, as its [`entity`].
///
/// A text may be a whole post, so parts without such bytes are passed over as a whole, which lets the processor
/// look at many bytes at once. Each part is looked at once, however many it has.
fn entities_into<const N: usize>(
    out: &mut impl fmt::Write,
    text: &str,
    special: [u8; N],
) -> fmt::Result {
    // Parts of a size that is known when this is compiled, and one comparison after the other: a pattern of several
    // bytes takes six times as long.
    let (parts, last) = text.as_bytes().as_chunks::<32>();
    let marked = |part: &&[u8; 32]| {
        let marks = |any: u8, byte: &u8| {
            { special.iter() }.fold(any, |any, one| any | u8::from(byte == one))
        };
        part.iter().fold(0, marks) != 0
    };
    let mut done = 0;
    let mut write = |part: &[u8], start: usize| {
        part.iter().zip(start..).try_for_each(|(byte, at)| {
            if !special.contains(byte) {
                return Ok(());
            }
            let before = text.get(done..at).unwrap_or_default();
            done = at + 1;
            out.write_str(before)
                .and_then(|()| out.write_str(entity(*byte)))
        })
    };
    let all = parts.iter().zip((0..).step_by(32));
    { all.filter(|(part, _)| marked(part)) }
        .try_for_each(|(part, start)| write(part, start))
        .and_then(|()| write(last, text.len() - last.len()))
        .and_then(|()| out.write_str(text.get(done..).unwrap_or_default()))
}

/// Writes `text` to `out` with `&`, `<`, `>`, `"`, and `'` as entities.
pub(crate) fn escape_into(out: &mut impl fmt::Write, text: &str) -> fmt::Result {
    entities_into(out, text, *b"&<>\"'")
}

/// The entity for `byte`, which is special in HTML or in XML.
const fn entity(byte: u8) -> &'static str {
    match byte {
        b'&' => "&amp;",
        b'<' => "&lt;",
        b'>' => "&gt;",
        b'"' => "&quot;",
        b'\'' => "&#39;",
        _ => "&#13;",
    }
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

/// The characters that percent-encoding keeps, besides ASCII letters and digits.
const KEPT: &[u8] = b"-._~/";

/// An output that [`format`] writes straight into the page in another way than text of HTML, so that
/// nothing is copied for it.
#[derive(Debug)]
enum Escaped {
    /// Percent-encoded, for a later part of an address.
    Percent(Value),
    /// As XML.
    Xml(Value),
}

impl Escaped {
    fn write(&self, out: &mut impl fmt::Write) -> fmt::Result {
        match self {
            Self::Percent(value) => percent_into(out, &text(value), KEPT),
            Self::Xml(value) => xml_into(out, &text(value)),
        }
    }
}

/// Only the formatter reads it: the escaper is the last step of its output.
impl Object for Escaped {}

/// What `value` is written as when it is escaped with entities: itself, which the formatter
/// escapes, or for cleaned HTML its text, so that nothing is allocated for it.
fn entities(value: &Value) -> Value {
    value
        .downcast_object_ref::<Html>()
        .map_or_else(|| value.clone(), |html| Value::from(html.shared()))
}

/// In RCDATA, inside `<svg>` or `<math>`, and in quoted attributes: escaped.
fn rcdata(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    charge(state, text(value).len()).map(|()| entities(value))
}

/// At the start of an address: refused unless its scheme is allowed, then escaped.
fn url_start(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    let address = text(value);
    charge(state, address.len()).map(|()| {
        if allowed(&address) {
            entities(value)
        } else {
            Value::from(INVALID)
        }
    })
}

/// Later in an address: everything but letters, digits, `-`, `.`, `_`, `~`, and `/` percent-encoded,
/// so that a value cannot begin a scheme.
fn url_part(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    let part = text(value);
    // A part that percent-encoding keeps as it is needs no entities either.
    let kept = part
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || KEPT.contains(&byte));
    charge(state, part.len()).map(|()| {
        if kept {
            entities(value)
        } else {
            Value::from_object(Escaped::Percent(value.clone()))
        }
    })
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
    charge(state, set.len()).map(|()| {
        if valid {
            entities(value)
        } else {
            Value::from(INVALID)
        }
    })
}

/// In XML, in text and in quotes: escaped, cleaned HTML too, as a feed carries HTML as text.
fn xml(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    charge(state, text(value).len()).map(|()| Value::from_object(Escaped::Xml(value.clone())))
}

/// Writes `text` to `out` as XML, without the characters that XML cannot hold. A carriage return is
/// written as its reference, because a reader would take it for the end of a line.
fn xml_into(out: &mut impl fmt::Write, text: &str) -> fmt::Result {
    entities_into(out, &domain::feed::in_xml(text), *b"&<>\"'\r")
}

/// In CSS, and the filter `css`: a colour or a number, or nothing for a missing value. What it gives has only
/// `#`, digits, `a` to `f`, `-`, and `.`, which can end no string, comment, rule, element, or attribute
/// (specs/029-extension-configuration research R5).
pub(crate) fn css(value: &Value) -> Result<Value, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(""));
    }
    let number = value.is_number() && f64::try_from(value.clone()).is_ok_and(f64::is_finite);
    if number || value.as_str() == Some("") {
        return Ok(value.clone());
    }
    let color = value.as_str().and_then(|text| Color::parse(text).ok());
    color
        .map(|color| Value::from(color.as_str()))
        .ok_or_else(|| wrong("a value that is neither a colour nor a number"))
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
