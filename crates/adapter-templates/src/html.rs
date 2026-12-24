//! Where in the HTML a template is, as browsers tokenise it, and the escaper of each place (research
//! R3, data-model.md *States of escaping*).

/// Where the HTML is, between two characters of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    mode: Mode,
    /// How deep inside `<svg>` and `<math>`.
    foreign: u32,
    /// The tag being read, or the element whose text this is, in small letters.
    tag: String,
    /// Whether the tag being read is an end tag.
    end: bool,
    /// The attribute being read, in small letters.
    attribute: String,
    /// What has been read of the end of raw text, a comment, or `<!`.
    held: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Text,
    Rcdata,
    RawText,
    PlainText,
    TagOpen,
    EndTagOpen,
    Markup,
    Comment,
    Bogus,
    Cdata,
    TagName,
    BeforeName,
    Name,
    AfterName,
    BeforeValue,
    Value { quote: char, start: bool },
    Unquoted,
    AfterValue,
    SelfClosing,
}

/// What an output at a place gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Text, which the engine's formatter escapes.
    Text,
    /// The escaper, a filter of the engine.
    Escaped(&'static str),
    /// CSS, where only what the filter `css` writes is safe: why, for any other output.
    Css(&'static str),
    /// No escaper is safe here: why, and what to do instead.
    Refused(&'static str, &'static str),
}

/// What an attribute holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    Plain,
    Url,
    Srcset,
    Css,
    Script,
}

/// Attributes that hold an address.
const URLS: [&str; 10] = [
    "href",
    "src",
    "action",
    "formaction",
    "cite",
    "poster",
    "data",
    "background",
    "ping",
    "xlink:href",
];

/// Elements whose text is raw: nothing in it is markup, and nothing can be escaped in it.
const RAW: [&str; 7] = [
    "script", "style", "xmp", "iframe", "noembed", "noframes", "noscript",
];

impl State {
    /// The text of an HTML document, outside every element.
    pub(crate) const fn text() -> Self {
        Self {
            mode: Mode::Text,
            foreign: 0,
            tag: String::new(),
            end: false,
            attribute: String::new(),
            held: String::new(),
        }
    }

    /// Reads `text`.
    pub(crate) fn feed(&mut self, text: &str) {
        text.chars().for_each(|character| self.step(character));
    }

    /// This state, as it is between two template tags: an attribute name that has ended is no
    /// different from the space before the next one.
    pub(crate) fn normalize(&mut self) {
        if matches!(self.mode, Mode::Name | Mode::AfterName | Mode::AfterValue) {
            self.mode = Mode::BeforeName;
            self.attribute.clear();
        }
        if self.mode == Mode::Text {
            self.tag.clear();
            self.end = false;
            self.attribute.clear();
            self.held.clear();
        }
    }

    /// The state that two ways through a template that meet here lead to, if they agree: the parts
    /// of an address join as its later part, whose escaper is safe at its start too.
    pub(crate) fn join(&self, other: &Self) -> Option<Self> {
        let (mut first, mut second) = (self.clone(), other.clone());
        first.normalize();
        second.normalize();
        if let (Mode::Value { start: true, .. }, Mode::Value { start: false, .. }) =
            (first.mode, second.mode)
        {
            first.after_output();
        }
        if let (Mode::Value { start: false, .. }, Mode::Value { start: true, .. }) =
            (first.mode, second.mode)
        {
            second.after_output();
        }
        (first == second).then_some(first)
    }

    /// Whether this is text of HTML, outside `<svg>` and `<math>`, where a partial may be included.
    pub(crate) fn is_text(&self) -> bool {
        let mut normal = self.clone();
        normal.normalize();
        normal == Self::text()
    }

