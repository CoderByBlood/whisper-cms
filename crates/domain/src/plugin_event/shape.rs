//! What an event has, and whether what a subscriber uses fits it (research R3, R4).

use std::collections::BTreeMap;
use std::fmt;

use super::ValueName;
use crate::configuration::InvalidValue;
use crate::extension::{Need, ShownText};

/// What a value is, or each value of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ValueKind {
    /// Text.
    Text,
    /// A whole number of 64 bits, with a sign.
    Integer,
    /// A finite number.
    Number,
    /// True or false.
    Boolean,
}

impl ValueKind {
    /// Every kind there is.
    pub const ALL: [Self; 4] = [Self::Text, Self::Integer, Self::Number, Self::Boolean];

    /// Its name in manifests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }
}

/// The type of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueType {
    /// What it is.
    pub kind: ValueKind,
    /// Whether it is a list of such.
    pub list: bool,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.as_str())
            .and_then(|()| f.write_str(if self.list { "[]" } else { "" }))
    }
}

/// How an event has a value, or a subscriber uses one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueUse {
    /// Its type.
    pub of: ValueType,
    /// Whether it may be missing.
    pub optional: bool,
}

impl ValueUse {
    /// Reads a type as a manifest has it: `text`, `integer`, `number`, or `boolean`, then `[]` for a
    /// list, then `?` for a value that may be missing.
    ///
    /// ```
    /// use domain::plugin_event::{ValueKind, ValueUse};
    ///
    /// let tags = ValueUse::parse("text[]?")?;
    /// assert!(tags.of.kind == ValueKind::Text && tags.of.list && tags.optional);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let required = text.strip_suffix('?');
        let one = required.unwrap_or(text);
        let item = one.strip_suffix("[]");
        let name = item.unwrap_or(one);
        let kind = ValueKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == name);
        kind.map(|kind| Self {
            of: ValueType {
                kind,
                list: item.is_some(),
            },
            optional: required.is_some(),
        })
        .ok_or(InvalidValue::Malformed {
            reason: "must be `text`, `integer`, `number`, or `boolean`, with `[]` for a list, and `?` \
                     at the end if it may be missing",
        })
    }
}

impl fmt::Display for ValueUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.of
            .fmt(f)
            .and_then(|()| f.write_str(if self.optional { "?" } else { "" }))
    }
}

/// The values of an event, by their names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct EventShape(BTreeMap<ValueName, ValueUse>);

impl EventShape {
    /// The most values of an event.
    pub const VALUES: usize = 50;

    /// The shape with `values`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than [`Self::VALUES`].
    pub fn new(
        values: impl IntoIterator<Item = (ValueName, ValueUse)>,
    ) -> Result<Self, InvalidValue> {
        let values: BTreeMap<_, _> = values.into_iter().collect();
        if values.len() > Self::VALUES {
            Err(InvalidValue::TooMany { max: Self::VALUES })
        } else {
            Ok(Self(values))
        }
    }

    /// The values, in the order of their names.
    #[must_use]
    pub const fn values(&self) -> &BTreeMap<ValueName, ValueUse> {
        &self.0
    }

    /// Whether a subscriber that uses these values can be given every event of `declared`: each is
    /// there with the same type, and one that may be missing is used as such. Others do not matter.
    ///
    /// # Errors
    ///
    /// What does not fit, in the order of the names.
    pub fn fits(&self, declared: &Self) -> Result<(), Vec<Mismatch>> {
        let wrong: Vec<_> = self
            .0
            .iter()
            .filter_map(|(name, used)| {
                let value = name.clone();
                match declared.0.get(name) {
                    None => Some(Mismatch::NoValue { value }),
                    Some(found) if found.of != used.of => Some(Mismatch::OtherType {
                        value,
                        used: used.of,
                        declared: found.of,
                    }),
                    Some(found) if found.optional && !used.optional => {
                        Some(Mismatch::MayBeMissing { value })
                    }
                    Some(_) => None,
                }
            })
            .collect();
        if wrong.is_empty() { Ok(()) } else { Err(wrong) }
    }
}

/// An event that a plugin declares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declaration {
    /// Its values.
    pub shape: EventShape,
    /// What it means, for people.
    pub description: Option<ShownText>,
}

/// How a plugin subscribes to an event of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSubscription {
    /// The values that it uses, which are all that it gets.
    pub shape: EventShape,
    /// Whether it can do without the event.
    pub need: Need,
}

impl Default for PluginSubscription {
    fn default() -> Self {
        Self {
            shape: EventShape::default(),
            need: Need::Required,
        }
    }
}

/// Why a subscription does not fit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum Mismatch {
    /// The emitter is not there.
    #[error("the plugin that sends it is not installed, or not loaded")]
    NoEmitter,
    /// The emitter does not declare the event.
    #[error("that plugin does not declare this event")]
    NoEvent,
    /// The event does not have the value.
    #[error("the event has no value `{value}`")]
    NoValue {
        /// The value.
        value: ValueName,
    },
    /// The value is of another type.
    #[error("`{value}` is `{declared}`, and not `{used}`")]
    OtherType {
        /// The value.
        value: ValueName,
        /// Its type for the subscriber.
        used: ValueType,
        /// Its type for the emitter.
        declared: ValueType,
    },
    /// The value may be missing, and the subscriber does not expect that.
    #[error("`{value}` may be missing, and is used as if it were always there")]
    MayBeMissing {
        /// The value.
        value: ValueName,
    },
}
