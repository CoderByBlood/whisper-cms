//! Declarations of custom fields: their names, types, and rules (specs/013-custom-content-types
//! research R5 and R6, data-model.md `FieldName`, `FieldType`, `FieldRules`,
//! `FieldDeclaration`).

use std::collections::BTreeSet;
use std::fmt;

use super::{ContentKind, FieldValue, TermName};
use crate::configuration::InvalidValue;

/// A field's name: 1–64 lowercase ASCII letters, digits, and `_`, starting with a letter.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldName(String);

impl FieldName {
    /// The most characters a field name may have.
    pub const MAX: usize = 64;

    /// The field name `value`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::FieldName`] when it is not one.
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        let mut chars = value.chars();
        let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
        let rest = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if first && rest && value.len() <= Self::MAX {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidValue::FieldName)
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FieldName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for FieldName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FieldName").field(&self.0).finish()
    }
}

/// The type of a field's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldType {
    /// One line of text.
    Text,
    /// Text that may have line breaks.
    LongText,
    /// An integer.
    Integer,
    /// A finite number.
    Decimal,
    /// `true` or `false`.
    Boolean,
    /// A date, or a date and time.
    Date,
    /// One of a list of values.
    Choice,
    /// An `https` address.
    Address,
    /// A path in `media/` or an `https` address.
    Media,
    /// Another item.
    Reference,
}

impl FieldType {
    /// Every type, in the order of their settings in docs/guide/configuration.md.
    pub const ALL: [Self; 10] = [
        Self::Text,
        Self::LongText,
        Self::Integer,
        Self::Decimal,
        Self::Boolean,
        Self::Date,
        Self::Choice,
        Self::Address,
        Self::Media,
        Self::Reference,
    ];

    /// Its setting, as `type =` writes it: `text`, `long_text`, ….
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::LongText => "long_text",
            Self::Integer => "integer",
            Self::Decimal => "decimal",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::Choice => "choice",
            Self::Address => "address",
            Self::Media => "media",
            Self::Reference => "reference",
        }
    }

    /// The type whose setting is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == text)
    }

    /// What a value of the type is, for messages: `a string`, `an integer`, ….
    #[must_use]
    pub const fn expected(self) -> &'static str {
        match self {
            Self::Text | Self::LongText | Self::Choice => "a string",
            Self::Integer => "an integer",
            Self::Decimal => "a number",
            Self::Boolean => "`true` or `false`",
            Self::Date => "a date and time in UTC",
            Self::Address => "an `https://` address",
            Self::Media => "a medium: its file, or a table with `file`",
            Self::Reference => "the path of an item, such as `recipes/2026/soup`",
        }
    }

    /// Whether its values may be searched and sorted.
    #[must_use]
    pub const fn is_queryable(self) -> bool {
        !matches!(self, Self::LongText | Self::Address | Self::Media)
    }

    /// Whether its values are words, which a search may find: texts and choices.
    #[must_use]
    pub const fn is_searchable(self) -> bool {
        matches!(self, Self::Text | Self::LongText | Self::Choice)
    }

    /// Whether `min` and `max` apply to it: integers, numbers, and dates.
    #[must_use]
    pub const fn has_range(self) -> bool {
        matches!(self, Self::Integer | Self::Decimal | Self::Date)
    }

    /// Whether `min_length` and `max_length` apply to it.
    const fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::LongText)
    }
}

/// The rules of a field, each only for the types data-model.md names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldRules {
    /// The fewest characters of a text: 1–10,000.
    pub min_length: Option<usize>,
    /// The most characters of a text: 1–10,000.
    pub max_length: Option<usize>,
    /// The least integer, number, or date.
    pub min: Option<FieldValue>,
    /// The greatest integer, number, or date.
    pub max: Option<FieldValue>,
    /// The values of a choice: 1–100, each once, each 1–200 characters on one line.
    pub values: Vec<String>,
    /// The kinds a reference may point to: at least one.
    pub kinds: BTreeSet<ContentKind>,
    /// The fewest values of a list: 1–1,000.
    pub min_count: Option<usize>,
    /// The most values of a list: 1–1,000.
    pub max_count: Option<usize>,
}

