//! The plain form of a component: a small part of HTML and of the language of templates, checked as a whole when
//! the plugin is checked, so that showing it cannot fail and cannot turn a value into markup
//! (specs/036-content-components research R4).

mod check;
mod parse;
mod read;
mod show;

pub use check::stands_in;
pub use show::Piece;

use super::ComponentValue;

/// The plain form of a component. Everything in it is closed in order, is allowed in a body on every site, and
/// stands where a browser leaves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    written: String,
    nodes: Vec<Node>,
}

/// A mistake in a form, at its place in the text of the form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormProblem {
    /// The line, from 1.
    pub line: usize,
    /// The character in the line, from 1.
    pub column: usize,
    /// What is wrong.
    pub fault: FormFault,
}

/// What is wrong in a form. The names in it are those of the form, and have letters, digits, `-`, `_`, and `:`
/// only.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FormFault {
    /// More text than a form can have.
    #[error("has more than {} bytes", Form::MAX_BYTES)]
    TooLong,
    /// Nothing but white space.
    #[error("is empty")]
    Empty,
    /// More elements and conditions inside each other than a form can have.
    #[error(
        "has more than {} elements and conditions inside each other",
        Form::MAX_DEPTH
    )]
    TooDeep,
    /// A character that HTML does not show.
    #[error("has a control character")]
    Control,
    /// A tag, a value, or a condition without its end.
    #[error("is not finished")]
    Unfinished,
    /// A comment.
    #[error("comments are for authors of the manifest: write them with `#` outside the form")]
    Comment,
    /// A `<` that begins nothing.
    #[error("`<` begins an element; write `&lt;` for the character")]
    Less,
    /// A `&` that begins none of the references that a form can have.
    #[error("`&` begins a character reference; write `&amp;` for the character")]
    Ampersand,
    /// Something in `{{ }}`, `{% %}`, or a tag that is not part of the language of forms.
    #[error("is not understood here; see the rules of the plain form")]
    Unclear,
    /// `{{ }}` or `{% %}` among the attributes of a tag.
    #[error("conditions and values stand between elements or in the value of an attribute")]
    InTag,
    /// An element that a body may not have on every site.
    #[error("`<{0}>` is not an element that a body may have on every site")]
    Element(String),
    /// An attribute that the element may not have on every site, or not with this value.
    #[error("`<{element}>` cannot have the attribute `{attribute}`, or not with this value")]
    Attribute {
        /// The element.
        element: String,
        /// The attribute.
        attribute: String,
    },
    /// An attribute that a tag has twice.
    #[error("`{0}` is there twice")]
    Twice(String),
    /// An `input` that is not the box of a task.
    #[error("an `<input>` can only be `type=\"checkbox\"` with `disabled`")]
    Input,
    /// A picture whose text is not there, or can be left out.
    #[error(
        "`<img>` needs `alt` with what the picture shows, or with a value that is required or has a default; `alt=\"\"` \
         says that it tells a reader nothing"
    )]
    NoAlt,
    /// An attribute whose values are limited, and can therefore not hold a value of the component.
    #[error("`{0}` cannot have `{{{{ … }}}}`")]
    Limited(String),
    /// An attribute with an address that has something else than one value of the right type.
    #[error("`{attribute}` takes one value of the type `{of}` and nothing else")]
    Whole {
        /// The attribute.
        attribute: String,
        /// The type.
        of: &'static str,
    },
    /// An address in the form itself that does not lead to the same place from every page.
    #[error("`{0}` needs an address that begins with `/` or is a whole one that a body may use")]
    Address(String),
    /// An element that is never closed, or closed after the one around it.
    #[error("`<{0}>` is not closed")]
    NotClosed(String),
    /// A condition that is never closed.
    #[error("`{{% if %}}` is not closed")]
    ConditionOpen,
    /// An end tag without its element.
    #[error("`</{0}>` closes nothing that is open")]
    NotOpen(String),
    /// A part of a condition without its beginning.
    #[error("has no `{{% if %}}` before it")]
    NoCondition,
    /// An element that stands only in certain others.
    #[error("`<{element}>` stands only in {}", among(only))]
    Only {
        /// The element.
        element: String,
        /// Those that it can stand in.
        only: &'static [&'static str],
    },
    /// An element where a browser would move it, or end the one around it.
    #[error("`<{element}>` cannot stand in {within}")]
    Misplaced {
        /// The element.
        element: String,
        /// What is around it.
        within: Within,
    },
    /// Text directly in a list or a table.
    #[error("text cannot stand in `<{0}>`")]
    NoText(String),
    /// The inside of a component for blocks where only text can be.
    #[error("`{{{{ inside }}}}` has blocks, and cannot stand in {0}")]
    InsideInText(Within),
    /// An inside in the form of a component without one.
    #[error("`{{{{ inside }}}}` needs `inside = true`")]
    NoInside,
    /// A way through the form that shows the inside twice or not at all, which would repeat or lose what the
    /// author wrote.
    #[error("`{{{{ inside }}}}` must be there exactly once on every way through")]
    InsideOnce,
    /// A name that no value has.
    #[error("`{0}` is not a value of this component")]
    NoValue(String),
    /// A value that the form never uses.
    #[error("the value `{0}` is never used")]
    Unused(String),
    /// A filter for dates on another value.
    #[error("`{0}` is not a date")]
    NotADate(String),
    /// Codes that no date can be shown with.
    #[error("has a format that dates do not have")]
    Format,
    /// `true` or `false` as text.
    #[error("`{0}` is for conditions and whole attributes, not for text")]
    NoWords(String),
    /// A comparison of a value that is neither a text nor a choice.
    #[error("`{0}` cannot be compared: only a text or a choice can")]
    NotCompared(String),
    /// A comparison with something that a choice does not have.
    #[error("`{name}` never is `{text}`")]
    Never {
        /// The value.
        name: String,
        /// What it is compared with.
        text: String,
    },
}