    /// What an output gets here.
    pub(crate) fn place(&self) -> Place {
        match self.mode {
            Mode::Text if self.foreign == 0 => Place::Text,
            Mode::Text | Mode::Rcdata => Place::Escaped("__rcdata"),
            Mode::Value { start, .. } => match holds(&self.tag, &self.attribute) {
                Holds::Plain => Place::Escaped("__attr"),
                Holds::Url if start => Place::Escaped("__url_start"),
                Holds::Url => Place::Escaped("__url_part"),
                Holds::Srcset => Place::Escaped("__srcset"),
                Holds::Css => Place::Css("a value in `style` is not escaped safely"),
                Holds::Script => Place::Refused(
                    "a value in an event attribute (`on…`), `srcdoc`, or an animation is not escaped safely",
                    "put the value in a `data-` attribute and read it from a script, or use a class",
                ),
            },
            Mode::RawText if self.tag == "script" => Place::Refused(
                "a value inside `<script>` is not escaped safely",
                "put the value in a `data-` attribute and read it from the script",
            ),
            // After `</sty` a value would decide whether the element ends.
            Mode::RawText if self.tag == "style" && self.held.is_empty() => {
                Place::Css("a value inside `<style>` is not escaped safely")
            }
            Mode::RawText if self.tag == "style" => Place::Refused(
                "a value after `<` inside `<style>` is not escaped safely",
                "write the end tag `</style>` in one piece, and no other `<` before a value",
            ),
            Mode::RawText | Mode::PlainText => Place::Refused(
                "a value inside an element whose text is raw, such as `<noscript>` or `<iframe>`, is not escaped safely",
                "move the value out of the element",
            ),
            Mode::Markup | Mode::Comment | Mode::Bogus | Mode::Cdata => Place::Refused(
                "a value inside an HTML comment, `<!DOCTYPE>`, or CDATA is not escaped safely",
                "move the value out of it, or use a template comment `{# … #}`",
            ),
            Mode::BeforeValue | Mode::Unquoted => Place::Refused(
                "a value in an attribute without quotes is not escaped safely",
                "put quotes around the value: `name=\"{{ value }}\"`",
            ),
            _ => Place::Refused(
                "a value in the name of a tag or an attribute is not escaped safely",
                "write the names in the template, and the value in quotes: `name=\"{{ value }}\"`",
            ),
        }
    }

    /// The state after an output: an address that has begun is past its start.
    pub(crate) fn after_output(&mut self) {
        if let Mode::Value { quote, .. } = self.mode {
            self.mode = Mode::Value {
                quote,
                start: false,
            };
        }
    }

    fn step(&mut self, character: char) {
        let space = matches!(character, '\t' | '\n' | '\u{c}' | '\r' | ' ');
        let lower = character.to_ascii_lowercase();
        match self.mode {
            Mode::Text if character == '<' => self.mode = Mode::TagOpen,
            Mode::Rcdata | Mode::RawText => self.raw(character, space),
            Mode::TagOpen => match character {
                'a'..='z' | 'A'..='Z' => self.begin_tag(false, lower),
                '!' => self.mode = Mode::Markup,
                '/' => self.mode = Mode::EndTagOpen,
                '?' => self.mode = Mode::Bogus,
                _ => {
                    self.mode = Mode::Text;
                    self.step(character);
                }
            },
            Mode::EndTagOpen => match character {
                'a'..='z' | 'A'..='Z' => self.begin_tag(true, lower),
                '>' => self.mode = Mode::Text,
                _ => self.mode = Mode::Bogus,
            },
            Mode::Markup => self.markup(character),
            Mode::Comment => self.comment(character),
            Mode::Bogus if character == '>' => self.mode = Mode::Text,
            Mode::Cdata => {
                self.hold(character, 3);
                if self.held == "]]>" {
                    self.leave_markup();
                }
            }
            Mode::TagName => match character {
                _ if space => self.mode = Mode::BeforeName,
                '/' => self.mode = Mode::SelfClosing,
                '>' => self.emit(false),
                _ => self.tag.push(lower),
            },
            Mode::BeforeName | Mode::AfterName => match character {
                _ if space => {}
                '/' => self.mode = Mode::SelfClosing,
                '>' => self.emit(false),
                '=' if self.mode == Mode::AfterName => self.mode = Mode::BeforeValue,
                _ => {
                    self.mode = Mode::Name;
                    self.attribute = lower.to_string();
                }
            },
            Mode::Name => match character {
                _ if space => self.mode = Mode::AfterName,
                '/' => self.mode = Mode::SelfClosing,
                '=' => self.mode = Mode::BeforeValue,
                '>' => self.emit(false),
                _ => self.attribute.push(lower),
            },
            Mode::BeforeValue => match character {
                _ if space => {}
                '"' | '\'' => {
                    self.mode = Mode::Value {
                        quote: character,
                        start: true,
                    }
                }
                '>' => self.emit(false),
                _ => self.mode = Mode::Unquoted,
            },
            Mode::Value { quote, .. } if character == quote => self.mode = Mode::AfterValue,
            Mode::Value { .. } if character > ' ' => self.after_output(),
            Mode::Text | Mode::PlainText | Mode::Bogus | Mode::Value { .. } => {}
            Mode::Unquoted => match character {
                _ if space => self.mode = Mode::BeforeName,
                '>' => self.emit(false),
                _ => {}
            },
            Mode::AfterValue | Mode::SelfClosing => match character {
                '>' => self.emit(self.mode == Mode::SelfClosing),
                _ if space => self.mode = Mode::BeforeName,
                '/' => self.mode = Mode::SelfClosing,
                _ => {
                    self.mode = Mode::BeforeName;
                    self.step(character);
                }
            },
        }
    }

