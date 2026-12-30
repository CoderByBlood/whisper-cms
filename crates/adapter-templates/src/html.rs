//! Where in the HTML a template is, as browsers tokenise it, and the escaper of each place (research
//! R3, data-model.md *States of escaping*; specs/089-page-feed-repairs data-model.md *State of the guard*).

mod address;
mod holds;
mod part;
mod script;

use address::{Address, At};
use holds::{Holds, holds};
use part::Part;
use script::Script;

/// Where the HTML is, between two characters of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    mode: Mode,
    /// The drawing, formula, choice, or set of frames that this is in, if any.
    part: Option<Part>,
    /// The tag being read, or the element whose text this is, in small letters.
    tag: String,
    /// Whether the tag being read is an end tag.
    end: bool,
    /// The attribute being read, in small letters.
    attribute: String,
    /// What has been read of the end of raw text, a comment, or `<!`.
    held: String,
    /// How far the script is whose text this is.
    script: Script,
    /// What the attribute whose value this is holds.
    holds: Holds,
    /// The address in the value of an attribute, if it holds one.
    address: Address,
    /// The start of the value of an `http-equiv`, in small letters; `None` when a value or a reference is in it.
    equiv: Option<String>,
    /// Whether the tag is a `<meta>` that is or can be a refresh, and whether its `content` has a value.
    refresh: (bool, bool),
    /// What browsers read in different ways, once this is after it.
    doubt: Option<Doubt>,
}

/// What browsers read in different ways, and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Doubt {
    pub(crate) cause: Cause,
    pub(crate) line: u32,
    /// The template that it is in.
    pub(crate) template: String,
}

/// What browsers read in different ways inside `<svg>`, `<math>`, `<select>`, and `<frameset>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// `<title/>`, or another whose content is text elsewhere.
    Closed,
    /// `<![CDATA[`.
    Cdata,
    /// A `<` in the content of such an element.
    Less,
    /// `<plaintext>`.
    Plaintext,
}

impl Cause {
    /// What it is, for a problem, and what to write instead.
    pub(crate) const fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Closed => (
                "an element such as `<title/>` or `<script/>` that ends at once",
                "write `<title></title>` instead of `<title/>`",
            ),
            Self::Cdata => ("`<![CDATA[`", "leave out CDATA, and write the text itself"),
            Self::Less => (
                "a `<` inside an element such as `<title>`, `<style>`, or `<script>`",
                "write no `<` in the element, or move the element out of the `<svg>`, `<math>`, or `<select>`",
            ),
            Self::Plaintext => ("`<plaintext>`", "leave out `<plaintext>`"),
        }
    }
}

/// What is wrong at a character of a template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// What comes after a name that a branch began or ended would be part of the name, or give it a value.
    Name,
    /// A `:` after a value that can be the start of an address.
    Colon,
    /// A character reference there.
    Reference,
    /// A `<meta>` that can be a refresh has a value in its `content`.
    Refresh,
    /// What follows is read in different ways.
    Doubt(Cause),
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
    TagName,
    BeforeName,
    Name,
    AfterName,
    /// Where a branch began or ended right after a name: the name must end here.
    NameEnds,
    /// Where one did after a name and a space: no `=` may follow.
    NameEnded,
    BeforeValue,
    Value(char),
    Unquoted,
    AfterValue,
    SelfClosing,
    /// After what browsers read in different ways.
    Doubtful,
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

/// Elements whose text is raw: nothing in it is markup, and nothing can be escaped in it.
const RAW: [&str; 7] = [
    "script", "style", "xmp", "iframe", "noembed", "noframes", "noscript",
];

/// Whether the content of the element `tag` of HTML is text and no tags.
fn textual(tag: &str) -> bool {
    RAW.contains(&tag) || ["title", "textarea", "plaintext"].contains(&tag)
}

impl State {
    /// The text of an HTML document, outside every element.
    pub(crate) const fn text() -> Self {
        Self {
            mode: Mode::Text,
            part: None,
            tag: String::new(),
            end: false,
            attribute: String::new(),
            held: String::new(),
            script: Script::Plain,
            holds: Holds::Plain,
            address: Address::start(),
            equiv: Some(String::new()),
            refresh: (false, false),
            doubt: None,
        }
    }

