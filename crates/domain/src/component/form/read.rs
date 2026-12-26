//! Reads the text of a form as tags, texts, values, and conditions, each at its place.

use super::{Condition, FormFault, Text};

/// A mistake at a byte of the text.
pub(super) type Fault = (usize, FormFault);

/// An attribute: where it begins in its tag, its name, and its value.
pub(super) type Attribute = (usize, String, Vec<Text>);

/// A piece of a form.
pub(super) enum Read {
    /// A start tag with its attributes.
    Open(String, Vec<Attribute>),
    /// An end tag.
    Close(String),
    /// Text as written.
    Written(String),
    /// `{{ name }}`, with the codes of a date.
    Value(String, Option<String>),
    /// `{% if %}`.
    If(Condition),
    /// `{% elif %}`, or `{% else %}` without a condition.
    Else(Option<Condition>),
    /// `{% endif %}`.
    EndIf,
}

/// Every piece of `text` with the byte where it begins. What is wrong is added to `faults` and left out.
pub(super) fn read(text: &str, faults: &mut Vec<Fault>) -> Vec<(usize, Read)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
        let (piece, length) = piece(rest);
        match piece {
            Ok(piece) => found.push((at, piece)),
            Err((within, fault)) => faults.push((at + within, fault)),
        }
        at += length;
    }
    found
}

/// The first piece of `rest`, which is not empty, or what is wrong with it, and its length.
fn piece(rest: &str) -> (Result<Read, Fault>, usize) {
    if rest.starts_with('<')
        && rest
            .get(1..)
            .is_some_and(|name| name.starts_with(is_letter))
    {
        return tag(rest);
    }
    let (piece, length) = simple(rest);
    (piece.map_err(|fault| (0, fault)), length)
}

/// Whether the name of an element can begin with `c`.
const fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// As [`piece`], for one that is no start tag.
fn simple(rest: &str) -> (Result<Read, FormFault>, usize) {
    // One without its end goes to the end of the text.
    let until = |end: &str| rest.find(end).map(|at| (at, at + end.len()));
    let unfinished = (Err(FormFault::Unfinished), rest.len());
    let within = |at: usize| rest.get(2..at).unwrap_or_default().trim();
    if rest.starts_with("{{") {
        until("}}").map_or(unfinished, |(at, end)| {
            let value = value(within(at)).ok_or(FormFault::Unclear);
            (value.map(|(name, date)| Read::Value(name, date)), end)
        })
    } else if rest.starts_with("{%") {
        until("%}").map_or(unfinished, |(at, end)| {
            (statement(within(at)).ok_or(FormFault::Unclear), end)
        })
    } else if rest.starts_with("{#") || rest.starts_with("<!--") {
        let end = if rest.starts_with('<') { "-->" } else { "#}" };
        let end = until(end).map_or(rest.len(), |(_, end)| end);
        (Err(FormFault::Comment), end)
    } else if let Some(name) = rest.strip_prefix("</") {
        until(">").map_or(unfinished, |(at, end)| {
            let name = name.get(..at - 2).unwrap_or_default().trim_end();
            let named = !name.is_empty() && name.chars().all(names);
            let close = Read::Close(name.to_ascii_lowercase());
            (named.then_some(close).ok_or(FormFault::Unclear), end)
        })
    } else if rest.starts_with('<') {
        (Err(FormFault::Less), 1)
    } else if let Some(reference) = rest.strip_prefix('&') {
        character(reference).map_or((Err(FormFault::Ampersand), 1), |(character, length)| {
            (Ok(Read::Written(character.to_string())), length + 1)
        })
    } else if rest.starts_with(|c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        let length = rest.chars().next().map_or(1, char::len_utf8);
        (Err(FormFault::Control), length)
    } else {
        let ends = |(at, c): (usize, char)| {
            let begins = ["{{", "{%", "{#"];
            let after = rest.get(at..).unwrap_or_default();
            let ends = matches!(c, '<' | '&')
                || (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
                || begins.iter().any(|begin| after.starts_with(begin));
            ends.then_some(at)
        };
        let end = rest.char_indices().find_map(ends).unwrap_or(rest.len());
        let written = rest.get(..end).unwrap_or_default().to_owned();
        (Ok(Read::Written(written)), end)
    }
}

/// Whether the name of an element or an attribute can have `c`.
fn names(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')
}

/// The name at the beginning of `text`, and what comes after it.
fn name_of(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c| !names(c)).unwrap_or(text.len()))
}