    fn begin_tag(&mut self, end: bool, first: char) {
        self.mode = Mode::TagName;
        self.end = end;
        self.tag = first.to_string();
    }

    /// Keeps the last `most` characters read.
    fn hold(&mut self, character: char, most: usize) {
        self.held.push(character);
        while self.held.chars().count() > most {
            self.held.remove(0);
        }
    }

    fn leave_markup(&mut self) {
        self.held.clear();
        self.mode = Mode::Text;
    }

    /// After `<!`: a comment, CDATA inside `<svg>` or `<math>`, or a declaration such as `<!DOCTYPE>`.
    fn markup(&mut self, character: char) {
        self.held.push(character);
        if self.held == "--" {
            "^".clone_into(&mut self.held);
            self.mode = Mode::Comment;
        } else if self.foreign > 0 && self.held == "[CDATA[" {
            self.held.clear();
            self.mode = Mode::Cdata;
        } else if !("--".starts_with(&self.held)
            || (self.foreign > 0 && "[CDATA[".starts_with(&self.held)))
        {
            self.held.clear();
            self.mode = Mode::Bogus;
            self.step(character);
        }
    }

    /// Inside `<!--`, which ends at `-->` or `--!>`, or at once with `<!-->` and `<!--->`.
    fn comment(&mut self, character: char) {
        let begun = self.held.starts_with('^');
        self.hold(character, 4);
        let ended = self.held.ends_with("-->") || self.held.ends_with("--!>");
        let abrupt = begun && (self.held == "^>" || self.held == "^->");
        if ended || abrupt {
            self.leave_markup();
        }
    }

    /// Inside an element whose text is raw or RCDATA, which only its end tag ends.
    fn raw(&mut self, character: char, space: bool) {
        let target = format!("</{}", self.tag);
        if self.held == target && (space || character == '/' || character == '>') {
            self.held.clear();
            self.mode = Mode::TagName;
            self.end = true;
            self.step(character);
            return;
        }
        self.held.push(character.to_ascii_lowercase());
        if !target.starts_with(&self.held) {
            self.held.clear();
            if character == '<' {
                self.held.push('<');
            }
        }
    }

    /// The end of a tag; `closed` when it ends with `/>`.
    fn emit(&mut self, closed: bool) {
        let tag = std::mem::take(&mut self.tag);
        self.attribute.clear();
        self.held.clear();
        self.mode = Mode::Text;
        let embedded = tag == "svg" || tag == "math";
        if self.end {
            if embedded && self.foreign > 0 {
                self.foreign -= 1;
            }
            return;
        }
        if closed && (self.foreign > 0 || embedded) {
            return;
        }
        if embedded {
            self.foreign += 1;
            return;
        }
        let raw = if self.foreign == 0 {
            RAW.contains(&tag.as_str())
        } else {
            tag == "script" || tag == "style"
        };
        if raw {
            self.mode = Mode::RawText;
        } else if self.foreign == 0 && (tag == "title" || tag == "textarea") {
            self.mode = Mode::Rcdata;
        } else if self.foreign == 0 && tag == "plaintext" {
            self.mode = Mode::PlainText;
        }
        if self.mode != Mode::Text {
            self.tag = tag;
        }
    }
}

/// What the attribute `attribute` of the element `tag` holds.
fn holds(tag: &str, attribute: &str) -> Holds {
    let animation = tag.starts_with("animate") || tag == "set";
    if attribute.starts_with("on")
        || attribute == "srcdoc"
        || (animation && ["values", "to", "from", "by", "attributename"].contains(&attribute))
    {
        Holds::Script
    } else if attribute == "style" {
        Holds::Css
    } else if URLS.contains(&attribute) {
        Holds::Url
    } else if attribute == "srcset" || attribute == "imagesrcset" {
        Holds::Srcset
    } else {
        Holds::Plain
    }
}
