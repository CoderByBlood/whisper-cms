//! Values of settings, and why a written one is refused.

use std::fmt;

use super::SettingType;
use crate::configuration::{BaseAddress, InvalidValue};
use crate::content::{
    FeaturedImage, FieldName, FieldProblem, FieldValue, LinkTarget, NotOfType, Written,
};
use crate::repository::RepositoryPath;
use crate::template::Value;
use crate::theme::{SitePath, to_json};

/// A colour: `#` and 6 or 8 small hexadecimal digits. No character of it means anything in HTML or CSS
/// but a colour (research R4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Color(String);

impl Color {
    /// Reads `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa`, in any case.
    ///
    /// ```
    /// use domain::setting::Color;
    ///
    /// assert_eq!(Color::parse("#F0a")?.as_str(), "#ff00aa");
    /// assert!(Color::parse("red").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for anything else.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        text.strip_prefix('#')
            .filter(|digits| matches!(digits.len(), 3 | 4 | 6 | 8))
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|digits| {
                let times = if digits.len() < 6 { 2 } else { 1 };
                let digits = digits
                    .chars()
                    .flat_map(|digit| std::iter::repeat_n(digit.to_ascii_lowercase(), times));
                Self(std::iter::once('#').chain(digits).collect())
            })
            .ok_or(InvalidValue::Malformed {
                reason: "must be a colour of the form `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa`",
            })
    }

    /// The colour.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An `https` address without credentials, or a path on the site that begins with one `/`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SettingAddress {
    /// An `https` address.
    Https(String),
    /// A path on the site, below its base address.
    OnSite(SitePath),
}

impl SettingAddress {
    /// Reads an address.
    ///
    /// ```
    /// use domain::setting::SettingAddress;
    ///
    /// assert!(matches!(SettingAddress::parse("/shop/"), Ok(SettingAddress::OnSite(_))));
    /// assert!(SettingAddress::parse("//example.org/").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a path that is none on the site, and else those of
    /// [`FieldValue::address`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        if text.starts_with('/') {
            SitePath::new(text)
                .map(Self::OnSite)
                .ok_or(InvalidValue::Malformed {
                    reason: "must be a path on the site: one `/`, then visible ASCII without `\\`",
                })
        } else {
            FieldValue::address(text).map(|_| Self::Https(text.to_owned()))
        }
    }
}

/// One value of a setting that is no group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum One {
    /// What an extension gets as text just as it is.
    Text(String),
    /// A value of a custom field's type that is no text.
    Field(FieldValue),
    /// A file in `media/`.
    Media(RepositoryPath),
    /// A path on the site.
    OnSite(SitePath),
}

impl One {
    /// The value of `of` that `written` is, and the value by which the rules of a custom field judge it.
    pub(super) fn read(
        of: SettingType,
        written: &Written<'_>,
    ) -> Result<(Self, FieldValue), Refusal> {
        let plain = |text: &str| FieldValue::Address(text.to_owned());
        let read = match (of, written) {
            (SettingType::Color, Written::Text(text)) => Color::parse(text)
                .map(|color| (Self::Text(color.0.clone()), plain(&color.0)))
                .map_err(NotOfType::Invalid),
            (SettingType::Color, _) => Err(NotOfType::WrongType),
            (SettingType::Address, Written::Text(text)) => SettingAddress::parse(text)
                .map(|address| {
                    let one = match address {
                        SettingAddress::Https(address) => Self::Text(address),
                        SettingAddress::OnSite(path) => Self::OnSite(path),
                    };
                    (one, plain(text))
                })
                .map_err(NotOfType::Invalid),
            _ => of.field_type().read(written).map(|value| {
                let one = match &value {
                    FieldValue::Integer(_) | FieldValue::Decimal(_) | FieldValue::Boolean(_) => {
                        Self::Field(value.clone())
                    }
                    FieldValue::Media(FeaturedImage::Media(path)) => Self::Media(path.clone()),
                    text => Self::Text(text.to_string()),
                };
                (one, value)
            }),
        };
        read.map_err(|problem| match problem {
            NotOfType::WrongType => Refusal::WrongType {
                expected: of.expected().to_owned(),
                found: written.kind(),
            },
            NotOfType::Invalid(error) => Refusal::Invalid(error),
        })
    }