/// A field's settings besides its name and type, each with its default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a setting of its own, which an owner writes as `true` or `false`"
)]
pub struct FieldOptions {
    /// Whether its value is a list of values of its type.
    pub list: bool,
    /// Whether every item must give it.
    pub required: bool,
    /// The value an item that does not give it has.
    pub default: Option<FieldValue>,
    /// Its rules.
    pub rules: FieldRules,
    /// Whether items may be found and sorted by it.
    pub queryable: bool,
    /// Whether a search finds items by the words in it.
    pub searchable: bool,
    /// The label editors show; its name when none.
    pub label: Option<TermName>,
}

/// Why a field's value is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FieldProblem {
    /// A value of another type.
    #[error("expected {expected}")]
    WrongType {
        /// What was expected.
        expected: String,
    },
    /// A one-line text with a line break.
    #[error("must be one line; declare the field `long_text` for several")]
    LineBreak,
    /// A text shorter than its field allows.
    #[error("must be at least {min} characters long")]
    TooShort {
        /// The fewest characters allowed.
        min: usize,
    },
    /// A text longer than its field allows.
    #[error("must be at most {max} characters long")]
    TooLong {
        /// The most characters allowed.
        max: usize,
    },
    /// A value below its field's minimum.
    #[error("is below the minimum, {min}")]
    BelowMin {
        /// The minimum, as written.
        min: String,
    },
    /// A value above its field's maximum.
    #[error("is above the maximum, {max}")]
    AboveMax {
        /// The maximum, as written.
        max: String,
    },
    /// Not one of a choice's values.
    #[error("must be one of {}", quoted(values))]
    NotAChoice {
        /// The values allowed.
        values: Vec<String>,
    },
    /// A list with fewer values than allowed.
    #[error("must list at least {min} values")]
    TooFewEntries {
        /// The fewest values allowed.
        min: usize,
    },
    /// A list with more values than allowed.
    #[error("must list at most {max} values")]
    TooManyEntries {
        /// The most values allowed.
        max: usize,
    },
    /// A list naming one value twice.
    #[error("lists the same value twice")]
    Duplicate,
    /// A reference to a kind its field does not take.
    #[error("must name an item of {}", quoted(allowed))]
    ReferenceKind {
        /// The folders of the kinds allowed.
        allowed: Vec<String>,
    },
    /// A field its type does not declare.
    #[error("is not a field of this type")]
    Unknown,
    /// A required field without a value.
    #[error("is required")]
    Missing,
}

/// `values` as `` `a`, `b`, or `c` ``.
fn quoted(values: &[String]) -> String {
    let quoted: Vec<String> = values.iter().map(|v| format!("`{v}`")).collect();
    quoted
        .split_last()
        .map_or_else(String::new, |(last, rest)| match rest.len() {
            0 => last.clone(),
            1 => format!("{} or {last}", rest.join("")),
            _ => format!("{}, or {last}", rest.join(", ")),
        })
}

/// A declared field of a content type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldDeclaration {
    name: FieldName,
    field_type: FieldType,
    options: FieldOptions,
}

/// The bounds of `min_length` and `max_length`.
const LENGTHS: (usize, usize) = (1, 10_000);
/// The bounds of `min_count` and `max_count`.
const COUNTS: (usize, usize) = (1, 1_000);
/// The most values a choice may have.
const MAX_CHOICES: usize = 100;

impl FieldDeclaration {
    /// The field `name`, of `field_type`, with `options`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::RuleNotAllowed`] for a rule its type, or a field without `list`, does
    /// not have; [`InvalidValue::RuleMissing`] for a choice without values or a reference
    /// without kinds; [`InvalidValue::OutOfRange`] for a length or count out of its bounds;
    /// [`InvalidValue::MinAboveMax`]; [`InvalidValue::TooMany`], [`InvalidValue::Duplicate`], or
    /// the errors of [`TermName::new`] for a choice's values; [`InvalidValue::RequiredWithDefault`];
    /// [`InvalidValue::NotQueryable`]; and [`InvalidValue::DefaultRefused`] for a default its own
    /// rules refuse.
    pub fn new(
        name: FieldName,
        field_type: FieldType,
        options: FieldOptions,
    ) -> Result<Self, InvalidValue> {
        let declaration = Self {
            name,
            field_type,
            options,
        };
        declaration
            .allowed_rules()
            .and_then(|()| declaration.bounded())
            .and_then(|()| declaration.choices())
            .and_then(|()| declaration.settings())
            .map(|()| declaration)
    }

