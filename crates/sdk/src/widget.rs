//! What a plugin gives for its widgets (docs/guide/extensions.md, *Widgets*).

use serde_json::{Map, Value};

use crate::proposal::{Proposal, Propose, sealed};

/// What a widget of the plugin shows on this page, on every page unless it says otherwise. The project's settings
/// declare its name, and the owner of the site chooses where it is. It is possible while handling
/// `request.received` and `content.resolved`.
///
/// ```
/// use whispercms::{Host, Recorder, Widget};
///
/// let offers = Widget::new("offers", "<ul><li>Rope</li></ul>").title("Offers of the week");
/// let offers = offers.on_kind("home").below("/shop/");
/// assert_eq!(Recorder::new().propose(offers), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Widget {
    name: String,
    html: String,
    title: Option<String>,
    kinds: Vec<String>,
    path: Option<String>,
}

impl Widget {
    /// The widget that the project declares as `name`, with `html` of what the site permits in content, but
    /// without `id`. With nothing in it, the widget is left out.
    #[must_use]
    pub fn new(name: &str, html: impl Into<String>) -> Self {
        Self {
            name: name.to_owned(),
            html: html.into(),
            title: None,
            kinds: Vec::new(),
            path: None,
        }
    }

    /// Its title, unless the owner gave it another one.
    #[must_use]
    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_owned());
        self
    }

    /// Only on pages of `kind`, such as `home`; called again, also on those of that kind.
    #[must_use]
    pub fn on_kind(mut self, kind: &str) -> Self {
        self.kinds.push(kind.to_owned());
        self
    }

    /// Only on pages at `path`, such as `/shop/`, and below it.
    #[must_use]
    pub fn below(mut self, path: &str) -> Self {
        self.path = Some(path.to_owned());
        self
    }
}

impl sealed::Sealed for Widget {}
impl Propose for Widget {}

impl From<Widget> for Proposal {
    fn from(widget: Widget) -> Self {
        let mut fields = Map::new();
        fields.insert("widget".to_owned(), Value::String(widget.name));
        if let Some(title) = widget.title {
            fields.insert("title".to_owned(), Value::String(title));
        }
        fields.insert("html".to_owned(), Value::String(widget.html));
        Self::for_pages(fields, widget.kinds, widget.path, None)
    }
}
