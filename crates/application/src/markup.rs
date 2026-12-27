//! The port through which an item's body becomes safe HTML, whatever it is written in
//! (specs/016-content-rendering contracts/library-api.md).

use domain::component::{ComponentTag, Components, ValueProblem};
use domain::configuration::TimeZoneName;
use domain::content::{LinkTarget, PatternName};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};
use domain::media::{LibraryName, Shown};

use crate::configuration::Position;

/// The limit of a body that is refused, as reading it would take time out of proportion to its
/// size (specs/016-content-rendering research R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Excess {
    /// Too many elements inside each other.
    #[error("has more than 100 elements inside each other")]
    Nesting,
    /// Too many attributes on one tag.
    #[error("has a tag with more than 100 attributes")]
    Attributes,
    /// Too much formatting that is never closed, which a browser repeats in each paragraph.
    #[error("leaves formatting such as `<b>` open across too many paragraphs")]
    Formatting,
    /// Too many characters such as `&` in one long run of text.
    #[error("has too many `&` in one run of text")]
    Text,
}

/// Where an address in a body leads, as a [`Source`] answers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LinkAnswer {
    /// To this address.
    Leads(String),
    /// Nowhere: the link's content, or the image's alternative text, is shown alone.
    Nowhere,
    /// Nowhere, as it is no address that content may have, for this reason. Shown as [`Self::Nowhere`]; a component
    /// with such a value is not shown (specs/036-content-components).
    Refused(String),
}

/// What a site gives to the HTML of a body.
#[derive(Clone, Copy, Debug)]
pub struct MarkupRules<'a> {
    /// The HTML that is permitted.
    pub html: &'a PermittedHtml,
    /// The components in force, and the time zone in which they show dates. `None` where components and patterns are
    /// not for: a tag of one is then as any that HTML does not have.
    pub components: Option<(&'a Components, &'a TimeZoneName)>,
}

impl<'a> MarkupRules<'a> {
    /// Rules for HTML that is no content, where components are not shown.
    #[must_use]
    pub const fn html(html: &'a PermittedHtml) -> Self {
        let components = None;
        Self { html, components }
    }
}

/// What a body needs to know of its site.
pub trait Source {
    /// Where `written` leads, an address in the pattern `document`, or in the body itself without one.
    fn address(
        &mut self,
        document: Option<&PatternName>,
        written: &str,
        used: AddressUse,
    ) -> LinkAnswer;

    /// The body of the pattern `name`; `None` if there is none.
    fn pattern(&mut self, name: &PatternName) -> Option<String>;

    /// What is known of the picture at `written`, an address in the pattern `document`, or in the body itself
    /// without one, that leads somewhere. `None` if nothing is, or if it does not matter.
    fn picture(&mut self, _document: Option<&PatternName>, _written: &str) -> Option<Shown> {
        None
    }
}

/// A function that answers addresses is a source without patterns.
impl<F: FnMut(&str, AddressUse) -> LinkAnswer> Source for F {
    fn address(&mut self, _: Option<&PatternName>, written: &str, used: AddressUse) -> LinkAnswer {
        self(written, used)
    }

    fn pattern(&mut self, _: &PatternName) -> Option<String> {
        None
    }
}

/// What a tag in a body stands for, if it is no element of HTML.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Used {
    /// A component, whether the site has it or not.
    Component(ComponentTag),
    /// The pattern of this name; `None` without a name that a pattern can have.
    Pattern(Option<PatternName>),
}

impl Used {
    /// The tag that shows a pattern, with its name as the value `name`.
    pub const PATTERN: &'static str = "use-pattern";
}

impl std::fmt::Display for Used {
    /// The tag as authors write it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Component(tag) => write!(f, "<{tag}>"),
            Self::Pattern(_) => write!(f, "<{}>", Self::PATTERN),
        }
    }
}

/// The use of a component or a pattern in a body: its tag, or an end tag before which none of it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundUse {
    /// What is used.
    pub used: Used,
    /// Where its tag starts.
    pub position: Position,
    /// Whether its inside is text that is not read as Markdown, for want of an empty line before it.
    pub unformatted: bool,
    /// The source of media of each value that begins with `library:`, in the order of the values.
    pub library: Vec<LibraryName>,
}

impl FoundUse {
    /// The sources that the `values` of a tag name, as [`Self::library`] has them.
    pub fn sources<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<LibraryName> {
        let sources = values.into_iter().filter_map(|value| {
            match LinkTarget::in_file("", value, AddressUse::Load) {
                Ok(LinkTarget::Library { source, .. }) => Some(source),
                _ => None,
            }
        });
        sources.collect()
    }
}

/// A bound of what one body can show (specs/036-content-components FR-029).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Bound {
    /// Components inside each other.
    #[error("more than {} components are inside each other", Self::COMPONENTS)]
    Components,
    /// Patterns inside each other.
    #[error("more than {} patterns are inside each other", Self::PATTERNS)]
    Patterns,
    /// Components and patterns.
    #[error("there are more than {} components and patterns", Self::USES)]
    Uses,
    /// What forms and patterns add.
    #[error("components and patterns add more than 1 MiB")]
    Bytes,
    /// A limit of every body, which this one keeps without its components.
    #[error("with its components and patterns, the body {0}")]
    Body(Excess),
}

