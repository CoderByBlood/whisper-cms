//! Values as a file has them, before they are checked against a declaration.

use super::{ContentDate, Decimal, FeaturedImage, FieldText, FieldType, FieldValue};
use crate::configuration::InvalidValue;

/// A value as TOML, YAML, or JSON writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Written<'a> {
    /// Text.
    Text(&'a str),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction.
    Decimal(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// A date, a time, or both, as written.
    Date(&'a str),
    /// Values in order.
    List(Vec<Self>),
    /// Named values, in the order of the file.
    Table(Vec<(&'a str, Self)>),
    /// No value: what YAML gives for an empty value.
    Nothing,
}

impl Written<'_> {
    /// What it is, with an article, for messages: `a string`, `an integer`, ….
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Text(_) => "a string",
            Self::Integer(_) => "an integer",
            Self::Decimal(_) => "a floating-point number",
            Self::Boolean(_) => "a boolean",
            Self::Date(_) => "a date-time",
            Self::List(_) => "an array",
            Self::Table(_) => "a table",
            Self::Nothing => "an empty value",
        }
    }
}

/// Why a written value is not one of a type. It never has the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotOfType {
    /// It is of another kind.
    WrongType,
    /// Its kind is right, and the type refuses it.
    Invalid(InvalidValue),
}

impl FieldType {
    /// The single value of this type that `written` is. Custom fields and the settings of extensions are
    /// read with it alike. A whole number is a number with a fraction too.
    ///
    /// ```
    /// use domain::content::{FieldType, FieldValue, NotOfType, Written};
    ///
    /// let read = |written| FieldType::Integer.read(&written);
    /// assert_eq!(read(Written::Integer(4)), Ok(FieldValue::Integer(4)));
    /// assert_eq!(read(Written::Text("4")), Err(NotOfType::WrongType));
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotOfType`]. A reference is never read here, as only a site knows its kinds.
    pub fn read(self, written: &Written<'_>) -> Result<FieldValue, NotOfType> {
        match (self, written) {
            (Self::Text, Written::Text(text)) => FieldText::new(*text).map(FieldValue::Text),
            (Self::LongText, Written::Text(text)) => {
                FieldText::new(*text).map(FieldValue::LongText)
            }
            (Self::Integer, Written::Integer(number)) => Ok(FieldValue::Integer(*number)),
            (Self::Decimal, Written::Decimal(number)) => {
                Decimal::new(*number).map(FieldValue::Decimal)
            }
            // Every whole number reads as the nearest number with a fraction, which is finite.
            (Self::Decimal, Written::Integer(number)) => {
                Decimal::new(number.to_string().parse().unwrap_or_default())
                    .map(FieldValue::Decimal)
            }
            (Self::Boolean, Written::Boolean(value)) => Ok(FieldValue::Boolean(*value)),
            (Self::Date, Written::Date(text)) => ContentDate::parse(text).map(FieldValue::Date),
            (Self::Choice, Written::Text(text)) => Ok(FieldValue::Choice((*text).to_owned())),
            (Self::Address, Written::Text(text)) => FieldValue::address(text),
            (Self::Media, Written::Text(text)) => FeaturedImage::parse(text).map(FieldValue::Media),
            _ => return Err(NotOfType::WrongType),
        }
        .map_err(NotOfType::Invalid)
    }
}
