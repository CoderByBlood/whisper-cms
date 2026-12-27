//! Values of settings, and why a written one is refused.

use std::fmt;

use super::SettingType;
use crate::configuration::{BaseAddress, InvalidValue};
use crate::content::{FieldName, FieldProblem, FieldValue, NotOfType, Written};
use crate::media::{Library, MediaReference};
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
    /// A medium.
    Media(MediaReference),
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
            (SettingType::Address, Written::Text(text)) => SettingAddress::parse(text)
                .map(|address| {
                    let one = match address {
                        SettingAddress::Https(address) => Self::Text(address),
                        SettingAddress::OnSite(path) => Self::OnSite(path),
                    };
                    (one, plain(text))
                })
                .map_err(NotOfType::Invalid),
            // A medium of a setting has no text of its own: the template that shows the picture gives it.
            (SettingType::Color, _) | (SettingType::Media, Written::Table(_)) => {
                Err(NotOfType::WrongType)
            }
            _ => of.field_type().read(written).map(|value| {
                let one = match &value {
                    FieldValue::Integer(_) | FieldValue::Decimal(_) | FieldValue::Boolean(_) => {
                        Self::Field(value.clone())
                    }
                    FieldValue::Media(medium) => Self::Media(medium.reference().clone()),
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

    /// The value as code and templates get it on `site`; what leads somewhere is as written without one. `None` for a
    /// medium that has no address.
    fn given(&self, site: Option<OnSite<'_>>) -> Option<Value> {
        Some(match self {
            Self::Field(FieldValue::Integer(number)) => Value::Integer(*number),
            Self::Field(FieldValue::Decimal(number)) => Value::Decimal((*number).into()),
            Self::Field(other) => Value::Bool(*other == FieldValue::Boolean(true)),
            Self::Text(text) => Value::text(text),
            Self::Media(reference) => Value::text(&match site {
                Some((base, library)) => library.shown(reference, None, base)?.address,
                None => reference.to_string(),
            }),
            Self::OnSite(path) => {
                let below = path.as_str().trim_start_matches('/');
                let top = site.map_or("/", |(base, _)| base.path());
                Value::text(&format!("{top}{below}"))
            }
        })
    }
}

/// The base address of a site, and its sources of media.
pub(crate) type OnSite<'a> = (&'a BaseAddress, &'a Library);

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
    /// The value as code and templates get it, on a site at `base` whose sources of media are `library`: paths on the
    /// site begin with its base path, dates are text in UTC, and a field of a group without a value is left out
    /// (research R8). A medium of a source that cannot be used is an empty text, and not there in a list.
    #[must_use]
    pub fn given(&self, base: &BaseAddress, library: &Library) -> Value {
        self.given_at(Some((base, library)))
    }

    /// The media in it, each with the part that it is.
    pub(super) fn media(&self) -> Vec<(SettingPart<'_>, &MediaReference)> {
        const fn of(one: &One) -> Option<&MediaReference> {
            match one {
                One::Media(reference) => Some(reference),
                _ => None,
            }
        }
        let listed = |list| {
            let list: &Vec<One> = list;
            let media = list.iter().enumerate();
            media.filter_map(move |(at, one)| of(one).map(|reference| (at, reference)))
        };
        match &self.0 {
            Kept::One(one) => { of(one).into_iter() }
                .map(|reference| (SettingPart::default(), reference))
                .collect(),
            Kept::List(list) => listed(list)
                .map(|(at, reference)| {
                    (
                        SettingPart {
                            entry: Some(at),
                            ..SettingPart::default()
                        },
                        reference,
                    )
                })
                .collect(),
            Kept::Entries(entries) => {
                let mut all = Vec::new();
                for (at, fields) in entries.iter().enumerate() {
                    for (name, value) in fields {
                        // The value of a field is no group, so its parts are those of a list.
                        all.extend(value.media().into_iter().map(|(part, reference)| {
                            let field = Some(name.as_str());
                            (
                                SettingPart {
                                    entry: Some(at),
                                    field,
                                    item: part.entry,
                                },
                                reference,
                            )
                        }));
                    }
                }
                all
            }
        }
    }

    /// The value as JSON, with paths as they were written: for reports on the default of a declaration.
    #[must_use]
    pub fn to_json(&self) -> String {
        to_json(&self.given_at(None), "")
    }

    /// As [`Self::given`] on `site`, with what leads somewhere as written if there is none.
    pub(crate) fn given_at(&self, site: Option<OnSite<'_>>) -> Value {
        match &self.0 {
            Kept::One(one) => one.given(site).unwrap_or_else(|| Value::text("")),
            Kept::List(list) => {
                Value::List(list.iter().filter_map(|one| one.given(site)).collect())
            }
            Kept::Entries(entries) => {
                let entries = entries.iter().map(|entry| {
                    let fields = entry.iter();
                    Value::fields(fields.map(|(name, value)| (name.as_str(), value.given_at(site))))
                });
                Value::List(entries.collect())
            }
        }
    }
}

/// Which part of the value of a setting is meant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingPart<'a> {
    /// The entry of a group, or the value of a list, from 0.
    pub entry: Option<usize>,
    /// The field of the entry, as written.
    pub field: Option<&'a str>,
    /// The value of that field's list, from 0.
    pub item: Option<usize>,
}

impl fmt::Display for SettingPart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counted = |at: Option<usize>| at.map_or_else(String::new, |at| format!("[{}]", at + 1));
        let field = self.field.map(|field| format!(".{field}"));
        write!(
            f,
            "{}{}{}",
            counted(self.entry),
            field.unwrap_or_default(),
            counted(self.item)
        )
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
    pub fn part(&self) -> SettingPart<'_> {
        SettingPart {
            entry: self.entry,
            field: self.field.as_deref(),
            item: self.item,
        }
    }
}

impl fmt::Display for SettingProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` {}", self.place(), self.refusal)
    }
}
