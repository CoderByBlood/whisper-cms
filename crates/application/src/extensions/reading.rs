//! How plugins read published content while they handle a request (specs/038-sitemaps-discovery research R6, R7).

use super::LookupRefusal;
use crate::content::Asked;

/// Published content, as visitors see it at the moment of one request.
pub trait Reading {
    /// The answer to `lookup`, as JSON, for a call that has `asked` so far, which counts it. It has nothing that
    /// visitors do not see. With `shown`, the call may know which item the page shows.
    ///
    /// If the site cannot be read the answer is `null`, and `asked` has why.
    ///
    /// # Errors
    ///
    /// As [`Surroundings::find`](super::Surroundings::find).
    fn look_up(
        &self,
        lookup: &[u8],
        shown: bool,
        asked: &mut Asked,
    ) -> Result<String, LookupRefusal>;
}

/// Reads nothing: for handlers that belong to no page and no moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoReading;

impl Reading for NoReading {
    fn look_up(&self, _: &[u8], _: bool, _: &mut Asked) -> Result<String, LookupRefusal> {
        Err(LookupRefusal::Enough)
    }
}

/// What one handler reads while it runs.
#[derive(Debug)]
pub(super) struct Reads<'a, R> {
    reading: &'a R,
    /// Whether it may know what the page shows.
    shown: bool,
    asked: Asked,
    /// The last answer.
    given: String,
}

impl<'a, R: Reading> Reads<'a, R> {
    /// For a call that has `asked` nothing so far.
    pub(super) const fn new(reading: &'a R, shown: bool, asked: Asked) -> Self {
        Self {
            reading,
            shown,
            asked,
            given: String::new(),
        }
    }

    pub(super) fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        let given = self.reading.look_up(lookup, self.shown, &mut self.asked);
        given.map(|given| {
            self.given = given;
            self.given.as_str()
        })
    }

    pub(super) const fn asked(&self) -> &Asked {
        &self.asked
    }
}
