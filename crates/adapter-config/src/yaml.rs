//! YAML front matter to a format-neutral [`Node`] tree with positions, limited to the part of
//! YAML that means the same as TOML (specs/009-posts-and-pages research R2).

use std::borrow::Cow;
use std::collections::BTreeSet;

use application::configuration::{Key, Node, Position, Value};
use domain::content::WrittenDate;
use saphyr_parser::{Event, Marker, Parser, ScalarStyle, Tag};

/// The most collections one may be nested in another, the top one included.
pub const MAX_YAML_DEPTH: usize = 16;

/// The most characters of a key quoted in a message.
const QUOTED_KEY: usize = 60;

/// Parses `text` as YAML front matter.
///
/// Plain values are typed as TOML would type them: `true` and `false` are booleans, whole numbers
/// are integers, decimal numbers are floats, dates and times in TOML's forms are date-times, and
/// an empty value, `~`, or `null` is [`Value::Nothing`]. Every other value is text, so `no` and
/// `yes` stay text. Keys of each mapping are in file order. Empty text is an empty table.
///
/// # Errors
///
/// Every error found, in position order: anchors, aliases, tags, merge keys, duplicate keys,
/// keys that are not text, further documents, malformed dates, and nesting deeper than
/// [`MAX_YAML_DEPTH`]. A syntax error, a key that is not text, a further document, or nesting
/// too deep ends reading, so later errors are not reported.
pub fn parse_yaml(text: &str) -> Result<Node, Vec<(Position, String)>> {
    let mut builder = Builder::default();
    for event in Parser::new_from_str(text) {
        let stop = match event {
            Ok((event, span)) => builder.event(event, &span.start),
            Err(error) => {
                builder.error(error.marker(), error.info().to_owned());
                true
            }
        };
        if stop {
            break;
        }
    }
    builder.finish()
}

/// A collection being read.
enum Frame {
    Map {
        position: Position,
        entries: Vec<(Key, Node)>,
        key: Option<(Key, bool)>,
        seen: BTreeSet<String>,
    },
    Seq {
        position: Position,
        items: Vec<Node>,
    },
}

impl Frame {
    /// The finished collection.
    fn into_node(self) -> Node {
        match self {
            Self::Map {
                position, entries, ..
            } => Node {
                position,
                value: Value::Table(entries),
            },
            Self::Seq { position, items } => Node {
                position,
                value: Value::Array(items),
            },
        }
    }
}

/// The tree read so far.
#[derive(Default)]
struct Builder {
    stack: Vec<Frame>,
    root: Option<Node>,
    documents: usize,
    errors: Vec<(Position, String)>,
}

impl Builder {
    /// Takes one event; `true` when reading must stop.
    fn event(&mut self, event: Event<'_>, at: &Marker) -> bool {
        let position = position(at);
        match event {
            Event::DocumentStart(_) => {
                self.documents += 1;
                if self.documents > 1 {
                    self.errors.push((
                        position,
                        "only one YAML document is allowed in front matter".to_owned(),
                    ));
                    return true;
                }
                false
            }
            Event::Alias(_) => {
                self.errors.push((
                    position,
                    "aliases (`*`) are not allowed; write the value where it is used".to_owned(),
                ));
                self.place(
                    Node {
                        position,
                        value: Value::Nothing,
                    },
                    None,
                )
            }
            Event::Scalar(text, style, anchor, tag) => {
                self.marks(position, anchor, tag.as_ref());
                let value = self.scalar(&text, style, position);
                let key = self.expects_key().then(|| text.into_owned());
                let node = Node { position, value };
                self.place(node, key.map(|text| (text, style)))
            }
            Event::MappingStart(anchor, tag) | Event::SequenceStart(anchor, tag)
                if self.expects_key() =>
            {
                self.marks(position, anchor, tag.as_ref());
                self.errors.push((
                    position,
                    "keys must be text, not lists or mappings".to_owned(),
                ));
                true
            }
            Event::MappingStart(anchor, tag) => {
                self.marks(position, anchor, tag.as_ref());
                self.open(Frame::Map {
                    position,
                    entries: Vec::new(),
                    key: None,
                    seen: BTreeSet::new(),
                })
            }
            Event::SequenceStart(anchor, tag) => {
                self.marks(position, anchor, tag.as_ref());
                self.open(Frame::Seq {
                    position,
                    items: Vec::new(),
                })
            }
            Event::MappingEnd | Event::SequenceEnd => self
                .stack
                .pop()
                .map(Frame::into_node)
                .is_some_and(|node| self.place(node, None)),
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => false,
        }
    }

    /// Records an error at `at`.
    fn error(&mut self, at: &Marker, message: String) {
        self.errors.push((position(at), message));
    }

    /// Refuses an anchor or a tag on the value at `position`.
    fn marks(&mut self, position: Position, anchor: usize, tag: Option<&Cow<'_, Tag>>) {
        if anchor != 0 {
            self.errors.push((
                position,
                "anchors (`&`) are not allowed; write the value where it is used".to_owned(),
            ));
        }
        if tag.is_some() {
            self.errors.push((
                position,
                "tags (`!`) are not allowed; write the value without one".to_owned(),
            ));
        }
    }

    /// Whether the next value is a key.
    fn expects_key(&self) -> bool {
        matches!(self.stack.last(), Some(Frame::Map { key: None, .. }))
    }

