//! The values of custom fields (specs/013-custom-content-types research R5, data-model.md
//! `FieldValue`, `Decimal`, `FieldText`, `Fields`).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};

use super::field::{FieldName, FieldType};
use super::{ContentDate, ContentId, FeaturedImage};
use crate::configuration::InvalidValue;

/// A finite number of a `decimal` field. Equal, ordered, and hashed by its value, with `-0.0`
/// taken as `0.0`, so the order is total and agrees with equality.
#[derive(Clone, Copy, Debug)]
pub struct Decimal(f64);

impl Decimal {
    /// The number `value`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NotFinite`] for NaN or an infinity.
    pub fn new(value: f64) -> Result<Self, InvalidValue> {
        if value.is_finite() {
            // Adding 0.0 turns -0.0 into 0.0 and leaves every other number as it is.
            Ok(Self(value + 0.0))
        } else {
            Err(InvalidValue::NotFinite)
        }
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// The text of a `text` or `long_text` field: 1–10,000 characters, without control characters
/// other than line breaks. Whether it may hold line breaks is its field's rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldText(String);

impl FieldText {
    /// The most characters a text field may hold.
    pub const MAX: usize = 10_000;

    /// The text `value`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::ControlCharacter`]
    /// for a control character other than a line feed or carriage return.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Self::checked(value.into())
    }

    /// `value`, if it is a field's text. Not generic, so every instantiation of [`Self::new`]
    /// shares its checks.
    fn checked(value: String) -> Result<Self, InvalidValue> {
        let length = value.chars().count();
        if value.is_empty() {
            Err(InvalidValue::Empty)
        } else if length > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: length,
            })
        } else if value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            Err(InvalidValue::ControlCharacter)
        } else {
            Ok(Self(value))
        }
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it holds a line break.
    #[must_use]
    pub fn has_line_break(&self) -> bool {
        self.0.contains(['\n', '\r'])
    }
}

/// The value of a custom field, as its declaration types it, or a list of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldValue {
    /// One line of text.
    Text(FieldText),
    /// Text that may have line breaks.
    LongText(FieldText),
    /// An integer.
    Integer(i64),
    /// A finite number.
    Decimal(Decimal),
    /// `true` or `false`.
    Boolean(bool),
    /// A date, or a date and time.
    Date(ContentDate),
    /// One of the field's values.
    Choice(String),
    /// An `https` address without credentials.
    Address(String),
    /// A path in `media/` or an `https` address, as `featured_image`.
    Media(FeaturedImage),
    /// Another item.
    Reference(ContentId),
    /// The values of a field with `list = true`.
    List(Vec<FieldValue>),
}

impl FieldValue {
    /// The texts that a search can look into: those of a text, a choice, and a list of them; none of
    /// any other value.
    #[must_use]
    pub fn words(&self) -> Vec<&str> {
        match self {
            Self::Text(text) | Self::LongText(text) => vec![text.as_str()],
            Self::Choice(text) => vec![text],
            Self::List(values) => values.iter().flat_map(Self::words).collect(),
            _ => Vec::new(),
        }
    }

    /// The address `value`: an `https` address without a user name or password.
    ///
    /// # Errors
    ///
    /// The errors of [`FeaturedImage::parse`] for an address, and [`InvalidValue::Scheme`] for
    /// text that is not an address.
    pub fn address(value: &str) -> Result<Self, InvalidValue> {
        match FeaturedImage::parse(value)? {
            FeaturedImage::Address(address) => Ok(Self::Address(address)),
            FeaturedImage::Media(_) => Err(InvalidValue::Scheme {
                allowed: &["https"],
            }),
        }
    }

    /// The type of a single value; `None` for a list.
    #[must_use]
    pub const fn field_type(&self) -> Option<FieldType> {
        match self {
            Self::Text(_) => Some(FieldType::Text),
            Self::LongText(_) => Some(FieldType::LongText),
            Self::Integer(_) => Some(FieldType::Integer),
            Self::Decimal(_) => Some(FieldType::Decimal),
            Self::Boolean(_) => Some(FieldType::Boolean),
            Self::Date(_) => Some(FieldType::Date),
            Self::Choice(_) => Some(FieldType::Choice),
            Self::Address(_) => Some(FieldType::Address),
            Self::Media(_) => Some(FieldType::Media),
            Self::Reference(_) => Some(FieldType::Reference),
            Self::List(_) => None,
        }
    }

    /// The position of its variant, which orders values of different types.
    const fn rank(&self) -> u8 {
        match self {
            Self::Text(_) => 0,
            Self::LongText(_) => 1,
            Self::Integer(_) => 2,
            Self::Decimal(_) => 3,
            Self::Boolean(_) => 4,
            Self::Date(_) => 5,
            Self::Choice(_) => 6,
            Self::Address(_) => 7,
            Self::Media(_) => 8,
            Self::Reference(_) => 9,
            Self::List(_) => 10,
        }
    }
}

impl fmt::Display for FieldValue {
    /// The value as front matter writes it, without quotes: a reference as `<kind>/<path>`, a
    /// list as its values separated by `, `.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) | Self::LongText(text) => f.write_str(text.as_str()),
            Self::Integer(value) => write!(f, "{value}"),
            Self::Decimal(value) => write!(f, "{}", value.get()),
            Self::Boolean(value) => write!(f, "{value}"),
            Self::Date(date) => write!(f, "{date}"),
            Self::Choice(text) | Self::Address(text) => f.write_str(text),
            Self::Media(media) => f.write_str(media.as_str()),
            Self::Reference(id) => write!(f, "{}/{}", id.kind().folder(), id.path().as_str()),
            Self::List(values) => {
                let shown: Vec<String> = values.iter().map(ToString::to_string).collect();
                f.write_str(&shown.join(", "))
            }
        }
    }
}

impl PartialOrd for FieldValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FieldValue {
    /// Values of one type by their value: text and choices by character, numbers and dates by
    /// value, `false` before `true`, references by identity. Values of different types by type.
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) | (Self::LongText(a), Self::LongText(b)) => a.cmp(b),
            (Self::Integer(a), Self::Integer(b)) => a.cmp(b),
            (Self::Decimal(a), Self::Decimal(b)) => a.cmp(b),
            (Self::Boolean(a), Self::Boolean(b)) => a.cmp(b),
            (Self::Date(a), Self::Date(b)) => a.cmp(b),
            (Self::Choice(a), Self::Choice(b)) | (Self::Address(a), Self::Address(b)) => a.cmp(b),
            (Self::Media(a), Self::Media(b)) => a.cmp(b),
            (Self::Reference(a), Self::Reference(b)) => a.cmp(b),
            (Self::List(a), Self::List(b)) => a.cmp(b),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

/// An item's custom fields, as written in front matter: each field's value by name. Defaults are
/// not in it; [`super::ContentType::complete`] adds them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fields(BTreeMap<FieldName, FieldValue>);

impl Fields {
    /// The fields `values`.
    #[must_use]
    pub const fn new(values: BTreeMap<FieldName, FieldValue>) -> Self {
        Self(values)
    }

    /// The value of `name`.
    #[must_use]
    pub fn get(&self, name: &FieldName) -> Option<&FieldValue> {
        self.0.get(name)
    }

    /// Every field and its value, by name.
    pub fn iter(&self) -> impl Iterator<Item = (&FieldName, &FieldValue)> {
        self.0.iter()
    }

    /// How many fields have a value.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no field has a value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<(FieldName, FieldValue)> for Fields {
    fn from_iter<I: IntoIterator<Item = (FieldName, FieldValue)>>(values: I) -> Self {
        Self(values.into_iter().collect())
    }
}