    /// Text where browsers may read some things in different ways, so that only what they agree on is accepted.
    pub(crate) fn both() -> Self {
        Self {
            part: Some(Part::Loose(0)),
            ..Self::text()
        }
    }

    /// Reads `text`, and gives what is wrong in it, each with its offset. After a [`Fault::Doubt`], nothing
    /// more is read.
    pub(crate) fn feed(&mut self, text: &str) -> Vec<(usize, Fault)> {
        text.char_indices()
            .filter_map(|(at, character)| self.step(character).map(|fault| (at, fault)))
            .collect()
    }

    /// This state, as it is where a branch, a loop, or a block begins or ends: a name must end there, and what
    /// no longer matters is forgotten.
    pub(crate) fn branch(&mut self) {
        self.mode = match self.mode {
            Mode::Name => Mode::NameEnds,
            Mode::AfterName => Mode::NameEnded,
            Mode::AfterValue => Mode::BeforeName,
            mode => mode,
        };
        if matches!(
            self.mode,
            Mode::BeforeName | Mode::NameEnds | Mode::NameEnded | Mode::Text | Mode::SelfClosing
        ) {
            self.attribute.clear();
            self.held.clear();
        }
        if self.mode == Mode::Text {
            self.tag.clear();
            self.end = false;
        }
    }

    /// This state, as it is at the start of a block, which other templates can fill.
    pub(crate) fn begin(&mut self) {
        self.branch();
        if self.mode == Mode::BeforeName {
            self.mode = Mode::NameEnded;
        }
        if matches!(&self.address.at, At::Start(letters) if !letters.is_empty()) {
            self.address.at = At::Open;
        }
    }

    /// This state, as it is after a block, or after a round of a loop: what is in it may end with a name.
    pub(crate) fn after(&mut self) {
        self.begin();
        if self.mode == Mode::NameEnded {
            self.mode = Mode::NameEnds;
        }
    }

    /// The state that two ways through a template that meet here lead to, if they agree: of names and
    /// addresses, the one that permits less.
    pub(crate) fn join(&self, other: &Self) -> Option<Self> {
        let (mut first, mut second) = (self.clone(), other.clone());
        first.branch();
        second.branch();
        if let Some(doubtful) = [&first, &second]
            .into_iter()
            .find(|one| one.doubt.is_some())
        {
            return Some(doubtful.clone());
        }
        let between = [Mode::BeforeName, Mode::NameEnded, Mode::NameEnds];
        let strict = |mode| between.iter().position(|one| *one == mode);
        if let Some((one, another)) = strict(first.mode).zip(strict(second.mode)) {
            let mode = if one < another {
                second.mode
            } else {
                first.mode
            };
            (first.mode, second.mode) = (mode, mode);
        }
        if first.part != second.part {
            first.part = Some(Part::either(first.part.as_ref(), second.part.as_ref())?);
        }
        first.address = first.address.join(&second.address)?;
        first.equiv = first
            .equiv
            .filter(|equiv| second.equiv.as_ref() == Some(equiv));
        first.refresh.0 |= second.refresh.0;
        first.refresh.1 |= second.refresh.1;
        let joined = Self {
            part: first.part.clone(),
            address: first.address.clone(),
            equiv: first.equiv.clone(),
            refresh: first.refresh,
            ..second
        };
        (first == joined).then_some(first)
    }

    /// Whether what was checked from this state on is safe at `other` too.
    fn covers(&self, other: &Self) -> bool {
        self.join(other).as_ref() == Some(self)
    }

    /// Whether this is text of HTML, outside every part that browsers may read in different ways, where a
    /// partial may be included.
    pub(crate) fn is_text(&self) -> bool {
        Self::text().covers(self)
    }

    /// Whether this is text of HTML that browsers may read in different ways, outside drawings and formulas:
    /// a partial that is the same in every reading may be included.
    pub(crate) fn is_both(&self) -> bool {
        self.mode == Mode::Text && self.part.as_ref().is_some_and(|part| part.drawings() == 0)
    }

