//! The lexer of templates: a port of minijinja's, without line statements and custom delimiters, so
//! that the guard and the engine find the same outputs, tags, and text (research R2). Text is given
//! after the trimming that `-` asks for, as minijinja renders it.

/// One piece of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item<'s> {
    /// Text, written as it is; `at` is the offset of its first byte.
    Text { text: &'s str, at: usize },
    /// `{{ … }}`.
    Output(Delimited<'s>),
    /// `{% … %}`.
    Tag(Delimited<'s>),
}

/// An output or a tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Delimited<'s> {
    /// The offset of `{{` or `{%`.
    pub(crate) start: usize,
    /// The offset after the start marker and its `-` or `+`.
    pub(crate) inner: usize,
    /// The offset of the end marker, or of its `-` or `+`.
    pub(crate) close: usize,
    /// Its tokens.
    pub(crate) tokens: Vec<Token<'s>>,
}

/// A token of an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Token<'s> {
    /// What it is.
    pub(crate) kind: Kind<'s>,
    /// The offset of its first byte.
    pub(crate) at: usize,
}

/// The kinds of tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind<'s> {
    /// A name, such as `post` or `if`.
    Name(&'s str),
    /// A string, as written between its quotes; `escaped` when it has a `\`.
    Text { text: &'s str, escaped: bool },
    /// A number.
    Number,
    /// An operator or bracket, such as `|`, `==`, or `(`.
    Op(&'static str),
}

/// A template that cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LexError {
    /// Where.
    pub(crate) at: usize,
    /// What is wrong.
    pub(crate) message: &'static str,
}

/// What `-` or `+` next to a delimiter asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Space {
    Default,
    Preserve,
    Remove,
}

impl Space {
    const fn of(byte: Option<u8>) -> Self {
        match byte {
            Some(b'-') => Self::Remove,
            Some(b'+') => Self::Preserve,
            _ => Self::Default,
        }
    }

    const fn len(self) -> usize {
        match self {
            Self::Default => 0,
            Self::Preserve | Self::Remove => 1,
        }
    }
}

/// The two-character operators, before the one-character ones.
const PAIRS: [&str; 6] = ["//", "**", "==", "!=", ">=", "<="];

/// The one-character operators and brackets, with what each adds to the count of open brackets.
const SINGLES: [(&str, i64); 19] = [
    ("+", 0),
    ("-", 0),
    ("*", 0),
    ("/", 0),
    ("%", 0),
    (".", 0),
    (",", 0),
    (":", 0),
    ("~", 0),
    ("|", 0),
    ("=", 0),
    (">", 0),
    ("<", 0),
    ("(", 1),
    (")", -1),
    ("[", 1),
    ("]", -1),
    ("{", 1),
    ("}", -1),
];

/// Reads `source` into its pieces.
pub(crate) fn lex(source: &str) -> Result<Vec<Item<'_>>, LexError> {
    let mut lexer = Lexer {
        source,
        at: 0,
        trim: false,
        items: Vec::new(),
    };
    lexer.root().map(|()| lexer.items)
}

struct Lexer<'s> {
    source: &'s str,
    at: usize,
    /// Whether the whitespace at the start of the next text is removed.
    trim: bool,
    items: Vec<Item<'s>>,
}

