//! What a service answered, within its limits (contracts/services.md, *An answer*).

use super::CallFailure;

/// The most that an answer may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceAnswerLimits;

impl ServiceAnswerLimits {
    /// The number of its headers.
    pub const HEADERS: usize = 100;
    /// The bytes of their names and values.
    pub const HEADER_BYTES: usize = 64 << 10;
    /// The bytes of its content.
    pub const CONTENT: usize = 1 << 20;
}

/// An answer of a service. Whatever its status is, it is one; what it says is not to be trusted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceAnswer {
    status: u16,
    headers: Vec<(String, String)>,
    content: Vec<u8>,
}

impl ServiceAnswer {
    /// Checks an answer. Names of headers become lower case, and headers whose value is not UTF-8 are
    /// left out.
    ///
    /// ```
    /// use domain::service::{CallFailure, ServiceAnswer};
    ///
    /// let headers = vec![("Content-Encoding".to_owned(), b"gzip".to_vec())];
    /// let compressed = ServiceAnswer::new(200, headers, Vec::new());
    /// assert_eq!(compressed, Err(CallFailure::BadAnswer));
    /// assert!(ServiceAnswer::new(302, Vec::new(), Vec::new()).is_ok());
    /// ```
    ///
    /// # Errors
    ///
    /// [`CallFailure::TooLarge`] for more than [`ServiceAnswerLimits`], and
    /// [`CallFailure::BadAnswer`] for a status that is not from 200 to 599 and for content that is
    /// compressed, as a key could not be found in it.
    pub fn new(
        status: u16,
        headers: Vec<(String, Vec<u8>)>,
        content: Vec<u8>,
    ) -> Result<Self, CallFailure> {
        let bytes: usize = headers
            .iter()
            .map(|(name, value)| name.len() + value.len())
            .sum();
        let too_large = headers.len() > ServiceAnswerLimits::HEADERS
            || bytes > ServiceAnswerLimits::HEADER_BYTES
            || content.len() > ServiceAnswerLimits::CONTENT;
        let compressed = headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("content-encoding")
                && !value.eq_ignore_ascii_case(b"identity")
        });
        if too_large {
            Err(CallFailure::TooLarge)
        } else if compressed || !(200..=599).contains(&status) {
            Err(CallFailure::BadAnswer)
        } else {
            let headers = headers.into_iter().filter_map(|(name, value)| {
                let value = String::from_utf8(value).ok()?;
                Some((name.to_ascii_lowercase(), value))
            });
            Ok(Self {
                status,
                headers: headers.collect(),
                content,
            })
        }
    }

    /// Its status, from 200 to 599.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// Its headers, with names in lower case.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Its content.
    #[must_use]
    pub fn content(&self) -> &[u8] {
        &self.content
    }
}
