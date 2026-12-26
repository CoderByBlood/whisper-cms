//! What a handler answers.

use std::fmt;

use serde::Serialize;
use serde_json::{Map, Value};

/// What a handler answers: a page or a feed that is rendered from one of the theme's templates, or a
/// redirect.
///
/// The host checks it, and a page that it refuses is the theme's failure. What a handler gives as
/// text is escaped wherever a template shows it.
///
/// ```
/// use whispercms::theme::Answer;
///
/// let page = Answer::page("archive")
///     .with("heading", "Guides")
///     .value("posts", "found.items")
///     .header("cache-control", "max-age=300");
/// assert_ne!(page, Answer::page("archive"));
///
/// let moved = Answer::redirect("/projects/").permanent();
/// assert_ne!(moved, Answer::redirect("/projects/"));
/// ```
#[derive(Clone, PartialEq)]
pub struct Answer {
    /// What the answer is, and what it says besides.
    fields: Map<String, Value>,
    /// Each a name and a value.
    headers: Vec<Value>,
    /// What the template gets.
    context: Map<String, Value>,
    /// What is wrong with it already, such as each value that could not be written.
    refused: Vec<String>,
}

/// How the name of a template of XML ends.
const XML: &str = ".xml";

impl Answer {
    fn new(name: &str, value: impl Into<Value>) -> Self {
        let fields = std::iter::once((name.to_owned(), value.into()));
        Self {
            fields: fields.collect(),
            headers: Vec::new(),
            context: Map::new(),
            refused: Vec::new(),
        }
    }

    /// A page rendered from `template`, such as `post` for `templates/post.html`. Its status is 404
    /// for what was not found, and otherwise 200.
    #[must_use]
    pub fn page(template: &str) -> Self {
        let mut answer = Self::new("template", template);
        if template.ends_with(XML) {
            let why = format!("`{template}` makes a feed: answer with `Answer::feed`");
            answer.refused.push(why);
        }
        answer
    }

    /// A page rendered from the most specific template of the theme that fits it: for the post `hello`,
    /// `single-post-hello`, `single-post`, `single`, `singular`, or `index`. The guide to themes has the
    /// whole hierarchy.
    ///
    /// The theme needs `hierarchy = true` in `[package.metadata.whispercms.templates]` of its
    /// `Cargo.toml`, and the template `index`.
    ///
    /// ```
    /// use whispercms::theme::Answer;
    ///
    /// let page = Answer::hierarchy().value("post", "found.item");
    /// assert_ne!(page, Answer::page("single-post").value("post", "found.item"));
    /// ```
    #[must_use]
    pub fn hierarchy() -> Self {
        Self::new("hierarchy", true)
    }

    /// A feed rendered from `template`, a template of XML such as `feed.xml` for `templates/feed.xml`. Only
    /// the entry `feed` of [`theme!`](crate::theme!) answers with one.
    ///
    /// The host checks the feed before it sends it: each entry has an identity that the host gave, among
    /// others. If anything is wrong, readers get the feed that WhisperCMS makes.
    ///
    /// ```
    /// use whispercms::theme::Answer;
    ///
    /// let feed = Answer::feed("feed.xml").value("feed", "found");
    /// assert_ne!(feed, Answer::feed("podcast.xml").value("feed", "found"));
    /// ```
    #[must_use]
    pub fn feed(template: &str) -> Self {
        let mut answer = Self::new("template", template);
        if !template.ends_with(XML) {
            let why =
                format!("a feed needs a template of XML, and `{template}` does not end in `.xml`");
            answer.refused.push(why);
        }
        answer
    }

    /// Another address of the site to ask at, such as `/projects/`, for now.
    #[must_use]
    pub fn redirect(address: &str) -> Self {
        Self::new("redirect", address)
    }

    /// The same redirect, for good.
    #[must_use]
    pub fn permanent(mut self) -> Self {
        self.fields
            .insert("permanent".to_owned(), Value::from(true));
        self
    }

    /// The same page with `status`: 200 to 203, or 400 to 599.
    #[must_use]
    pub fn status(mut self, status: u16) -> Self {
        self.fields.insert("status".to_owned(), Value::from(status));
        self
    }

    /// The same page with the header `name`, one of those that a theme may set.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push(Value::from(vec![name, value]));
        self
    }

    /// The same page, whose template gets `value` as `name`.
    #[must_use]
    pub fn with(self, name: &str, value: impl Serialize) -> Self {
        self.written(name, serde_json::to_value(value))
    }

    fn written(mut self, name: &str, value: serde_json::Result<Value>) -> Self {
        match value {
            Ok(value) => self.put(name, value),
            Err(error) => {
                self.refused
                    .push(format!("`{name}` cannot be written: {error}"));
                self
            }
        }
    }

    /// The same page, whose template gets the host's own value at `path` as `name`: `found` is what
    /// was found at the address, `found.item.body` its body, and `lookup.1` what the first lookup
    /// gave. A value that is not there is missing in the template too.
    #[must_use]
    pub fn value(self, name: &str, path: &str) -> Self {
        let value = std::iter::once(("$value".to_owned(), Value::from(path)));
        self.put(name, Value::Object(value.collect()))
    }

    fn put(mut self, name: &str, value: Value) -> Self {
        self.context.insert(name.to_owned(), value);
        self
    }

    /// Everything that it says.
    fn whole(&self) -> Map<String, Value> {
        let headers = (!self.headers.is_empty())
            .then(|| ("headers".to_owned(), Value::Array(self.headers.clone())));
        let context = (!self.context.is_empty())
            .then(|| ("context".to_owned(), Value::Object(self.context.clone())));
        let mut whole = self.fields.clone();
        whole.extend(headers.into_iter().chain(context));
        whole
    }

    /// The answer as the host takes it, or why it cannot be written.
    pub(super) fn to_json(&self) -> Result<Vec<u8>, String> {
        if self.refused.is_empty() {
            Ok(super::json(&self.whole()))
        } else {
            Err(self.refused.join("; "))
        }
    }
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields = Value::Object(self.whole());
        let refused = self.refused.iter().map(|why| format!(" ({why})"));
        write!(f, "{fields}{}", refused.collect::<String>())
    }
}