    /// Checks that each rule given is one its type has, and that the rules its type needs are
    /// given.
    fn allowed_rules(&self) -> Result<(), InvalidValue> {
        let rules = &self.options.rules;
        let field_type = self.field_type;
        let ordered = |bound: &Option<FieldValue>| {
            bound
                .as_ref()
                .is_none_or(|value| value.field_type() == Some(field_type))
        };
        let given: [(&'static str, bool, bool); 8] = [
            (
                "min_length",
                rules.min_length.is_some(),
                field_type.is_text(),
            ),
            (
                "max_length",
                rules.max_length.is_some(),
                field_type.is_text(),
            ),
            (
                "min",
                rules.min.is_some(),
                field_type.has_range() && ordered(&rules.min),
            ),
            (
                "max",
                rules.max.is_some(),
                field_type.has_range() && ordered(&rules.max),
            ),
            (
                "values",
                !rules.values.is_empty(),
                field_type == FieldType::Choice,
            ),
            (
                "kinds",
                !rules.kinds.is_empty(),
                field_type == FieldType::Reference,
            ),
            ("min_count", rules.min_count.is_some(), self.options.list),
            ("max_count", rules.max_count.is_some(), self.options.list),
        ];
        let refused = given.iter().find(|(_, set, allowed)| *set && !*allowed);
        let needed = [
            ("values", FieldType::Choice, rules.values.is_empty()),
            ("kinds", FieldType::Reference, rules.kinds.is_empty()),
        ]
        .into_iter()
        .find(|(_, of, missing)| *of == field_type && *missing);
        match (refused, needed) {
            (Some((rule, _, _)), _) => Err(InvalidValue::RuleNotAllowed {
                rule,
                field_type: if rule.ends_with("_count") {
                    "single-valued"
                } else {
                    field_type.as_str()
                },
            }),
            (None, Some((rule, _, _))) => Err(InvalidValue::RuleMissing {
                rule,
                field_type: field_type.as_str(),
            }),
            (None, None) => Ok(()),
        }
    }

    /// Checks the bounds of each length and count, and that no minimum is above its maximum.
    fn bounded(&self) -> Result<(), InvalidValue> {
        let rules = &self.options.rules;
        let within = |value: Option<usize>, (min, max): (usize, usize)| {
            value.is_none_or(|value| (min..=max).contains(&value))
        };
        let range = |(min, max): (usize, usize)| InvalidValue::OutOfRange {
            min: min as u64,
            max: max as u64,
        };
        let above =
            |min: Option<usize>, max: Option<usize>| min.zip(max).is_some_and(|(a, b)| a > b);
        if !within(rules.min_length, LENGTHS) || !within(rules.max_length, LENGTHS) {
            Err(range(LENGTHS))
        } else if !within(rules.min_count, COUNTS) || !within(rules.max_count, COUNTS) {
            Err(range(COUNTS))
        } else if above(rules.min_length, rules.max_length)
            || above(rules.min_count, rules.max_count)
            || rules
                .min
                .as_ref()
                .zip(rules.max.as_ref())
                .is_some_and(|(a, b)| a > b)
        {
            Err(InvalidValue::MinAboveMax)
        } else {
            Ok(())
        }
    }

    /// Checks a choice's values.
    fn choices(&self) -> Result<(), InvalidValue> {
        let values = &self.options.rules.values;
        let unique: BTreeSet<&String> = values.iter().collect();
        if values.len() > MAX_CHOICES {
            Err(InvalidValue::TooMany { max: MAX_CHOICES })
        } else if unique.len() < values.len() {
            Err(InvalidValue::Duplicate)
        } else {
            values
                .iter()
                .try_for_each(|value| TermName::new(value.as_str()).map(drop))
        }
    }

    /// Checks `required`, `queryable`, `searchable`, and the default.
    fn settings(&self) -> Result<(), InvalidValue> {
        let options = &self.options;
        if options.required && options.default.is_some() {
            Err(InvalidValue::RequiredWithDefault)
        } else if options.queryable && !self.field_type.is_queryable() {
            Err(InvalidValue::NotQueryable {
                field_type: self.field_type.as_str(),
            })
        } else if options.searchable && !self.field_type.is_searchable() {
            Err(InvalidValue::NotSearchable {
                field_type: self.field_type.as_str(),
            })
        } else {
            options
                .default
                .as_ref()
                .map_or(Ok(()), |default| self.check(default))
                .map_err(|problem| InvalidValue::DefaultRefused {
                    reason: problem.to_string(),
                })
        }
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &FieldName {
        &self.name
    }

    /// Its type.
    #[must_use]
    pub const fn field_type(&self) -> FieldType {
        self.field_type
    }

    /// Its settings besides its name and type.
    #[must_use]
    pub const fn options(&self) -> &FieldOptions {
        &self.options
    }

    /// The label editors show: its label, or its name.
    #[must_use]
    pub fn label(&self) -> &str {
        self.options
            .label
            .as_ref()
            .map_or(self.name.as_str(), TermName::as_str)
    }

    /// Checks `value` against its type and rules: a list of single values within its counts,
    /// each once, when it has `list`, or a single value.
    ///
    /// # Errors
    ///
    /// The [`FieldProblem`] of the first rule broken.
    pub fn check(&self, value: &FieldValue) -> Result<(), FieldProblem> {
        let rules = &self.options.rules;
        match (self.options.list, value) {
            (true, FieldValue::List(values)) => {
                let min = rules.min_count.unwrap_or(COUNTS.0);
                let max = rules.max_count.unwrap_or(COUNTS.1);
                let unique: BTreeSet<&FieldValue> = values.iter().collect();
                if values.len() < min {
                    Err(FieldProblem::TooFewEntries { min })
                } else if values.len() > max {
                    Err(FieldProblem::TooManyEntries { max })
                } else if unique.len() < values.len() {
                    Err(FieldProblem::Duplicate)
                } else {
                    values.iter().try_for_each(|value| self.check_one(value))
                }
            }
            (true, _) => Err(FieldProblem::WrongType {
                expected: format!("an array of {}", self.field_type.expected()),
            }),
            (false, value) => self.check_one(value),
        }
    }

    /// Checks one value, that of the field or one of its list, against its type and rules.
    ///
    /// # Errors
    ///
    /// The first rule it breaks.
    pub fn check_one(&self, value: &FieldValue) -> Result<(), FieldProblem> {
        let rules = &self.options.rules;
        let length = |text: &super::FieldText| {
            let count = text.as_str().chars().count();
            match (rules.min_length, rules.max_length) {
                (Some(min), _) if count < min => Err(FieldProblem::TooShort { min }),
                (_, Some(max)) if count > max => Err(FieldProblem::TooLong { max }),
                _ => Ok(()),
            }
        };
        match value {
            _ if value.field_type() != Some(self.field_type) => Err(FieldProblem::WrongType {
                expected: self.field_type.expected().to_owned(),
            }),
            FieldValue::Text(text) if text.has_line_break() => Err(FieldProblem::LineBreak),
            FieldValue::Text(text) | FieldValue::LongText(text) => length(text),
            FieldValue::Integer(_) | FieldValue::Decimal(_) | FieldValue::Date(_) => {
                match (&rules.min, &rules.max) {
                    (Some(min), _) if value < min => Err(FieldProblem::BelowMin {
                        min: min.to_string(),
                    }),
                    (_, Some(max)) if value > max => Err(FieldProblem::AboveMax {
                        max: max.to_string(),
                    }),
                    _ => Ok(()),
                }
            }
            FieldValue::Choice(choice) if !rules.values.contains(choice) => {
                Err(FieldProblem::NotAChoice {
                    values: rules.values.clone(),
                })
            }
            FieldValue::Reference(target) if !rules.kinds.contains(&target.kind()) => {
                Err(FieldProblem::ReferenceKind {
                    allowed: rules.kinds.iter().map(|k| k.folder().to_owned()).collect(),
                })
            }
            _ => Ok(()),
        }
    }
}
