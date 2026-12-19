//! The port through which an item's body becomes safe HTML, whatever it is written in
//! (specs/016-content-rendering contracts/library-api.md).

use domain::html::{AddressUse, PermittedHtml, RenderedContent};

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

/// Where an address in a body leads, as the caller of [`ContentMarkup::render`] answers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LinkAnswer {
    /// To this address.
    Leads(String),
    /// Nowhere: the link's content, or the image's alternative text, is shown alone.
    Nowhere,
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
    /// The limit it is over, for which [`ContentMarkup::render`] refuses it.
    pub excess: Option<Excess>,
}

/// A source format: what a body written in it holds, and its safe HTML. Both methods are pure:
/// the same arguments give the same result, and neither reads or keeps anything else.
pub trait ContentMarkup {
    /// Every address in `body`, and every element and attribute that `permitted` does not permit,
    /// in order, each at its line and character counted from the start of `body`. A body it
    /// reports nothing about loses no element or attribute in [`ContentMarkup::render`], but for
    /// what the caller answers about its links. HTML comments are not reported.
    fn inspect(&self, body: &str, permitted: &PermittedHtml) -> MarkupReport;

    /// The HTML of `body`, holding only what `permitted` permits, well formed on its own, and
    /// its outline. `answer` is asked where each address leads, in order, with the address as
    /// written or percent-encoded, once for each place it is used. Every heading has an
    /// identifier that is unique in the result. Rendering the result again as HTML changes
    /// nothing, and an empty body gives an empty result.
    ///
    /// # Errors
    ///
    /// The [`Excess`] that [`ContentMarkup::inspect`] reports, exactly when it reports one.
    fn render(
        &self,
        body: &str,
        permitted: &PermittedHtml,
        answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
    ) -> Result<RenderedContent, Excess>;
}
