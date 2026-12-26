//! The values that templates are rendered with (research R4).

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use crate::component::{ComponentTag, Values};
use crate::configuration::InvalidValue;
use crate::html::{KeptUse, RenderedContent};

/// A value of a template's context. A value that is missing is the absence of a field, never a
/// variant. Named fields are kept in the order of their names, so loops over them have one order.
///
/// Text, lists, fields, and HTML are shared, so a clone copies nothing and an engine can read a
/// context where it is, without copying it for each rendering.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text; dates are text in RFC 3339.
    Text(Arc<str>),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction.
    Decimal(Decimal),
    /// True or false.
    Bool(bool),
    /// Values in order.
    List(Arc<[Value]>),
    /// Named values, in the order of their names.
    Fields(Arc<BTreeMap<String, Value>>),
    /// HTML that the host made and cleaned, which is output unchanged in text and escaped
    /// anywhere else.
    Html(CleanedHtml),
}

/// A finite number with a fraction.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Decimal(f64);

impl Decimal {
    /// Checks a number.
    ///
    /// ```
    /// use domain::template::Decimal;
    ///
    /// assert_eq!(Decimal::new(1.5)?.get(), 1.5);
    /// assert!(Decimal::new(f64::NAN).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NotFinite`] for infinities and NaN.
    pub fn new(number: f64) -> Result<Self, InvalidValue> {
        number
            .is_finite()
            .then_some(Self(number))
            .ok_or(InvalidValue::NotFinite)
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl From<crate::content::Decimal> for Decimal {
    fn from(number: crate::content::Decimal) -> Self {
        Self(number.get())
    }
}

/// HTML that the host's markup port produced, under the site's `[html]` rules (feature 16), or that is a
/// plain text. It is made only from [`RenderedContent`], from text that it escapes, and by
/// [`Shown::plain`](crate::widget::Shown::plain), so no context that arrives from outside can mark
/// markup as cleaned. A theme can put its own forms in the place of the components in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanedHtml {
    html: Arc<str>,
    /// The components in it that have their plain form, if there are any.
    uses: Option<Arc<[KeptUse]>>,
}

/// A component in [`CleanedHtml`] for which a theme may have a form.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentForm<'a> {
    /// Its tag.
    pub tag: &'a ComponentTag,
    /// Its values.
    pub values: &'a Values,
    /// What stands between its tags, if it can have that, where components already have the forms of the theme.
    pub inside: Option<CleanedHtml>,
    /// Its plain form, with the same inside.
    pub plain: CleanedHtml,
}

impl From<&RenderedContent> for CleanedHtml {
    fn from(rendered: &RenderedContent) -> Self {
        let uses = Some(rendered.uses.as_slice()).filter(|uses| !uses.is_empty());
        Self {
            html: rendered.html.as_str().into(),
            uses: uses.map(Into::into),
        }
    }
}

impl From<RenderedContent> for CleanedHtml {
    fn from(rendered: RenderedContent) -> Self {
        let uses = Some(rendered.uses).filter(|uses| !uses.is_empty());
        Self {
            html: rendered.html.into(),
            uses: uses.map(Into::into),
        }
    }
}

impl CleanedHtml {
    /// The HTML of `rendered` with whole addresses, for another place than its page, as
    /// [`whole`](crate::html::whole) says.
    #[must_use]
    pub fn whole(rendered: &RenderedContent, origin: &str, own: &str) -> Self {
        Self::written(crate::html::whole(&rendered.html, origin, own))
    }

    /// The plain form of a widget, which has escaped every text in it.
    pub(crate) fn written(html: String) -> Self {
        Self {
            html: html.into(),
            uses: None,
        }
    }

    /// A paragraph of plain `text`.
    ///
    /// ```
    /// use domain::template::CleanedHtml;
    ///
    /// assert_eq!(CleanedHtml::paragraph("R&D <b>").as_str(), "<p>R&amp;D &lt;b&gt;</p>");
    /// ```
    #[must_use]
    pub fn paragraph(text: &str) -> Self {
        Self::written(format!("<p>{}</p>", Self::plain(text).as_str()))
    }

    /// Plain `text`, for a place that is read as HTML.
    ///
    /// ```
    /// use domain::template::CleanedHtml;
    ///
    /// assert_eq!(CleanedHtml::plain("R&D <b>").as_str(), "R&amp;D &lt;b&gt;");
    /// ```
    #[must_use]
    pub fn plain(text: &str) -> Self {
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Self::written(text)
    }

    /// The tags of the components in it that have their plain form.
    pub fn components(&self) -> impl Iterator<Item = &ComponentTag> {
        self.uses
            .iter()
            .flat_map(|uses| uses.iter().map(|one| &one.tag))
    }

    /// This, with what `form` gives in the place of each component, and the plain form of those for which it gives
    /// nothing. It is asked for those in the inside of another first. No component of the result can get a form again.
    #[must_use]
    pub fn with_forms(&self, form: &mut impl FnMut(ComponentForm<'_>) -> Option<String>) -> Self {
        let uses = self.uses.as_deref().unwrap_or_default();
        Self::written(composed(&self.html, 0..self.html.len(), uses, form))
    }

    /// The HTML.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.html
    }