/// The start tag at the beginning of `text`, and its length.
fn tag(text: &str) -> (Result<Read, Fault>, usize) {
    let (name, mut rest) = name_of(text.get(1..).unwrap_or_default());
    let mut attributes: Vec<Attribute> = Vec::new();
    let mut fault = None;
    loop {
        rest = rest.trim_start();
        let at = text.len() - rest.len();
        if rest.is_empty() {
            return (Err((0, FormFault::Unfinished)), at);
        } else if rest.starts_with('>') || rest.starts_with("/>") {
            let end = if rest.starts_with('>') { 1 } else { 2 };
            let open = Read::Open(name.to_ascii_lowercase(), attributes);
            return (fault.map_or(Ok(open), Err), at + end);
        }
        let (attribute, after) = name_of(rest);
        if attribute.is_empty() {
            let wrong = if rest.starts_with('{') {
                FormFault::InTag
            } else {
                FormFault::Unclear
            };
            // What is left of the tag can only be told by its `>`.
            let end = rest.find('>').map_or(text.len(), |end| at + end + 1);
            return (Err(fault.unwrap_or((at, wrong))), end);
        }
        let (value, after) = match after.trim_start().strip_prefix('=') {
            None => (Some(""), after),
            Some(after) => value_of(after.trim_start()),
        };
        let Some(value) = value else {
            return (Err((0, FormFault::Unfinished)), text.len());
        };
        rest = after;
        match texts(value) {
            Ok(value) => attributes.push((at, attribute.to_ascii_lowercase(), value)),
            Err(wrong) => fault = fault.or(Some((at, wrong))),
        }
    }
}

/// The value of an attribute at the beginning of `text`, `None` if its quote is never closed, and what comes
/// after it. A quote in `{{ }}` does not close it.
fn value_of(text: &str) -> (Option<&str>, &str) {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''));
    let body = text.get(quote.map_or(0, char::len_utf8)..);
    let body = body.unwrap_or_default();
    let mut at = 0;
    while let Some(rest) = body.get(at..) {
        let Some(c) = rest.chars().next() else { break };
        let ends = quote.map_or(c.is_whitespace() || c == '>', |quote| c == quote);
        if ends {
            let after = rest.get(quote.map_or(0, char::len_utf8)..);
            return (body.get(..at), after.unwrap_or_default());
        }
        let skipped = rest.starts_with("{{").then(|| rest.find("}}")).flatten();
        at += skipped.unwrap_or(c.len_utf8());
    }
    (quote.is_none().then_some(body), "")
}

/// The parts of the value of an attribute.
fn texts(value: &str) -> Result<Vec<Text>, FormFault> {
    let mut parts = Vec::new();
    let mut rest = value;
    while !rest.is_empty() {
        // Nothing in a value is a tag.
        let less = rest.starts_with('<').then(|| Read::Written("<".to_owned()));
        let (piece, length) = less.map_or_else(|| simple(rest), |less| (Ok(less), 1));
        parts.push(match piece? {
            Read::Written(text) => Text::Written(text),
            Read::Value(name, date) => Text::Value(name, date),
            _ => return Err(FormFault::InTag),
        });
        rest = rest.get(length..).unwrap_or_default();
    }
    Ok(parts)
}

/// The character that `text`, which stands after a `&`, begins with, and the length of its reference.
fn character(text: &str) -> Option<(char, usize)> {
    let (name, _) = text.split_once(';').filter(|(name, _)| name.len() <= 8)?;
    let character = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "nbsp" => '\u{a0}',
        _ => {
            let digits = name.strip_prefix('#')?;
            let hexadecimal = digits.strip_prefix(['x', 'X']);
            let (digits, radix) = hexadecimal.map_or((digits, 10), |digits| (digits, 16));
            let number = u32::from_str_radix(digits, radix).ok()?;
            char::from_u32(number).filter(|c| !c.is_control())?
        }
    };
    Some((character, name.len() + 1))
}

/// Whether `text` can be the name of a value.
fn is_name(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The text in quotes that `written` is.
fn unquoted(written: &str) -> Option<&str> {
    let quote = written.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let text = { written.strip_prefix(quote) }.and_then(|text| text.strip_suffix(quote))?;
    (!text.contains([quote, '\\'])).then_some(text)
}

/// The value that `written` shows, with the codes of `|date("…")`.
fn value(written: &str) -> Option<(String, Option<String>)> {
    let (name, filter) = match written.split_once('|') {
        None => (written, None),
        Some((name, filter)) => {
            let codes = filter.trim().strip_prefix("date")?.trim_start();
            let codes = codes.strip_prefix('(')?.strip_suffix(')')?;
            (name.trim_end(), Some(unquoted(codes.trim())?.to_owned()))
        }
    };
    is_name(name).then(|| (name.to_owned(), filter))
}

/// The part of a condition that `written` is.
fn statement(written: &str) -> Option<Read> {
    let (word, rest) = written
        .split_once(char::is_whitespace)
        .unwrap_or((written, ""));
    match word {
        "if" => condition(rest).map(Read::If),
        "elif" => condition(rest).map(Some).map(Read::Else),
        "else" if rest.is_empty() => Some(Read::Else(None)),
        "endif" if rest.is_empty() => Some(Read::EndIf),
        _ => None,
    }
}

/// The condition that `written` is.
fn condition(written: &str) -> Option<Condition> {
    let compared = [("==", true), ("!=", false)]
        .into_iter()
        .find_map(|(sign, is)| written.split_once(sign).map(|parts| (parts, is)));
    let (name, compared) = match compared {
        None => (written.trim(), None),
        Some(((name, text), is)) => (name.trim(), Some((unquoted(text.trim())?.to_owned(), is))),
    };
    let name = is_name(name).then(|| name.to_owned())?;
    Some(Condition { name, compared })
}
