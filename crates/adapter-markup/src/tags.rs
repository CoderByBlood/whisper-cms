//! HTML read as a list of tags and text, as the sanitizer's own tokenizer reads it, and written
//! back (specs/016-content-rendering research R4).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ops::Range;

use html5ever::Attribute;
use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{TagKind, Token as Read, TokenSink, TokenSinkResult, Tokenizer};

/// An attribute's name and value.
pub(crate) type Pair = (String, String);

/// A piece of HTML. Comments, declarations, and `<plaintext>` are left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    /// A start tag, with its name in lowercase and its attributes, each name once.
    Open(String, Vec<Pair>),
    /// An end tag.
    Close(String),
    /// Text, with its character references resolved.
    Text(String),
}

/// How the content of `name` is read, for an element whose content is not read as HTML. Such
/// content is always dropped: it is not text for a reader, and reading it differently from the
/// browser is the classic way past a sanitizer.
pub(crate) fn raw_kind(name: &str) -> Option<RawKind> {
    match name {
        "script" => Some(RawKind::ScriptData),
        "textarea" | "title" => Some(RawKind::Rcdata),
        "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => Some(RawKind::Rawtext),
        _ => None,
    }
}

/// Collects tokens, leaving out the content of elements of a [`raw_kind`].
#[derive(Default)]
struct Collector {
    tokens: RefCell<Vec<Token>>,
    raw: Cell<bool>,
}

impl TokenSink for Collector {
    type Handle = ();

