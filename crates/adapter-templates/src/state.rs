//! Where a template is, in HTML or in XML.

use crate::html::{self, Place};
use crate::xml;

/// Where the document that a template writes is, between two of its characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Html(html::State),
    Xml(xml::State),
}

impl State {
    /// The start of a document or of a partial: XML when `is_xml`, or else HTML.
    pub(crate) fn text(is_xml: bool) -> Self {
        if is_xml {
            Self::Xml(xml::State::default())
        } else {
            Self::Html(html::State::text())
        }
    }

    /// The name of the format, for problems.
    pub(crate) const fn format(&self) -> &'static str {
        match self {
            Self::Html(_) => "HTML",
            Self::Xml(_) => "XML",
        }
    }

    /// Reads `text`.
    pub(crate) fn feed(&mut self, text: &str) {
        match self {
            Self::Html(state) => state.feed(text),
            Self::Xml(state) => state.feed(text),
        }
    }

    /// This state, as it is between two template tags.
    pub(crate) fn normalize(&mut self) {
        if let Self::Html(state) = self {
            state.normalize();
        }
    }

    /// The state that two ways through a template that meet here lead to, if they agree.
    pub(crate) fn join(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Html(one), Self::Html(another)) => one.join(another).map(Self::Html),
            _ => (self == other).then(|| self.clone()),
        }
    }

    /// Whether this is text, where a partial may be included.
    pub(crate) fn is_text(&self) -> bool {
        match self {
            Self::Html(state) => state.is_text(),
            Self::Xml(state) => state.is_text(),
        }
    }

    /// What an output gets here.
    pub(crate) fn place(&self) -> Place {
        match self {
            Self::Html(state) => state.place(),
            Self::Xml(state) => state.place(),
        }
    }

    /// The state after an output.
    pub(crate) fn after_output(&mut self) {
        if let Self::Html(state) = self {
            state.after_output();
        }
    }
}