/// What is around a part of a form that does not fit there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Within {
    /// An element for text.
    Text(String),
    /// An element with parts of its own, or one that cannot have the same in it.
    Element(String),
    /// The sentence that the component stands in.
    Sentence,
}

impl std::fmt::Display for Within {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(name) => write!(f, "`<{name}>`, which holds only text"),
            Self::Element(name) => write!(f, "`<{name}>`"),
            Self::Sentence => f.write_str("a sentence, and `inline = true` is for one"),
        }
    }
}

/// `names` as `` `<ol>` or `<ul>` ``.
fn among(names: &[&str]) -> String {
    let names: Vec<_> = names.iter().map(|name| format!("`<{name}>`")).collect();
    names.join(" or ")
}

/// A part of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    /// An element with its attributes and what is in it. One that is always empty has no end tag.
    Element {
        name: String,
        attributes: Vec<(String, Vec<Text>)>,
        within: Vec<Node>,
    },
    /// Text, as written or of a value.
    Text(Text),
    /// The place of the inside.
    Inside,
    /// Ways of which the first is shown whose condition holds; one without a condition always does.
    Choice(Vec<(Option<Condition>, Vec<Node>)>),
}

/// A part of a text or of the value of an attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Text {
    /// Text as written, with its references resolved.
    Written(String),
    /// A value of the component; a date with the codes that it is shown with.
    Value(String, Option<String>),
}

/// A condition: whether a value is there and not `false`, or whether it is a text.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Condition {
    name: String,
    /// The text that it is compared with, and whether it has to be that one.
    compared: Option<(String, bool)>,
}

impl Form {
    /// The most bytes that a form can have.
    pub const MAX_BYTES: usize = 4096;
    /// The most elements and conditions inside each other.
    pub const MAX_DEPTH: usize = 32;

    /// Reads and checks the form `text` of a component with `values`, which has an `inside` or not, and stands in a
    /// sentence if it is `inline`. Pure and total, in time that grows with the text.
    ///
    /// ```
    /// use domain::component::Form;
    ///
    /// assert!(Form::parse("<div>{{ inside }}</div>", &[], true, false).is_ok());
    /// let problems = Form::parse("<p>{{ inside }}</p>", &[], true, false).unwrap_err();
    /// assert_eq!((problems[0].line, problems[0].column), (1, 4));
    /// ```
    ///
    /// # Errors
    ///
    /// Every [`FormProblem`], in the order of their places.
    pub fn parse(
        text: &str,
        values: &[ComponentValue],
        inside: bool,
        inline: bool,
    ) -> Result<Self, Vec<FormProblem>> {
        parse::parse(text, values, inside, inline).map(|nodes| Self {
            written: text.to_owned(),
            nodes,
        })
    }

    /// The form as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.written
    }
}
