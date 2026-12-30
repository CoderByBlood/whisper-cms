//! Where a template is, in HTML or in XML.

use crate::html::{self, Doubt, Fault, Place};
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

    /// Text of HTML that browsers may read in different ways.
    pub(crate) fn both() -> Self {
        Self::Html(html::State::both())
    }

    /// The name of the format, for problems.
    pub(crate) const fn format(&self) -> &'static str {
        match self {
            Self::Html(_) => "HTML",
            Self::Xml(_) => "XML",
        }
    }

    /// Reads `text`, and gives what is wrong in it, each with its offset.
    pub(crate) fn feed(&mut self, text: &str) -> Vec<(usize, Fault)> {
        match self {
            Self::Html(state) => state.feed(text),
            Self::Xml(state) => {
                state.feed(text);
                Vec::new()
            }
        }
    }

    /// Changes the state of HTML.
    fn html(&mut self, change: impl FnOnce(&mut html::State)) {
        if let Self::Html(state) = self {
            change(state);
        }
    }

    /// This state, as it is where a branch or a loop begins or ends.
    pub(crate) fn branch(&mut self) {
        self.html(html::State::branch);
    }

    /// This state, as it is at the start of a block.
    pub(crate) fn begin(&mut self) {
        self.html(html::State::begin);
    }

    /// This state, as it is after a block, or after a round of a loop.
    pub(crate) fn after(&mut self) {
        self.html(html::State::after);
    }

    /// Reads nothing more, as what follows is in doubt.
    pub(crate) fn doubted(&mut self, doubt: Doubt) {
        self.html(|state| state.doubted(doubt));
    }

    /// What browsers read in different ways before this, if there is anything.
    pub(crate) const fn doubt(&self) -> Option<&Doubt> {
        match self {
            Self::Html(state) => state.doubt(),
            Self::Xml(_) => None,
        }
    }

    /// The state that two ways through a template that meet here lead to, if they agree.
    pub(crate) fn join(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Html(one), Self::Html(another)) => one.join(another).map(Self::Html),
            _ => (self == other).then(|| self.clone()),
        }
    }

    /// Whether what was checked from this state on is safe at `other` too.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        self.join(other).as_ref() == Some(self)
    }

    /// Whether this is text, where a partial may be included.
    pub(crate) fn is_text(&self) -> bool {
        match self {
            Self::Html(state) => state.is_text(),
            Self::Xml(state) => state.is_text(),
        }
    }

    /// Whether this is text of HTML that browsers may read in different ways.
    pub(crate) fn is_both(&self) -> bool {
        matches!(self, Self::Html(state) if state.is_both())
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
        self.html(html::State::after_output);
    }
}