impl Bound {
    /// The most components inside each other.
    pub const COMPONENTS: usize = 16;
    /// The most patterns inside each other.
    pub const PATTERNS: usize = 4;
    /// The most components and patterns, those that patterns bring included.
    pub const USES: usize = 1_000;
    /// The most bytes that forms and patterns add.
    pub const BYTES: usize = 1 << 20;
}

/// Why a component or a pattern is not shown. Visitors get what stands between its tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UseFault {
    /// Its plugin has components, and no such one.
    Unknown,
    /// Several plugins have it.
    Taken,
    /// A value of it does not fit the declaration.
    Value(ValueProblem),
    /// Its beginning has no end in the same element, or the end is after the end of one around it.
    Unclosed,
    /// It is an end without a beginning.
    Unopened,
    /// It has something between its tags, and cannot have that.
    Inside,
    /// It is for blocks, and stands in a sentence or in another place that holds none.
    InText,
    /// There is no pattern of this name, or it has none.
    NoPattern,
    /// It is a pattern that shows itself, in this way.
    Loop(Vec<PatternName>),
    /// It is the first beyond a bound.
    Bound(Bound),
}

/// A component or a pattern that is not shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UseProblem {
    /// What was used.
    pub used: Used,
    /// Where its tag starts.
    pub position: Position,
    /// Why it is not shown.
    pub fault: UseFault,
}

/// The HTML of a body, and what of it is not shown as its author meant it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rendered {
    /// The HTML, its outline, and its components.
    pub content: RenderedContent,
    /// The mistakes in the body itself, in its order. One within a pattern is a mistake of the pattern; but a use that
    /// brings more than a bound permits is a mistake here.
    pub problems: Vec<UseProblem>,
}

/// An address found in a body.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FoundLink {
    /// The address, as written.
    pub written: String,
    /// What it is for.
    pub used: AddressUse,
    /// Where its link, image, or element starts.
    pub position: Position,
}

/// A picture found in a body.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FoundPicture {
    /// Its address, as written.
    pub written: String,
    /// What its author says that it shows, without the spaces around: `None` if nothing is said, which `![](…)`
    /// and a text of nothing but spaces are too, and an empty text for one that HTML says is decorative.
    pub alt: Option<String>,
    /// Whether it is decorative and there are no words beside it in the link around it.
    pub is_alone: bool,
    /// Where it starts.
    pub position: Position,
}

/// Something in a body that is not permitted. It holds only names HTML has, never text of the
/// body (FR-018).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refused {
    /// An element; `None` for one HTML does not have.
    Element(Option<&'static str>),
    /// An attribute, or its value; `None` for an uncommon one.
    Attribute(Option<&'static str>),
    /// A property of an inline style.
    StyleProperty,
    /// A tag that ends before its `>`, or an element whose content is dropped and that is never
    /// closed.
    Unfinished,
}

/// Something in a body that is not permitted, and where its tag starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefusedHtml {
    /// What it is.
    pub what: Refused,
    /// Where its tag starts.
    pub position: Position,
}

/// What a body holds that a site's check looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkupReport {
    /// Every address, in order.
    pub links: Vec<FoundLink>,
    /// Everything that is not permitted, in order.
    pub refused: Vec<RefusedHtml>,
    /// Every picture, in order. Those of components are not among them.
    pub pictures: Vec<FoundPicture>,
    /// The limit it is over, for which [`ContentMarkup::render`] refuses it.
    pub excess: Option<Excess>,
    /// Every component and pattern that is used, in order. Values that are addresses are not among the links:
    /// [`ContentMarkup::render`] asks for them.
    pub uses: Vec<FoundUse>,
}

/// A source format: what a body written in it holds, and its safe HTML. Both methods are pure:
/// the same arguments give the same result, and neither reads or keeps anything else.
pub trait ContentMarkup {
    /// Every address in `body`, every component, and every element and attribute that `rules` do not permit,
    /// in order, each at its line and character counted from the start of `body`. A body it
    /// reports nothing about loses no element or attribute in [`ContentMarkup::render`], but for
    /// what the caller answers about its links. HTML comments are not reported.
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport;

    /// The HTML of `body`, holding only what `rules` permit, well formed on its own, and
    /// its outline. `source` is asked where each address leads, in order, with the address as
    /// written or percent-encoded, once for each place it is used. Every heading has an
    /// identifier that is unique in the result. Rendering the result again as HTML changes
    /// nothing, and an empty body gives an empty result.
    ///
    /// For each picture whose address leads somewhere, `source` is asked what is known of it. Its `srcset`, `width`,
    /// and `height` are added, unless the body gives one of the three (specs/037-media-references).
    ///
    /// Components and patterns are shown in their place. The result says where each component is. One with a mistake
    /// is left out, and what stands between its tags stays. A value of a component is never read as HTML. A body
    /// without them gives what it gives where they are not for (specs/036-content-components).
    ///
    /// # Errors
    ///
    /// The [`Excess`] that [`ContentMarkup::inspect`] reports, exactly when it reports one: that of the body without
    /// its components.
    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        source: impl Source,
    ) -> Result<Rendered, Excess>;
}
