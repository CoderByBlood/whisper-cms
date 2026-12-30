//! The HTML content may hold, and what rendering content gives (specs/016-content-rendering
//! data-model.md `domain::html`).

mod address;
mod anchor;
mod identifiers;
mod names;
mod permitted;
mod text;
mod whole;

pub use address::{AddressUse, candidates};
pub(crate) use address::{absolute, plain};
pub use anchor::Anchor;
pub use identifiers::has_identifiers;
pub use names::{AttributeName, ElementName, HtmxUse, htmx_use};
pub use permitted::{MAX_ADDITIONS, PermittedHtml};
pub use whole::whole;

use std::ops::Range;

use crate::component::{ComponentTag, Values};

/// A heading of an item, for a table of contents.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutlineEntry {
    /// Its level, 1 to 6, as the author wrote it.
    pub level: u8,
    /// Its text, without markup.
    pub text: String,
    /// Its anchor: the identifier of its element.
    pub anchor: Anchor,
}

/// The safe HTML of an item's body, with its outline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderedContent {
    /// The HTML, which has been through the sanitizer; nothing may change it afterwards.
    pub html: String,
    /// The item's headings, in order.
    pub outline: Vec<OutlineEntry>,
    /// The components that are shown in it, in the order of their beginnings
    /// (specs/036-content-components data-model.md).
    pub uses: Vec<KeptUse>,
}

impl RenderedContent {
    /// Whether every component is in a place of the HTML: at the boundaries of characters, and apart from the others
    /// or whole in the inside of one.
    ///
    /// ```
    /// assert!(domain::html::RenderedContent::default().is_whole());
    /// ```
    #[must_use]
    pub fn is_whole(&self) -> bool {
        let mut around: Vec<&KeptUse> = Vec::new();
        self.uses.iter().all(|one| {
            let within = |outer: &Range<usize>, inner: &Range<usize>| {
                outer.start <= inner.start && inner.end <= outer.end
            };
            while around
                .pop_if(|last| last.whole.end <= one.whole.start)
                .is_some()
            {}
            let fits = around.last().is_none_or(|last| {
                let inside = last.inside.as_ref();
                inside.is_some_and(|inside| within(inside, &one.whole))
            });
            around.push(one);
            let inside = one.inside.as_ref();
            fits && self.html.get(one.whole.clone()).is_some()
                && inside.is_none_or(|inside| {
                    within(&one.whole, inside) && self.html.get(inside.clone()).is_some()
                })
        })
    }
}

/// A component that is shown in the HTML of an item, in its plain form. A theme may put its own in the place.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptUse {
    /// Its tag.
    pub tag: ComponentTag,
    /// Its values, with every address as it leads.
    pub values: Values,
    /// The bytes of the HTML that it takes.
    pub whole: Range<usize>,
    /// Those of them that are what stands between its tags, if it can have that.
    pub inside: Option<Range<usize>>,
}

/// Every number in the values was read from text, so it is one that equals itself.
impl Eq for KeptUse {}