    /// What browsers read in different ways before this, if there is anything.
    pub(crate) const fn doubt(&self) -> Option<&Doubt> {
        self.doubt.as_ref()
    }

    /// Reads nothing more, as what follows is in doubt.
    pub(crate) fn doubted(&mut self, doubt: Doubt) {
        *self = Self {
            mode: Mode::Doubtful,
            doubt: Some(doubt),
            ..Self::text()
        };
    }

    /// What an output gets here.
    pub(crate) fn place(&self) -> Place {
        match self.mode {
            Mode::Text if self.part.as_ref().is_none_or(|part| part.drawings() == 0) => Place::Text,
            Mode::Text => Place::Escaped("__rcdata"),
            // After `</tit` a value would decide whether the element ends.
            Mode::Rcdata if self.held.is_empty() => Place::Escaped("__rcdata"),
            Mode::Rcdata => Place::Refused(
                "a value after `<` inside `<title>` or `<textarea>` is not escaped safely",
                "write the end tag in one piece, and `&lt;` for any other `<` before a value",
            ),
            Mode::Value(_) => self.value(),
            Mode::RawText if self.tag == "script" => Place::Refused(
                "a value inside `<script>` is not escaped safely",
                "put the value in a `data-` attribute and read it from the script",
            ),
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
            Mode::Markup | Mode::Comment | Mode::Bogus => Place::Refused(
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

    /// What an output gets in the value of an attribute.
    fn value(&self) -> Place {
        match self.holds {
            Holds::Plain if self.refresh.0 && self.attribute == "content" => Place::Refused(
                "a value in a `<meta>` that is or can be a refresh is not escaped safely",
                "let the handler answer with a redirect, or write the whole `content` in the template",
            ),
            Holds::Plain => Place::Escaped("__attr"),
            Holds::Css => Place::Css("a value in `style` is not escaped safely"),
            Holds::Script => Place::Refused(
                "a value in an event attribute (`on…`), `srcdoc`, or an animation is not escaped safely",
                "put the value in a `data-` attribute and read it from a script, or use a class",
            ),
            Holds::Htmx => Place::Refused(
                "a value in an attribute that HTMX runs is not escaped safely",
                "put the value in a hidden field that `hx-include` names, or in the address; instead of `hx-sse` and `hx-ws`, write `sse-connect` and `ws-connect`",
            ),
            Holds::Url | Holds::Srcset if self.address.refers() => Place::Refused(
                "a value next to a character reference in an address is not escaped safely",
                "give the whole address as one value, or write `&amp;` for a `&`",
            ),
            Holds::Url | Holds::Srcset => match &self.address.at {
                At::Forbidden => Place::Refused(
                    "a value in an address whose scheme is not permitted is not escaped safely",
                    "use `http:`, `https:`, `mailto:`, or `tel:`, or an address without a scheme",
                ),
                At::Start(letters) if self.holds == Holds::Url && letters.is_empty() => {
                    Place::Escaped("__url_start")
                }
                At::Start(letters) if !letters.is_empty() => Place::Escaped("__url_part"),
                At::Open => Place::Escaped("__url_part"),
                _ if self.holds == Holds::Url => Place::Escaped("__url_part"),
                _ => Place::Escaped("__srcset"),
            },
        }
    }

    /// The state after an output: an address that has begun is past its start.
    pub(crate) fn after_output(&mut self) {
        if matches!(self.mode, Mode::Value(_)) {
            self.equiv = None;
            self.refresh.1 |= self.tag == "meta" && self.attribute == "content";
            if matches!(self.holds, Holds::Url | Holds::Srcset) {
                self.address.shown();
            }
        }
    }

    fn step(&mut self, character: char) -> Option<Fault> {
        let space = matches!(character, '\t' | '\n' | '\u{c}' | '\r' | ' ');
        let lower = character.to_ascii_lowercase();
        match self.mode {
            Mode::Text if character == '<' => self.mode = Mode::TagOpen,
            Mode::Rcdata | Mode::RawText => return self.raw(character, space),
            Mode::TagOpen => match character {
                'a'..='z' | 'A'..='Z' => self.begin_tag(false, lower),
                '!' => self.mode = Mode::Markup,
                '/' => self.mode = Mode::EndTagOpen,
                '?' => self.mode = Mode::Bogus,
                _ => {
                    self.mode = Mode::Text;
                    return self.step(character);
                }
            },
            Mode::EndTagOpen => match character {
                'a'..='z' | 'A'..='Z' => self.begin_tag(true, lower),
                '>' => self.mode = Mode::Text,
                _ => self.mode = Mode::Bogus,
            },
            Mode::Markup => return self.markup(character),
            Mode::Comment => self.comment(character),
            Mode::Bogus if character == '>' => self.mode = Mode::Text,
            Mode::NameEnds | Mode::NameEnded if character == '=' => {
                self.mode = Mode::BeforeValue;
                return Some(Fault::Name);
            }
            Mode::NameEnds if !(space || matches!(character, '/' | '>')) => {
                self.begin_name(lower);
                return Some(Fault::Name);
            }
            Mode::TagName
            | Mode::BeforeName
            | Mode::Name
            | Mode::AfterName
            | Mode::NameEnds
            | Mode::NameEnded
            | Mode::AfterValue
            | Mode::SelfClosing => return self.in_tag(character, space),
            Mode::BeforeValue if space => {}
            Mode::BeforeValue => match character {
                '"' | '\'' => self.begin_value(Mode::Value(character)),
                '>' => return self.emit(false),
                _ => {
                    self.begin_value(Mode::Unquoted);
                    self.read(character);
                }
            },
            Mode::Value(quote) if character == quote => {
                self.mode = Mode::AfterValue;
                return self.end_value();
            }
            Mode::Unquoted if space || character == '>' => {
                self.mode = Mode::BeforeName;
                self.end_value();
                return (!space).then(|| self.emit(false)).flatten();
            }
            Mode::Value(_) | Mode::Unquoted => return self.read(character),
            Mode::Text | Mode::PlainText | Mode::Bogus | Mode::Doubtful => {}
        }
        None
    }

    /// Inside a tag, outside the values of its attributes.
    fn in_tag(&mut self, character: char, space: bool) -> Option<Fault> {
        match (self.mode, character) {
            (mode, '>') => return self.emit(mode == Mode::SelfClosing),
            (_, '/') => self.mode = Mode::SelfClosing,
            (Mode::Name | Mode::AfterName, '=') => self.mode = Mode::BeforeValue,
            (Mode::Name | Mode::AfterName, _) if space => self.mode = Mode::AfterName,
            (Mode::NameEnds | Mode::NameEnded, _) if space => self.mode = Mode::NameEnded,
            _ if space => self.mode = Mode::BeforeName,
            (Mode::TagName, _) => self.tag.push(character.to_ascii_lowercase()),
            (Mode::Name, _) => self.attribute.push(character.to_ascii_lowercase()),
            _ => self.begin_name(character.to_ascii_lowercase()),
        }
        None
    }

    fn begin_tag(&mut self, end: bool, first: char) {
        self.mode = Mode::TagName;
        self.end = end;
        self.tag = first.to_string();
    }

    fn begin_name(&mut self, first: char) {
        self.mode = Mode::Name;
        self.attribute = first.to_string();
    }

    fn begin_value(&mut self, mode: Mode) {
        self.mode = mode;
        // No value is accepted without quotes.
        if mode != Mode::Unquoted {
            self.holds = holds(&self.tag, &self.attribute);
        }
    }

    /// Reads a character of the value of an attribute.
    fn read(&mut self, character: char) -> Option<Fault> {
        if self.equiv_read() {
            self.equiv = self.equiv.take().filter(|_| character != '&');
            self.equiv
                .iter_mut()
                .for_each(|equiv| equiv.push(character.to_ascii_lowercase()));
        }
        match self.holds {
            Holds::Url => self.address.step(character, false),
            Holds::Srcset => self.address.step(character, true),
            Holds::Plain | Holds::Css | Holds::Script | Holds::Htmx => None,
        }
    }

    /// Whether the attribute being read is the `http-equiv` of a `<meta>`.
    fn equiv_read(&self) -> bool {
        self.tag == "meta" && self.attribute == "http-equiv"
    }

    fn end_value(&mut self) -> Option<Fault> {
        let fault = self.address.referred(false, self.holds == Holds::Srcset);
        self.address = Address::start();
        self.holds = Holds::Plain;
        let equiv = self.equiv.replace(String::new());
        self.refresh.0 |= self.equiv_read() && equiv.is_none_or(|equiv| equiv == "refresh");
        fault
    }

    /// Keeps the last `most` characters read.
    fn hold(&mut self, character: char, most: usize) {
        self.held.push(character);
        while self.held.chars().count() > most {
            self.held.remove(0);
        }
    }

    /// After `<!`: a comment, or a declaration such as `<!DOCTYPE>`; CDATA is one, but in drawings and formulas.
    fn markup(&mut self, character: char) -> Option<Fault> {
        const CDATA: &str = "[CDATA[";
        self.held.push(character);
        if self.held == "--" {
            "^".clone_into(&mut self.held);
            self.mode = Mode::Comment;
        } else if self.part.is_some() && self.held == CDATA {
            return Some(self.doubtful(Cause::Cdata));
        } else if !("--".starts_with(&self.held)
            || (self.part.is_some() && CDATA.starts_with(&self.held)))
        {
            self.held.clear();
            self.mode = Mode::Bogus;
            return self.step(character);
        }
        None
    }

    /// Inside `<!--`, which ends at `-->` or `--!>`, or at once with `<!-->` and `<!--->`.
    fn comment(&mut self, character: char) {
        let begun = self.held.starts_with('^');
        self.hold(character, 4);
        let ended = self.held.ends_with("-->") || self.held.ends_with("--!>");
        let abrupt = begun && (self.held == "^>" || self.held == "^->");
        if ended || abrupt {
            self.held.clear();
            self.mode = Mode::Text;
        }
    }

    /// Inside an element whose text is raw or RCDATA, which only its end tag ends.
    fn raw(&mut self, character: char, space: bool) -> Option<Fault> {
        if self.tag == "script" && self.part.is_none() {
            if self.script.step(&mut self.held, character) {
                self.mode = Mode::TagName;
                self.end = true;
                return self.in_tag(character, space);
            }
            return None;
        }
        let target = format!("</{}", self.tag);
        if self.held == target && (space || character == '/' || character == '>') {
            self.held.clear();
            self.mode = Mode::TagName;
            self.end = true;
            return self.in_tag(character, space);
        }
        self.held.push(character.to_ascii_lowercase());
        if !target.starts_with(&self.held) {
            // One reading has a tag or a comment here, the other text.
            if self.part.is_some() && self.held.starts_with('<') {
                return Some(self.doubtful(Cause::Less));
            }
            self.held.clear();
            if character == '<' {
                self.held.push('<');
            }
        }
        None
    }

    /// Reads nothing after `cause`.
    fn doubtful(&mut self, cause: Cause) -> Fault {
        self.mode = Mode::Doubtful;
        Fault::Doubt(cause)
    }

    /// The end of a tag; `closed` when it ends with `/>`.
    fn emit(&mut self, closed: bool) -> Option<Fault> {
        let tag = std::mem::take(&mut self.tag);
        let refresh = std::mem::take(&mut self.refresh);
        self.attribute.clear();
        self.held.clear();
        self.mode = Mode::Text;
        if self.end {
            self.part = self.part.take().and_then(|part| part.close(&tag));
            return None;
        }
        if !textual(&tag) {
            self.part = match self.part.take() {
                Some(part) => Some(part.open(&tag, closed)),
                None => Part::begun(&tag, closed),
            };
            return (refresh == (true, true)).then_some(Fault::Refresh);
        }
        if self.part.is_some() && (closed || tag == "plaintext") {
            let cause = if closed {
                Cause::Closed
            } else {
                Cause::Plaintext
            };
            return Some(self.doubtful(cause));
        }
        self.mode = match tag.as_str() {
            "title" | "textarea" => Mode::Rcdata,
            "plaintext" => Mode::PlainText,
            _ => Mode::RawText,
        };
        self.tag = tag;
        None
    }
}