impl<'s> Lexer<'s> {
    fn rest(&self) -> &'s str {
        self.source.get(self.at..).unwrap_or_default()
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.source.as_bytes().get(at).copied()
    }

    fn text(&mut self, text: &'s str, at: usize) {
        if !text.is_empty() {
            self.items.push(Item::Text { text, at });
        }
    }

    fn root(&mut self) -> Result<(), LexError> {
        while self.at < self.source.len() {
            if self.trim {
                self.trim = false;
                let rest = self.rest();
                self.at += rest.len() - rest.trim_start().len();
                continue;
            }
            let rest = self.rest();
            let Some((found, marker)) = marker(rest) else {
                self.text(rest, self.at);
                self.at = self.source.len();
                continue;
            };
            let space = Space::of(rest.as_bytes().get(found + 2).copied());
            let lead = rest.get(..found).unwrap_or_default();
            let lead = if space == Space::Remove {
                lead.trim_end()
            } else {
                lead
            };
            self.text(lead, self.at);
            let start = self.at + found;
            let inner = start + 2 + space.len();
            match marker {
                b'#' => self.comment(inner)?,
                b'{' => {
                    let delimited = self.delimited(start, inner, "}}")?;
                    self.items.push(Item::Output(delimited));
                }
                _ => {
                    if let Some((length, opening)) =
                        basic_tag(self.source.get(inner..).unwrap_or_default(), "raw", false)
                    {
                        self.raw(inner + length, opening)?;
                    } else {
                        let delimited = self.delimited(start, inner, "%}")?;
                        self.items.push(Item::Tag(delimited));
                    }
                }
            }
        }
        Ok(())
    }

    fn comment(&mut self, inner: usize) -> Result<(), LexError> {
        let rest = self.source.get(inner..).unwrap_or_default();
        let found = rest.find("#}").ok_or(LexError {
            at: inner,
            message: "the comment is not closed with `#}`",
        })?;
        self.trim = Space::of(self.byte(inner + found.saturating_sub(1))) == Space::Remove;
        self.at = inner + found + 2;
        Ok(())
    }

    fn raw(&mut self, content: usize, opening: Space) -> Result<(), LexError> {
        let rest = self.source.get(content..).unwrap_or_default();
        let mut from = 0;
        while let Some(found) = rest.get(from..).and_then(|after| after.find("{%")) {
            from += found + 2;
            let Some((length, closing)) =
                basic_tag(rest.get(from..).unwrap_or_default(), "endraw", true)
            else {
                continue;
            };
            let full = rest.get(..from - 2).unwrap_or_default();
            let mut text = full;
            if opening == Space::Remove {
                text = text.trim_start();
            }
            if Space::of(rest.as_bytes().get(from).copied()) == Space::Remove {
                text = text.trim_end();
            }
            let leading = full.len() - full.trim_start().len();
            let leading = if opening == Space::Remove { leading } else { 0 };
            self.text(text, content + leading);
            self.at = content + from + length;
            self.trim = closing == Space::Remove;
            return Ok(());
        }
        Err(LexError {
            at: content,
            message: "`{% raw %}` is not closed with `{% endraw %}`",
        })
    }

    fn delimited(
        &mut self,
        start: usize,
        inner: usize,
        end: &str,
    ) -> Result<Delimited<'s>, LexError> {
        self.at = inner;
        let mut tokens = Vec::new();
        let mut open = 0_i64;
        loop {
            let rest = self.rest();
            self.at += rest.len()
                - rest
                    .trim_start_matches(|c: char| c.is_ascii_whitespace())
                    .len();
            let rest = self.rest();
            if rest.is_empty() {
                return Err(LexError {
                    at: start,
                    message: "the tag or output is not closed",
                });
            }
            if open == 0 {
                let marked = rest
                    .strip_prefix(['-', '+'])
                    .filter(|after| after.starts_with(end));
                if marked.is_some() || rest.starts_with(end) {
                    let close = self.at;
                    self.trim = marked.is_some() && rest.starts_with('-');
                    self.at += end.len() + usize::from(marked.is_some());
                    return Ok(Delimited {
                        start,
                        inner,
                        close,
                        tokens,
                    });
                }
            }
            let token = self.token(rest, &mut open)?;
            tokens.push(token);
        }
    }

    fn token(&mut self, rest: &'s str, open: &mut i64) -> Result<Token<'s>, LexError> {
        let at = self.at;
        if let Some(pair) = PAIRS.into_iter().find(|pair| rest.starts_with(pair)) {
            self.at += 2;
            return Ok(Token {
                kind: Kind::Op(pair),
                at,
            });
        }
        if let Some((single, change)) = SINGLES
            .into_iter()
            .find(|(single, _)| rest.starts_with(single))
        {
            *open += change;
            self.at += 1;
            return Ok(Token {
                kind: Kind::Op(single),
                at,
            });
        }
        let kind = match rest.as_bytes().first().copied() {
            Some(quote @ (b'"' | b'\'')) => self.string(rest, quote)?,
            Some(digit) if digit.is_ascii_digit() => self.number(rest)?,
            _ => {
                let length = identifier(rest);
                if length == 0 {
                    return Err(LexError {
                        at,
                        message: "this character has no meaning here",
                    });
                }
                self.at += length;
                Kind::Name(rest.get(..length).unwrap_or_default())
            }
        };
        Ok(Token { kind, at })
    }

    fn string(&mut self, rest: &'s str, quote: u8) -> Result<Kind<'s>, LexError> {
        let mut escaped = false;
        let mut any = false;
        let length = rest
            .bytes()
            .skip(1)
            .take_while(|&byte| match (escaped, byte) {
                (true, _) => {
                    escaped = false;
                    true
                }
                (_, b'\\') => {
                    escaped = true;
                    any = true;
                    true
                }
                (_, byte) => byte != quote,
            })
            .count();
        if escaped || rest.as_bytes().get(length + 1) != Some(&quote) {
            return Err(LexError {
                at: self.at,
                message: "the string is not closed",
            });
        }
        self.at += length + 2;
        Ok(Kind::Text {
            text: rest.get(1..=length).unwrap_or_default(),
            escaped: any,
        })
    }

    fn number(&mut self, rest: &'s str) -> Result<Kind<'s>, LexError> {
        let after_dot = self.at.checked_sub(1).and_then(|before| self.byte(before)) == Some(b'.');
        let (length, valid) = number(rest, after_dot);
        if valid {
            self.at += length;
            Ok(Kind::Number)
        } else {
            Err(LexError {
                at: self.at,
                message: "the number is not valid",
            })
        }
    }
}

/// The offset and kind (`{`, `%`, or `#`) of the next start marker.
fn marker(text: &str) -> Option<(usize, u8)> {
    let bytes = text.as_bytes();
    bytes
        .windows(2)
        .enumerate()
        .find_map(|(at, pair)| match pair {
            [b'{', kind @ (b'{' | b'%' | b'#')] => Some((at, *kind)),
            _ => None,
        })
}

/// The length of `{% name %}` after `{%` at the start of `text`, and what its end asks for, as
/// minijinja's `skip_basic_tag` reads it.
fn basic_tag(text: &str, name: &str, marked: bool) -> Option<(usize, Space)> {
    let mut rest = text;
    if marked {
        rest = rest.strip_prefix(['-', '+']).unwrap_or(rest);
    }
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let rest = rest.strip_prefix(name)?;
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let space = Space::of(rest.as_bytes().first().copied());
    let rest = rest.get(space.len()..).unwrap_or_default();
    rest.starts_with("%}")
        .then(|| (text.len() - rest.len() + 2, space))
}

/// The length of the name at the start of `text`: a letter or `_`, then letters, digits, and `_`.
fn identifier(text: &str) -> usize {
    text.bytes()
        .enumerate()
        .take_while(|&(at, byte)| {
            byte == b'_' || byte.is_ascii_alphabetic() || (at > 0 && byte.is_ascii_digit())
        })
        .count()
}

/// The parts of a number, as minijinja reads them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Radix,
    Integer,
    Fraction,
    Exponent,
    Sign,
}

/// The length of the number at the start of `text`, and whether it is valid.
fn number(text: &str, after_dot: bool) -> (usize, bool) {
    let bytes = text.as_bytes();
    let radix = match bytes.get(..2) {
        Some(b"0b" | b"0B") => 2,
        Some(b"0o" | b"0O") => 8,
        Some(b"0x" | b"0X") => 16,
        _ => 10,
    };
    let (prefix, mut part) = if radix == 10 {
        (0, Part::Integer)
    } else {
        (2, Part::Radix)
    };
    let digits = bytes.get(prefix..).unwrap_or_default();
    let mut length = digits
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    for &byte in digits.get(length..).unwrap_or_default() {
        part = match (byte, part) {
            (b'.', Part::Integer) if after_dot => break,
            (b'.', Part::Integer) => {
                let exponent = matches!(digits.get(length + 1), Some(b'e' | b'E'))
                    && matches!(digits.get(length + 2), Some(b'+' | b'-' | b'0'..=b'9'));
                let after = text.get(prefix + length + 1..).unwrap_or_default();
                if !exponent && identifier(after) > 0 {
                    break;
                }
                Part::Fraction
            }
            (b'E' | b'e', Part::Integer | Part::Fraction) => Part::Exponent,
            (b'+' | b'-' | b'0'..=b'9', Part::Exponent) => Part::Sign,
            (b'0'..=b'9' | b'_', part) => part,
            (b'a'..=b'f' | b'A'..=b'F', Part::Radix) if radix == 16 => Part::Radix,
            _ => break,
        };
        length += 1;
    }
    let written = digits.get(..length).unwrap_or_default();
    let plain: String = written
        .iter()
        .filter(|&&byte| byte != b'_')
        .map(|&byte| char::from(byte))
        .collect();
    let valid = written.last() != Some(&b'_')
        && if matches!(part, Part::Integer | Part::Radix) {
            u128::from_str_radix(&plain, radix).is_ok()
        } else {
            plain.parse::<f64>().is_ok()
        };
    (prefix + length, valid)
}