    /// Opens a collection, unless that nests too deep.
    fn open(&mut self, frame: Frame) -> bool {
        let position = match &frame {
            Frame::Map { position, .. } | Frame::Seq { position, .. } => *position,
        };
        if self.stack.len() >= MAX_YAML_DEPTH {
            self.errors.push((
                position,
                format!("collections are nested more than {MAX_YAML_DEPTH} levels deep"),
            ));
            return true;
        }
        self.stack.push(frame);
        false
    }

    /// Puts a finished value where it belongs: the root, a list, or a mapping's key or value.
    /// `key` is the scalar's text and style, when the value is a key.
    fn place(&mut self, node: Node, key: Option<(String, ScalarStyle)>) -> bool {
        let mut errors = Vec::new();
        match self.stack.last_mut() {
            None => self.root = Some(node),
            Some(Frame::Seq { items, .. }) => items.push(node),
            Some(Frame::Map {
                entries,
                key: slot,
                seen,
                ..
            }) => match (slot.take(), key) {
                (None, Some((name, style))) => {
                    let position = node.position;
                    let merge = style == ScalarStyle::Plain && name == "<<";
                    let keep = if merge {
                        errors.push((
                            position,
                            "merge keys (`<<`) are not allowed; write the keys themselves"
                                .to_owned(),
                        ));
                        false
                    } else if seen.insert(name.clone()) {
                        true
                    } else {
                        errors.push((position, format!("duplicate key `{}`", shown(&name))));
                        false
                    };
                    *slot = Some((Key { name, position }, keep));
                }
                (Some((key, keep)), _) => {
                    let node = match node.value {
                        Value::Nothing if node.position >= key.position => Node {
                            position: key.position,
                            value: Value::Nothing,
                        },
                        _ => node,
                    };
                    if keep {
                        entries.push((key, node));
                    }
                }
                (None, None) => {}
            },
        }
        self.errors.extend(errors);
        false
    }

    /// The value of a scalar: typed when plain, else text.
    fn scalar(&mut self, text: &str, style: ScalarStyle, position: Position) -> Value {
        if style != ScalarStyle::Plain {
            return Value::String(text.to_owned());
        }
        match text {
            "" | "~" | "null" => Value::Nothing,
            "true" => Value::Boolean(true),
            "false" => Value::Boolean(false),
            _ => number(text).unwrap_or_else(|| match date_time(text) {
                Some(true) => Value::DateTime(text.to_owned()),
                Some(false) => {
                    self.errors.push((
                        position,
                        "invalid date-time; write a date such as 2026-12-17 or 2026-12-17T09:30:00"
                            .to_owned(),
                    ));
                    Value::Nothing
                }
                None => Value::String(text.to_owned()),
            }),
        }
    }

    /// The tree, or every error found.
    fn finish(mut self) -> Result<Node, Vec<(Position, String)>> {
        if self.errors.is_empty() {
            Ok(self.root.unwrap_or(Node {
                position: Position::new(1, 1),
                value: Value::Table(Vec::new()),
            }))
        } else {
            self.errors.sort_by_key(|(position, _)| *position);
            Err(self.errors)
        }
    }
}

/// The 1-based position of `marker`, whose column counts characters from 0.
fn position(marker: &Marker) -> Position {
    let saturate = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    Position::new(
        saturate(marker.line()),
        saturate(marker.col()).saturating_add(1),
    )
}

/// A whole or decimal number, if `text` is one.
fn number(text: &str) -> Option<Value> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let numeric = !unsigned.is_empty()
        && unsigned.bytes().any(|b| b.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b));
    if !numeric {
        return None;
    }
    let float = text.parse::<f64>().ok().map(Value::Float);
    if unsigned.bytes().all(|b| b.is_ascii_digit()) {
        text.parse::<i64>().ok().map(Value::Integer).or(float)
    } else {
        float
    }
}

/// Whether `text` is shaped like a TOML date or time (`Some`), and then whether it is a valid
/// one (`true`).
fn date_time(text: &str) -> Option<bool> {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let byte = |at: usize| bytes.get(at).copied();
    let date = (0..4).all(digit)
        && byte(4) == Some(b'-')
        && digit(5)
        && digit(6)
        && byte(7) == Some(b'-')
        && digit(8)
        && digit(9)
        && (bytes.len() == 10 || (matches!(byte(10), Some(b'T' | b't' | b' ')) && digit(11)));
    let time = digit(0) && digit(1) && byte(2) == Some(b':') && digit(3) && digit(4);
    if date {
        Some(WrittenDate::parse(text).is_ok())
    } else if time {
        let local = format!("2000-01-01T{text}");
        Some(
            WrittenDate::parse(&local)
                .is_ok_and(|d| d.to_string().len() >= 19 && !text.contains(['Z', 'z', '+', '-'])),
        )
    } else {
        None
    }
}

/// `name` as a message may quote it: at most 60 characters, control characters escaped.
fn shown(name: &str) -> String {
    let mut shown: String = name
        .chars()
        .take(QUOTED_KEY)
        .flat_map(|c| {
            let escaped: Vec<char> = if c.is_control() {
                c.escape_unicode().collect()
            } else {
                vec![c]
            };
            escaped
        })
        .collect();
    if name.chars().nth(QUOTED_KEY).is_some() {
        shown.push('…');
    }
    shown
}
