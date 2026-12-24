//! The values that templates are rendered with (research R4).

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::configuration::InvalidValue;
use crate::html::RenderedContent;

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

/// HTML that the host's markup port produced, under the site's `[html]` rules (feature 16). It is
/// made only from [`RenderedContent`], so no context that arrives from outside can mark markup as
/// cleaned.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CleanedHtml(Arc<str>);

impl From<&RenderedContent> for CleanedHtml {
    fn from(rendered: &RenderedContent) -> Self {
        Self(rendered.html.as_str().into())
    }
}

impl From<RenderedContent> for CleanedHtml {
    fn from(rendered: RenderedContent) -> Self {
        Self(rendered.html.into())
    }
}

impl CleanedHtml {
    /// The HTML.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The HTML, shared.
    #[must_use]
    pub fn shared(&self) -> Arc<str> {
        Arc::clone(&self.0)
    }
}

impl Value {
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
