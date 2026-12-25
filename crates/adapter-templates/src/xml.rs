//! Where in an XML document a template is, and which of these places a value may stand in
//! (specs/031-feeds research R6). Whether the document is well formed is not looked at here: a
//! finished feed is checked as a whole. Every value is escaped alike in text and in quotes, so a
//! document that this reader misunderstood cannot get an element from a value either.

use crate::html::Place;

/// The escaper of XML.
const ESCAPER: &str = "__xml";

/// Where a document is, between two characters of a template.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    mode: Mode,
    /// What has been read of `<!--` or `<![CDATA[`, and of the end of what they begin.
    held: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Text,
    /// After `<`, and in the name of an element.
    Name,
    /// In a tag, between its attributes and in their names.
    Tag,
    /// In the value of an attribute.
    Value(char),
    /// After `<!`.
    Markup,
    /// In a comment, CDATA, or an instruction, until what ends it.
    Until(&'static str),
    /// In another declaration, such as a document type.
    Declaration,
}

/// What begins after `<!`, with what ends it.
const SECTIONS: [(&str, &str); 2] = [("--", "-->"), ("[CDATA[", "]]>")];

impl State {
    /// Reads `text`.
    pub(crate) fn feed(&mut self, text: &str) {
        text.chars().for_each(|character| self.step(character));
    }

    /// Whether this is text, where a partial may be included.
    pub(crate) fn is_text(&self) -> bool {
        self.mode == Mode::Text
    }

    /// What an output gets here.
    pub(crate) fn place(&self) -> Place {
        match self.mode {
            Mode::Text | Mode::Value(_) => Place::Escaped(ESCAPER),
            Mode::Name | Mode::Tag => Place::Refused(
                "a value in the name of an element or an attribute, or outside quotes, is not escaped safely",
                "write the names in the template, and the value in quotes: `name=\"{{ value }}\"`",
            ),
            Mode::Markup | Mode::Until(_) | Mode::Declaration => Place::Refused(
                "a value inside a comment, CDATA, an instruction, or a declaration is not escaped safely",
                "write the value as text, which needs no CDATA: every value is escaped",
            ),
        }
    }

    fn step(&mut self, character: char) {
        match self.mode {
            Mode::Text if character == '<' => self.mode = Mode::Name,
            Mode::Name | Mode::Tag => match character {
                '!' if self.mode == Mode::Name => self.mode = Mode::Markup,
                '?' if self.mode == Mode::Name => self.mode = Mode::Until("?>"),
                '>' => self.mode = Mode::Text,
                '"' | '\'' => self.mode = Mode::Value(character),
                _ if character.is_ascii_whitespace() => self.mode = Mode::Tag,
                _ => {}
            },
            Mode::Value(quote) if character == quote => self.mode = Mode::Tag,
            Mode::Markup => self.markup(character),
            Mode::Until(end) => {
                self.held.push(character);
                if self.held.ends_with(end) {
                    self.enter(Mode::Text);
                }
                // Only the last characters can begin the end.
                while self.held.chars().count() >= end.len() {
                    self.held.remove(0);
                }
            }
            Mode::Declaration if character == '>' => self.mode = Mode::Text,
            Mode::Text | Mode::Value(_) | Mode::Declaration => {}
        }
    }

    fn enter(&mut self, mode: Mode) {
        self.held.clear();
        self.mode = mode;
    }

    /// After `<!`: a comment, CDATA, or another declaration.
    fn markup(&mut self, character: char) {
        self.held.push(character);
        let section = SECTIONS
            .into_iter()
            .find(|(begin, _)| begin.starts_with(&self.held));
        match section {
            Some((begin, end)) if begin == self.held => self.enter(Mode::Until(end)),
            Some(_) => {}
            None => {
                self.enter(Mode::Declaration);
                self.step(character);
            }
        }
    }
}
