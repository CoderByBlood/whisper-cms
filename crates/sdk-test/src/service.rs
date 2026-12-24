//! What services do with the calls of a plugin in a test.

use crate::toml::{quoted, table};

/// What a service does with one call, and what that call must be. Each answers one call, in order for each
/// service; only what is given of the call is compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pairs: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    answer_headers: Vec<(String, String)>,
}

impl Service {
    fn new(host: &str, key: &str, value: String) -> Self {
        Self {
            pairs: vec![("host".to_owned(), quoted(host)), (key.to_owned(), value)],
            headers: Vec::new(),
            answer_headers: Vec::new(),
        }
    }

    /// The service at `host`, such as `api.mail.example`, answers with `status`.
    #[must_use]
    pub fn answers(host: &str, status: u16) -> Self {
        Self::new(host, "status", status.to_string())
    }

    /// The call to `host` fails as `failure`, such as `timed-out`.
    #[must_use]
    pub fn fails(host: &str, failure: &str) -> Self {
        Self::new(host, "fails", quoted(failure))
    }

    /// That it is called with `method` at `path`, with its query.
    #[must_use]
    pub fn called(self, method: &str, path: &str) -> Self {
        self.with("method", method).with("path", path)
    }

    /// That the call has the header `name` with `value`.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), quoted(value)));
        self
    }

    /// That the message of the call is `message`.
    #[must_use]
    pub fn message(self, message: &str) -> Self {
        self.with("message", message)
    }

    /// That the note of the call is `note`.
    #[must_use]
    pub fn note(self, note: &str) -> Self {
        self.with("note", note)
    }

    /// With content of `content_type`, such as `application/json`.
    #[must_use]
    pub fn content_type(self, content_type: &str) -> Self {
        self.with("type", content_type)
    }

    /// With the header `name` in the answer.
    #[must_use]
    pub fn answer_header(mut self, name: &str, value: &str) -> Self {
        self.answer_headers.push((name.to_owned(), quoted(value)));
        self
    }

    /// With `content` in the answer.
    #[must_use]
    pub fn content(self, content: &str) -> Self {
        self.with("content", content)
    }

    /// With what the file at `path` has in the answer, a path as for
    /// [`Step::message_file`](crate::Step::message_file).
    #[must_use]
    pub fn content_file(self, path: &str) -> Self {
        self.with("content_file", path)
    }

    fn with(mut self, key: &str, value: &str) -> Self {
        self.pairs.push((key.to_owned(), quoted(value)));
        self
    }

    pub(crate) fn to_table(&self) -> String {
        let named = [
            ("headers", &self.headers),
            ("answer_headers", &self.answer_headers),
        ];
        let named = named.into_iter().filter(|(_, pairs)| !pairs.is_empty());
        let named = named.map(|(key, pairs)| (key.to_owned(), table(pairs)));
        let pairs: Vec<_> = self.pairs.iter().cloned().chain(named).collect();
        table(&pairs)
    }
}