    /// The value as code and templates get it, on a site at `base`; what is on the site is as written
    /// without one.
    fn given(&self, base: Option<&BaseAddress>) -> Value {
        match self {
            Self::Field(FieldValue::Integer(number)) => Value::Integer(*number),
            Self::Field(FieldValue::Decimal(number)) => Value::Decimal((*number).into()),
            Self::Field(other) => Value::Bool(*other == FieldValue::Boolean(true)),
            Self::Text(text) => Value::text(text),
            Self::Media(path) => Value::text(&base.map_or_else(
                || path.as_str().to_owned(),
                |base| LinkTarget::image_address(path, base),
            )),
            Self::OnSite(path) => {
                let below = path.as_str().trim_start_matches('/');
                Value::text(&format!("{}{below}", base.map_or("/", BaseAddress::path)))
            }
        }
    }
}

/// A value of a setting that keeps every rule of its declaration. Only
/// [`SettingDeclaration::check`](super::SettingDeclaration::check) and
/// [`SettingDeclarations::read`](super::SettingDeclarations::read) make one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingValue(pub(super) Kept);

/// What a [`SettingValue`] holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    /// A single value.
    One(One),
    /// The values of a list, at least one.
    List(Vec<One>),
    /// The entries of a group, at least one, each with its fields that have a value.
    Entries(Vec<Vec<(FieldName, SettingValue)>>),
}

impl SettingValue {
    /// The value as code and templates get it, on a site at `base`: paths on the site begin with its base
    /// path, dates are text in UTC, and a field of a group without a value is left out (research R8).
    #[must_use]
    pub fn given(&self, base: &BaseAddress) -> Value {
        self.given_at(Some(base))
    }

    /// The value as JSON, with paths as they were written: for reports on the default of a declaration.
    #[must_use]
    pub fn to_json(&self) -> String {
        to_json(&self.given_at(None), "")
    }

    /// As [`Self::given`], with what is on the site as written if there is no `base`.
    pub(crate) fn given_at(&self, base: Option<&BaseAddress>) -> Value {
        match &self.0 {
            Kept::One(one) => one.given(base),
            Kept::List(list) => Value::List(list.iter().map(|one| one.given(base)).collect()),
            Kept::Entries(entries) => {
                let entries = entries.iter().map(|entry| {
                    let fields = entry.iter();
                    Value::fields(fields.map(|(name, value)| (name.as_str(), value.given_at(base))))
                });
                Value::List(entries.collect())
            }
        }
    }
}

/// Which rule a written value breaks. It never has the value (FR-021).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// A value of another type.
    #[error("must be {expected}, but is {found}")]
    WrongType {
        /// What was expected.
        expected: String,
        /// What was found, with an article.
        found: &'static str,
    },
    /// A value that its type refuses.
    #[error("{0}")]
    Invalid(InvalidValue),
    /// A value that a rule of its declaration refuses, or a field of a group that needs one.
    #[error("{0}")]
    Rule(FieldProblem),
    /// No setting of the extension.
    #[error("is not a setting of this extension")]
    UnknownSetting,
    /// No field of the group.
    #[error("is not a field of this group")]
    UnknownField,
}

/// A value that is refused: where it is, and which rule it breaks. It never has the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingProblem {
    /// The setting's name, as written.
    pub setting: String,
    /// The entry of a group, or the value of a list, from 0.
    pub entry: Option<usize>,
    /// The field of the entry, as written.
    pub field: Option<String>,
    /// The value of that field's list, from 0.
    pub item: Option<usize>,
    /// The rule.
    pub refusal: Refusal,
}

impl SettingProblem {
    /// A problem with the setting `name` as a whole.
    #[must_use]
    pub fn of(name: &str, refusal: Refusal) -> Self {
        Self {
            setting: name.to_owned(),
            entry: None,
            field: None,
            item: None,
            refusal,
        }
    }

    /// Where the value is, with entries counted from 1: `days`, `hosts[2]`, or `rates[2].price`.
    #[must_use]
    pub fn place(&self) -> String {
        format!("{}{}", self.setting, self.part())
    }

    /// Which part of the setting's value it is: nothing for all of it, `[2]`, or `[2].price`.
    #[must_use]
    pub fn part(&self) -> String {
        let counted = |at: Option<usize>| at.map_or_else(String::new, |at| format!("[{}]", at + 1));
        let field = self.field.as_ref().map(|field| format!(".{field}"));
        format!(
            "{}{}{}",
            counted(self.entry),
            field.unwrap_or_default(),
            counted(self.item)
        )
    }
}

impl fmt::Display for SettingProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` {}", self.place(), self.refusal)
    }
}
