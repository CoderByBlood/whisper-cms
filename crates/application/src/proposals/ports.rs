//! The ports of proposals (specs/026-plugin-response-proposals contracts/library-api.md).

use std::ops::Range;

use domain::html::PermittedHtml;
use domain::proposal::Place;

use crate::feeds::FeedMarkup;

/// Where the places of a page are, as byte offsets of its HTML. One that the page does not have, as
/// its template leaves out the tag, is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagePlaces {
    /// After the tag `<head>`.
    pub head_start: Option<usize>,
    /// Before `</head>`.
    pub head_end: Option<usize>,
    /// After the tag `<body>`.
    pub body_start: Option<usize>,
    /// Before the last `</body>`.
    pub body_end: Option<usize>,
    /// Each `<link>` of the head whose only relation is `canonical`, in their order.
    pub canonical: Vec<Range<usize>>,
}

impl PagePlaces {
    /// Where `place` is.
    #[must_use]
    pub const fn at(&self, place: Place) -> Option<usize> {
        match place {
            Place::HeadStart => self.head_start,
            Place::HeadEnd => self.head_end,
            Place::BodyStart => self.body_start,
            Place::BodyEnd => self.body_end,
            Place::Feed(_) => None,
        }
    }
}

/// HTML that is put into a page: what may be, and where. What is put into a feed is said by [`FeedMarkup`].
/// Both methods are pure: the same arguments give the same result, and neither reads or keeps anything
/// else.
pub trait InsertionMarkup: FeedMarkup {
    /// `html` as it can be put into the body of any page: whole by itself, so that what is open is
    /// closed and what closes nothing is left out, and without comments. Given its own result, it
    /// gives the same. `None` when it has an element, an attribute, or an address that `permitted`
    /// does not permit, a tag that does not end, or more than can be read in step with its size.
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String>;

    /// Where the places of `page` are, as a browser reads it: what only looks like a tag, in text,
    /// scripts, comments, and attributes, is none. Each is at a boundary of characters.
    fn places(&self, page: &str) -> PagePlaces;
}

/// Keeps cleaned snippets for reuse, as most plugins insert the same each time. There is one for a
/// server, whose HTML rules never change, so the snippet alone is the key. What is kept changes no
/// result, only the time that it takes.
pub trait KeptSnippets {
    /// What `make` gave for `html`, now or before. No more than a fixed amount of memory is used:
    /// others may have to be made again. That a snippet is refused, which is `None`, is not kept.
    fn get_or_make(&self, html: &str, make: impl FnOnce() -> Option<String>) -> Option<String>;
}
