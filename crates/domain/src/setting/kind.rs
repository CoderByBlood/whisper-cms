//! The types of settings.

use crate::content::FieldType;

/// The type of a setting's values: those of custom fields but for references, and colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingType {
    /// One line of text.
    Text,
    /// Text that may have line breaks.
    LongText,
    /// A whole number.
    Integer,
    /// A finite number.
    Decimal,
    /// `true` or `false`.
    Boolean,
    /// A date and time in UTC.
    Date,
    /// One of a list of values.
    Choice,
    /// A colour.
    Color,
    /// An `https` address, or a path on the site.
    Address,
    /// A path in `media/`, or an `https` address.
    Media,
}

impl SettingType {
    /// Every type, in the order of the documentation.
    pub const ALL: [Self; 10] = [
        Self::Text,
        Self::LongText,
        Self::Integer,
        Self::Decimal,
        Self::Boolean,
        Self::Date,
        Self::Choice,
        Self::Color,
        Self::Address,
        Self::Media,
    ];

    /// The type of custom fields with the same rules. Colours have those of addresses: none but how many
    /// a list may have.
    #[must_use]
    pub const fn field_type(self) -> FieldType {
        match self {
            Self::Text => FieldType::Text,
            Self::LongText => FieldType::LongText,
            Self::Integer => FieldType::Integer,
            Self::Decimal => FieldType::Decimal,
            Self::Boolean => FieldType::Boolean,
            Self::Date => FieldType::Date,
            Self::Choice => FieldType::Choice,
            Self::Color | Self::Address => FieldType::Address,
            Self::Media => FieldType::Media,
        }
    }

    /// The type as a manifest writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Color => "color",
            other => other.field_type().as_str(),
        }
    }

    /// The type that a manifest calls `text`.
    ///
    /// ```
    /// use domain::setting::SettingType;
    ///
    /// assert_eq!(SettingType::parse("color"), Some(SettingType::Color));
    /// assert_eq!(SettingType::parse("reference"), None);
    /// ```
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == text)
    }

    /// What a value of the type is, for messages.
    #[must_use]
    pub const fn expected(self) -> &'static str {
        match self {
            Self::Color => "a colour such as `#1a2b3c`",
            Self::Address => "an `https://` address or a path on the site",
            Self::Media => {
                "a path in `media/`, a medium such as `library:photos/logo.svg`, or an `https://` address"
            }
            other => other.field_type().expected(),
        }
    }
}