    fn process_token(&self, token: Read, _line: u64) -> TokenSinkResult<()> {
        let mut tokens = self.tokens.borrow_mut();
        match token {
            // A browser reads all that follows this tag as text.
            Read::TagToken(tag) if &*tag.name == "plaintext" => {}
            Read::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.to_string();
                let kind = raw_kind(&name);
                tokens.push(Token::Open(
                    name.clone(),
                    tag.attrs.iter().map(pair).collect(),
                ));
                if let Some(kind) = kind {
                    tokens.push(Token::Close(name));
                    self.raw.set(true);
                    return TokenSinkResult::RawData(kind);
                }
            }
            Read::TagToken(tag) => {
                if !self.raw.replace(false) {
                    tokens.push(Token::Close(tag.name.to_string()));
                }
            }
            Read::CharacterTokens(text) if !self.raw.get() => {
                tokens.push(Token::Text(text.to_string()));
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// `attribute` as a name and a value.
fn pair(attribute: &Attribute) -> Pair {
    (
        attribute.name.local.to_string(),
        attribute.value.to_string(),
    )
}

/// The tokens of `html`.
pub(crate) fn read(html: &str) -> Vec<Token> {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(
        Collector::default(),
        html5ever::tokenizer::TokenizerOpts::default(),
    );
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.tokens.into_inner()
}

/// `tokens` as HTML.
pub(crate) fn write(tokens: &[Token]) -> String {
    let mut html = String::new();
    for token in tokens {
        match token {
            Token::Open(name, attributes) => {
                html.push('<');
                html.push_str(name);
                for (name, value) in attributes {
                    html.push(' ');
                    html.push_str(name);
                    html.push_str("=\"");
                    html.push_str(&value.replace('&', "&amp;").replace('"', "&quot;"));
                    html.push('"');
                }
                html.push('>');
            }
            Token::Close(name) => {
                html.push_str("</");
                html.push_str(name);
                html.push('>');
            }
            Token::Text(text) => {
                html.push_str(&text.replace('&', "&amp;").replace('<', "&lt;"));
            }
        }
    }
    html
}

/// Where the tags of some HTML are.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Scan {
    /// The byte offset of each tag's `<`, in order, but for those of `<plaintext>`: one for each [`Token::Open`]
    /// and [`Token::Close`], and whether it is a start.
    pub(crate) tags: Vec<(usize, bool)>,
    /// The most attributes on one tag.
    pub(crate) most_attributes: usize,
    /// Where the tag starts that ends before its `>`, if one does.
    pub(crate) unfinished: Option<usize>,
    /// Where the element starts whose content is dropped and that is never closed, if one is.
    pub(crate) unclosed: Option<usize>,
    /// Whether a comment, or what a browser reads as one, never ends.
    pub(crate) open_comment: bool,
}

/// Finds the start tags of `html` and counts their attributes, in time that grows in step with
/// its size, which reading them does not do.
pub(crate) fn scan(html: &str) -> Scan {
    let mut found = Scan::default();
    let mut at = 0;
    while let Some(start) = after(html, at, "<") {
        let rest = html.get(start..).unwrap_or_default();
        let mut next = rest.chars().skip(1);
        let kind = next.next();
        let skipped = match kind {
            Some('!') if rest.starts_with("<!--") => comment_end(html, start),
            Some('!' | '?') => after(html, start, ">"),
            Some('/') if next.next().is_some_and(|c| c.is_ascii_alphabetic()) => {
                let end = tag(html, start + 2, &mut found);
                let named = name_of(rest.get(2..).unwrap_or_default()) != "plaintext";
                found
                    .tags
                    .extend(end.filter(|_| named).map(|_| (start, false)));
                end
            }
            // An end tag without a name is a comment.
            Some('/') => after(html, start + 2, ">"),
            Some(c) if c.is_ascii_alphabetic() => {
                let end = tag(html, start, &mut found);
                if end.is_some() && name_of(rest.get(1..).unwrap_or_default()) != "plaintext" {
                    found.tags.push((start, true));
                }
                end.and_then(|end| content_end(html, start, end, &mut found))
            }
            _ => Some(start + 1),
        };
        let Some(end) = skipped else {
            let named = rest.trim_start_matches(['<', '/']);
            let in_tag = matches!(kind, Some(c) if c != '!' && c != '?')
                && named.starts_with(|c: char| c.is_ascii_alphabetic());
            found.open_comment = !in_tag;
            found.unfinished = (in_tag && found.unclosed.is_none()).then_some(start);
            break;
        };
        at = end;
    }
    found
}

/// The name, in lowercase, of the tag whose text after `<` or `</` is `written`.
pub(crate) fn name_of(written: &str) -> String {
    let name = written.split(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'));
    name.take(1).collect::<String>().to_ascii_lowercase()
}

/// Where `part` is in `html` at or after the byte `from`.
fn after(html: &str, from: usize, part: &str) -> Option<usize> {
    let rest = html.get(from..).unwrap_or_default();
    rest.find(part).map(|found| from + found)
}

/// The offset after the comment that starts at `start`; `None` when it never ends.
fn comment_end(html: &str, start: usize) -> Option<usize> {
    let mut at = start + 2;
    loop {
        // `<!-->` and `<!--->` are whole comments, but `<!--!>` begins one.
        let dashes = after(html, at, "--")?;
        let rest = html.get(dashes + 2..).unwrap_or_default();
        if rest.starts_with('>') {
            return Some(dashes + 3);
        }
        if dashes >= start + 4 && rest.starts_with("!>") {
            return Some(dashes + 4);
        }
        at = dashes + 1;
    }
}

/// Reads the name and attributes of the tag whose name starts at `from`, or that starts there with its `<`, and
/// gives the offset after its `>`; `None` when it has none.
fn tag(html: &str, from: usize, found: &mut Scan) -> Option<usize> {
    let mut attributes = 0;
    let (end, _) = attributes_of(html, from, |_| attributes += 1)?;
    found.most_attributes = found.most_attributes.max(attributes);
    Some(end)
}

/// Gives `found` the place of the name of each attribute of the tag whose name starts at `from`, or that starts
/// there with its `<`, and gives the offset after its `>`, and whether a `/` that is no part of a value is before that; `None` when it has none.
fn attributes_of(
    html: &str,
    from: usize,
    mut found: impl FnMut(Range<usize>),
) -> Option<(usize, bool)> {
    let bytes = html.as_bytes();
    let is = |at: usize, stops: &[u8]| bytes.get(at).is_some_and(|byte| stops.contains(byte));
    let until = |mut at: usize, stops: &[u8]| {
        while bytes.get(at).is_some_and(|byte| !stops.contains(byte)) {
            at += 1;
        }
        at
    };
    let past = |mut at: usize, skips: &[u8]| {
        while is(at, skips) {
            at += 1;
        }
        at
    };
    let mut at = until(from, b" \t\n\r\x0c/>");
    let single = loop {
        let before = at;
        at = past(at, b" \t\n\r\x0c/");
        match bytes.get(at) {
            None => return None,
            Some(b'>') => break at > before && is(at - 1, b"/"),
            Some(_) => {}
        }
        // A `=` before any name is part of the name.
        let end = until(at + 1, b" \t\n\r\x0c/>=");
        found(at..end);
        at = past(end, b" \t\n\r\x0c");
        if is(at, b"=") {
            at = past(at + 1, b" \t\n\r\x0c");
            at = match bytes.get(at) {
                Some(quote @ (b'"' | b'\'')) => until(at + 1, &[*quote]) + 1,
                _ => until(at, b" \t\n\r\x0c>"),
            };
        }
    };
    Some((at + 1, single))
}

/// The names, in lowercase, of the attributes that the start tag at `start` has more than once, one for each time
/// after the first; and whether the tag ends with `/>`. Reading the tag keeps only the first.
pub(crate) fn repeated(html: &str, start: usize) -> (Vec<String>, bool) {
    let mut names = BTreeSet::new();
    let mut again = Vec::new();
    let end = attributes_of(html, start, |place| {
        let name = html.get(place).unwrap_or_default().to_ascii_lowercase();
        if !names.insert(name.clone()) {
            again.push(name);
        }
    });
    (again, end.is_some_and(|(_, single)| single))
}

/// The offset after the `>` of the tag whose `<` is at `start`; `None` when it has none.
pub(crate) fn tag_end(html: &str, start: usize) -> Option<usize> {
    tag(html, start, &mut Scan::default())
}

/// Where reading goes on after the start tag at `start`, which ends at `end`: there, or at the end
/// tag of an element whose content is not read as HTML.
fn content_end(html: &str, start: usize, end: usize, found: &mut Scan) -> Option<usize> {
    let name = name_of(html.get(start + 1..end).unwrap_or_default());
    if raw_kind(&name).is_none() {
        return Some(end);
    }
    let close = if name == "script" {
        script_end(html, end)
    } else {
        let mut at = end;
        loop {
            let Some(close) = after(html, at, "</") else {
                break None;
            };
            if names(html, close + 2, &name) {
                break Some(close);
            }
            at = close + 2;
        }
    };
    if close.is_none() {
        found.unclosed = Some(start);
    }
    close
}

/// Whether a tag has the name `name` at `at`, and nothing more of a name after it.
fn names(html: &str, at: usize, name: &str) -> bool {
    let end = at + name.len();
    let written = html.get(at..end);
    let ends = html.as_bytes().get(end);
    written.is_some_and(|written| written.eq_ignore_ascii_case(name))
        && ends.is_some_and(|byte| b" \t\n\r\x0c/>".contains(byte))
}

/// Where the end tag is of the script whose text starts at `from`. In a comment in it, a `<script` has an end tag
/// of its own.
fn script_end(html: &str, from: usize) -> Option<usize> {
    let (mut comment, mut inner) = (false, false);
    let mut at = from;
    loop {
        let rest = html.get(at..).unwrap_or_default();
        at += rest.find(['<', '-'])?;
        let rest = html.get(at..).unwrap_or_default();
        if rest.starts_with("</") && names(html, at + 2, "script") {
            if !inner {
                return Some(at);
            }
            inner = false;
        } else if rest.starts_with("<!--") && !comment {
            comment = true;
            // Its dashes can be those of its end too.
            at += 1;
        } else if comment && !inner && names(html, at + 1, "script") {
            inner = rest.starts_with('<');
        } else if rest.starts_with("-->") {
            (comment, inner) = (false, false);
        }
        at += 1;
    }
}