    /// The HTML, shared.
    #[must_use]
    pub fn shared(&self) -> Arc<str> {
        Arc::clone(&self.html)
    }
}

/// The part `range` of `html`, with what `form` gives in the place of each of `uses`, which are in it, in the order
/// of their beginnings.
fn composed(
    html: &str,
    range: Range<usize>,
    mut uses: &[KeptUse],
    form: &mut impl FnMut(ComponentForm<'_>) -> Option<String>,
) -> String {
    let part = |from: usize, to: usize| html.get(from..to).unwrap_or_default();
    let mut text = String::with_capacity(range.len());
    let mut at = range.start;
    while let Some((one, rest)) = uses.split_first() {
        let within = rest.partition_point(|other| other.whole.start < one.whole.end);
        let (within, after) = rest.split_at_checked(within).unwrap_or_default();
        let (start, end) = (one.whole.start, one.whole.end);
        let (inside, plain) = one.inside.clone().map_or_else(
            || (None, part(start, end).to_owned()),
            |place| {
                let (from, to) = (place.start, place.end);
                let inside = composed(html, place, within, form);
                let plain = [part(start, from), &inside, part(to, end)].concat();
                (Some(CleanedHtml::written(inside)), plain)
            },
        );
        let plain = CleanedHtml::written(plain);
        let shown = form(ComponentForm {
            tag: &one.tag,
            values: &one.values,
            inside,
            plain: plain.clone(),
        });
        text.push_str(part(at, start));
        text.push_str(shown.as_deref().unwrap_or_else(|| plain.as_str()));
        at = end;
        uses = after;
    }
    text.push_str(part(at, range.end));
    text
}

impl Value {
    /// The fields of this and of `other`, which has none of the same names.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let one = Value::fields([("a", Value::Integer(1))]);
    /// let both = one.and(&Value::fields([("b", Value::Integer(2))]));
    /// assert_eq!(both, Value::fields([("a", Value::Integer(1)), ("b", Value::Integer(2))]));
    /// // What has no fields adds none, and gets none.
    /// assert_eq!(one.and(&Value::Integer(2)), one);
    /// ```
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Fields(own), Self::Fields(others)) => {
                let all = own.iter().chain(others.iter());
                let all = all.map(|(name, value)| (name.clone(), value.clone()));
                Self::Fields(Arc::new(all.collect()))
            }
            _ => self.clone(),
        }
    }

    /// The part of this called `name`: a field, or the item of a list at that position, from 0.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let list = Value::List([Value::text("one"), Value::text("two")].into());
    /// assert_eq!(list.part("1"), Some(&Value::text("two")));
    /// assert_eq!(list.part("one"), None);
    /// ```
    #[must_use]
    pub fn part(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Fields(fields) => fields.get(name),
            Self::List(items) => name.parse::<usize>().ok().and_then(|at| items.get(at)),
            _ => None,
        }
    }

    /// The fields of this with their names, in the order of those; none of a value that has no fields.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let fields = Value::fields([("b", Value::Integer(1)), ("a", Value::Integer(2))]);
    /// let names: Vec<_> = fields.members().map(|(name, _)| name).collect();
    /// assert_eq!(names, ["a", "b"]);
    /// ```
    pub fn members(&self) -> impl Iterator<Item = (&str, &Self)> {
        let fields = match self {
            Self::Fields(fields) => Some(fields.iter()),
            _ => None,
        };
        let fields = fields.into_iter().flatten();
        fields.map(|(name, value)| (name.as_str(), value))
    }

    /// The items of this, in their order; none of a value that is no list.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let list = Value::list([Value::Integer(1), Value::Integer(2)]);
    /// assert_eq!(list.entries().count(), 2);
    /// ```
    pub fn entries(&self) -> impl Iterator<Item = &Self> {
        let items = match self {
            Self::List(items) => Some(items.iter()),
            _ => None,
        };
        items.into_iter().flatten()
    }

    /// The text or the HTML of this, as it is written; `None` of any other value.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// assert_eq!(Value::text("a").written(), Some("a"));
    /// ```
    #[must_use]
    pub fn written(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Html(html) => Some(html.as_str()),
            _ => None,
        }
    }

    /// Named fields from pairs; a later pair replaces an earlier one of the same name.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let fields = Value::fields([("title", Value::text("Hello"))]);
    /// assert!(matches!(fields, Value::Fields(_)));
    /// ```
    #[must_use]
    pub fn fields<'a>(pairs: impl IntoIterator<Item = (&'a str, Self)>) -> Self {
        Self::Fields(Arc::new(
            pairs
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        ))
    }

    /// The text of a value.
    #[must_use]
    pub fn text(text: &str) -> Self {
        Self::Text(text.into())
    }

    /// Values in order.
    ///
    /// ```
    /// use domain::template::Value;
    ///
    /// let list = Value::list([Value::Integer(1), Value::Integer(2)]);
    /// assert!(matches!(list, Value::List(items) if items.len() == 2));
    /// ```
    #[must_use]
    pub fn list(items: impl IntoIterator<Item = Self>) -> Self {
        Self::List(items.into_iter().collect())
    }
}
