//! The values that authors give a component, each an attribute of its tag
//! (specs/036-content-components research R5).

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::configuration::InvalidValue;
use crate::content::Written;
use crate::setting::{About, GroupField, SettingName, SettingType, table};
use crate::template::Value;

/// The values of one use of a component, by their names. One that is not given and has no default is not there.
/// Numbers are numbers, `true` and `false` are such, and everything else is text: a date in RFC 3339, an address
/// as it was written, or as it leads once that was answered.
pub type Values = BTreeMap<String, Value>;

/// The name that no value can have, as the inside has it.
pub(super) const INSIDE: &str = "inside";

/// What a plugin declares about a value of a component. Its rules are those of the settings of extensions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentValue(GroupField);

/// `text` with each line break, and the spaces around it, as one space.
fn one_line(text: &str) -> Cow<'_, str> {
    if !text.contains(['\n', '\r']) {
        return Cow::Borrowed(text);
    }
    let lines = text.split(['\n', '\r']).map(str::trim);
    let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
    Cow::Owned(lines.join(" "))
}

/// What is wrong with the use of a value. It never has the value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValueFault {
    /// The component has no such value.
    #[error("is not a value of this component")]
    Unknown,
    /// It is there twice, and HTML would take the first in silence.
    #[error("is given twice")]
    Twice,
    /// It is needed and not there.
    #[error("is required")]
    Missing,
    /// It is not of its type, or breaks a rule of it, as the text says.
    #[error("{0}")]
    Refused(String),
}

/// A value of a use that is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueProblem {
    /// The name of the value, as the author wrote it, or as it was declared if it is not there.
    pub name: String,
    /// What is wrong with it.
    pub fault: ValueFault,
}

impl ComponentValue {
    /// The types that a value can have, in the order of the documentation.
    pub const TYPES: [SettingType; 8] = [
        SettingType::Text,
        SettingType::Integer,
        SettingType::Decimal,
        SettingType::Boolean,
        SettingType::Choice,
        SettingType::Date,
        SettingType::Address,
        SettingType::Media,
    ];

    /// The value that is declared as `field` is.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a type that is not one of [`Self::TYPES`], for a list, for the name `inside`,
    /// and for a default of a `media` that is no full address: the plugin does not know the files of a site.
    pub fn new(field: GroupField) -> Result<Self, InvalidValue> {
        let single = field.single();
        let value = single.default().map(|value| value.given_at(None));
        let is_file = |text: &str| !text.starts_with("https://");
        let reason = if !Self::TYPES.contains(&single.setting_type()) {
            "must be a `text`, `integer`, `decimal`, `boolean`, `choice`, `date`, `address`, or `media`"
        } else if single.is_list() {
            "cannot be a list, as an attribute has one value"
        } else if field.name().as_str() == INSIDE {
            "cannot be a value, as `{{ inside }}` is what stands between the tags"
        } else if single.setting_type() == SettingType::Media
            && value.as_ref().and_then(Value::written).is_some_and(is_file)
        {
            "has a default that is no `https://` address: a plugin does not know the files of a site"
        } else {
            return Ok(Self(field));
        };
        Err(InvalidValue::Malformed { reason })
    }

    /// Its name, which is that of the attribute.
    #[must_use]
    pub const fn name(&self) -> &SettingName {
        self.0.name()
    }

    /// Its type.
    #[must_use]
    pub const fn of(&self) -> SettingType {
        self.0.single().setting_type()
    }

    /// What it says to people, and whether every use must give it.
    #[must_use]
    pub const fn about(&self) -> &About {
        self.0.about()
    }

    /// Its type with its rules, as settings have them.
    #[must_use]
    pub const fn field(&self) -> &GroupField {
        &self.0
    }

    /// The value it has in a use that does not give it.
    #[must_use]
    pub fn default(&self) -> Option<Value> {
        let default = self.0.single().default();
        default.map(|value| value.given_at(None))
    }

    /// The table of the declaration in the component at `path` of a manifest.
    pub(super) fn to_toml(&self, path: &str) -> String {
        let path = format!("{path}.values.{}", self.name().as_str());
        table(&path, self.about(), self.0.single())
    }

    /// The value that `text`, the text of an attribute, is.
    pub(super) fn read(&self, text: &str) -> Result<Value, ValueFault> {
        let of = self.of();
        let trimmed = text.trim();
        let lines = one_line(text);
        let written = match of {
            SettingType::Integer => trimmed.parse().ok().map(Written::Integer),
            SettingType::Decimal => { trimmed.parse().ok() }
                .filter(|number: &f64| number.is_finite())
                .map(Written::Decimal),
            SettingType::Boolean => match trimmed {
                "" | "true" => Some(Written::Boolean(true)),
                "false" => Some(Written::Boolean(false)),
                _ => None,
            },
            SettingType::Date => Some(Written::Date(trimmed)),
            // Where these lead is a question of the file that they are written in.
            SettingType::Address | SettingType::Media if trimmed.is_empty() => {
                return Err(ValueFault::Refused(InvalidValue::Empty.to_string()));
            }
            SettingType::Address | SettingType::Media => return Ok(Value::text(trimmed)),
            // A tag can be written over several lines, which a text of one line cannot have.
            _ => Some(Written::Text(&lines)),
        };
        let refused = || ValueFault::Refused(format!("must be {}", of.expected()));
        let checked = self.0.check(&written.ok_or_else(refused)?);
        checked
            .map_err(|problems| {
                let problems = problems.iter().map(|problem| problem.refusal.to_string());
                ValueFault::Refused(problems.collect())
            })?
            .map(|value| value.given_at(None))
            .ok_or_else(refused)
    }

    /// The attribute that gives it a value which fits.
    pub(super) fn example(&self) -> String {
        let name = self.name().as_str();
        let text = match self.of() {
            SettingType::Boolean => return name.to_owned(),
            SettingType::Media => "https://example.com/picture.png".to_owned(),
            _ => self.0.single().plain_example(0),
        };
        let text = text
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;");
        format!("{name}=\"{text}\"")
    }
}
