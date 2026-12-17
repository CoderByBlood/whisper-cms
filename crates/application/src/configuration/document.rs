//! Parsed configuration files, independent of their format (research R1).

use std::path::PathBuf;

/// A place in a file: 1-based line and column, the column counting characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, in characters.
    pub column: u32,
}

impl Position {
    /// The position at `line` and `column`.
    #[must_use]
    pub const fn new(line: u32, column: u32) -> Self {
        Self { line, column }
    }

    /// The position of byte `offset` of `text`. An offset inside a character counts as that
    /// character; one past the end is the position after the last character.
    ///
    /// ```
    /// # use application::configuration::Position;
    /// assert_eq!(Position::at("ab\ncé d", 6), Position::new(2, 3));
    /// ```
    #[must_use]
    pub fn at(text: &str, offset: usize) -> Self {
        let before: String = text
            .char_indices()
            .take_while(|(index, c)| index + c.len_utf8() <= offset)
            .map(|(_, c)| c)
            .collect();
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |last| last.chars().count())
            + 1;
        Self::new(
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(column).unwrap_or(u32::MAX),
        )
    }
}

/// A value in a parsed file, and where it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Where the value starts.
    pub position: Position,
    /// The value.
    pub value: Value,
}

/// The kinds of value a configuration file or front matter can hold.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text.
    String(String),
    /// A whole number.
    Integer(i64),
    /// A floating-point number.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// A date, time, or both, as written.
    DateTime(String),
    /// A list of values.
    Array(Vec<Node>),
    /// Keys and their values, in file order.
    Table(Vec<(Key, Node)>),
    /// No value: what YAML gives for an empty value, `~`, or `null`. No setting or field takes it.
    Nothing,
}

impl Value {
    /// The kind's name, with an article, for messages: `a string`, `an integer`, and so on.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::String(_) => "a string",
            Self::Integer(_) => "an integer",
            Self::Float(_) => "a floating-point number",
            Self::Boolean(_) => "a boolean",
            Self::DateTime(_) => "a date-time",
            Self::Array(_) => "an array",
            Self::Table(_) => "a table",
            Self::Nothing => "an empty value",
        }
    }
}

/// A key in a table, and where it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// The key.
    pub name: String,
    /// Where the key is written.
    pub position: Position,
}

/// A parsed file and where it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFile {
    /// The file's path.
    pub path: PathBuf,
    /// The file's top-level table.
    pub root: Node,
}
