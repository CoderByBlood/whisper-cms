//! An event as it is emitted, and as a subscriber gets it (research R1, R2, R9).

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

use super::{
    Declaration, EmitRefusal, EventShape, LocalEventName, PluginEventName, ValueKind, ValueName,
    ValueType,
};
use crate::policy::ExtensionId;

/// The most that plugin events may be. Sizes are in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmitLimits;

impl EmitLimits {
    /// The events that one handler may emit.
    pub const EVENTS: usize = 16;
    /// The events that a plugin may declare, and those that it may subscribe to.
    pub const DECLARED: usize = 50;
    /// The data of an event, as JSON.
    pub const DATA: usize = 16 << 10;
    /// One value of it, as JSON.
    pub const VALUE: usize = 4 << 10;
    /// An event as it is emitted, which may be written with escapes.
    pub const BYTES: usize = 128 << 10;
}

/// The names of an event as it is emitted: `event` and `data`.
const FIELDS: usize = 2;

/// An event that a plugin emitted, whose values are those that it declares. Each is kept as
/// canonical JSON, the same bytes on every platform.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Emission {
    event: LocalEventName,
    values: BTreeMap<ValueName, String>,
}

impl Emission {
    /// Reads and checks the event in `bytes`, `{"event":"<name>","data":{…}}`, of a plugin with the
    /// events `declared`.
    ///
    /// # Errors
    ///
    /// Every [`EmitRefusal`] but [`EmitRefusal::TooMany`].
    pub fn parse(
        bytes: &[u8],
        declared: &BTreeMap<LocalEventName, Declaration>,
    ) -> Result<Self, EmitRefusal> {
        if bytes.len() > EmitLimits::BYTES {
            return Err(EmitRefusal::TooLarge);
        }
        let mut fields: Map<String, Json> =
            serde_json::from_slice(bytes).or(Err(EmitRefusal::Malformed))?;
        let (name, data) = (fields.remove("event"), fields.remove("data"));
        let (Some(Json::String(name)), Some(Json::Object(data)), true) =
            (name, data, fields.is_empty())
        else {
            return Err(EmitRefusal::Malformed);
        };
        let known = LocalEventName::new(&name).ok();
        let (event, declaration) = known
            .and_then(|name| declared.get_key_value(&name))
            .ok_or(EmitRefusal::NotDeclared)?;
        // Of what is there twice, the parser keeps only the last.
        if keys(bytes) != FIELDS + data.len() {
            return Err(EmitRefusal::Values);
        }
        let values = checked(data, &declaration.shape)?;
        let frame = "{}".len() + values.len().saturating_sub(1);
        let each = |(name, value): (&ValueName, &String)| name.as_str().len() + 3 + value.len();
        if frame + values.iter().map(each).sum::<usize>() > EmitLimits::DATA {
            return Err(EmitRefusal::TooLarge);
        }
        Ok(Self {
            event: event.clone(),
            values,
        })
    }

    /// Which event it is.
    #[must_use]
    pub const fn event(&self) -> &LocalEventName {
        &self.event
    }

    /// It as test files and reports have it: `{"event":"<name>","values":{…}}`.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let values = self.values.iter().map(|(name, value)| {
            // What was written as JSON is read as it.
            let value = serde_json::from_str(value).unwrap_or_default();
            (name.to_string(), value)
        });
        serde_json::json!({ "event": self.event.as_str(), "values": values.collect::<Map<_, _>>() })
    }

    /// This event of `emitter` as a subscriber gets it that uses the values of `shape`.
    #[must_use]
    pub fn for_subscriber(&self, emitter: &ExtensionId, shape: &EventShape) -> PluginEvent {
        let name = PluginEventName::new(emitter.clone(), self.event.clone());
        let used = |(name, _): &(&ValueName, &String)| shape.values().contains_key(*name);
        let data = object(self.values.iter().filter(used));
        // No character of a name is written with an escape.
        let data = format!(r#"{{"event":"{name}","data":{data}}}"#);
        PluginEvent { name, data }
    }
}

/// How many names `json` has, which is valid: as many as colons outside of texts.
fn keys(json: &[u8]) -> usize {
    let (mut found, mut in_text, mut escaped) = (0, false, false);
    for byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => in_text = !in_text,
            b':' if !in_text => found += 1,
            _ => {}
        }
    }
    found
}

/// `values` as an object of JSON. Their names need no escapes.
fn object<'a>(values: impl Iterator<Item = (&'a ValueName, &'a String)>) -> String {
    let values: Vec<_> = values
        .map(|(name, value)| format!(r#""{name}":{value}"#))
        .collect();
    format!("{{{}}}", values.join(","))
}

/// The values of `data` as canonical JSON, if they are those of `shape`.
fn checked(
    mut data: Map<String, Json>,
    shape: &EventShape,
) -> Result<BTreeMap<ValueName, String>, EmitRefusal> {
    let mut values = BTreeMap::new();
    for (name, declared) in shape.values() {
        match data.remove(name.as_str()) {
            Some(given) => {
                let value = canonical(given, declared.of).ok_or(EmitRefusal::Values)?;
                if value.len() > EmitLimits::VALUE {
                    return Err(EmitRefusal::TooLarge);
                }
                values.insert(name.clone(), value);
            }
            None if declared.optional => {}
            None => return Err(EmitRefusal::Values),
        }
    }
    if data.is_empty() {
        Ok(values)
    } else {
        Err(EmitRefusal::Values)
    }
}

impl ValueType {
    /// Whether `given` is of this type.
    ///
    /// ```
    /// use domain::plugin_event::ValueUse;
    ///
    /// let numbers = ValueUse::parse("number[]")?.of;
    /// assert!(numbers.admits(&serde_json::json!([1, 2.5])));
    /// assert!(!numbers.admits(&serde_json::json!(1)));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn admits(self, given: &Json) -> bool {
        canonical(given.clone(), self).is_some()
    }
}

/// `given` as canonical JSON, if it is `of` this type.
fn canonical(given: Json, of: ValueType) -> Option<String> {
    let one = |given: &Json| match (of.kind, given) {
        (ValueKind::Text, Json::String(_)) | (ValueKind::Boolean, Json::Bool(_)) => {
            Some(given.to_string())
        }
        (ValueKind::Integer, Json::Number(number)) => {
            number.as_i64().map(|number| number.to_string())
        }
        (ValueKind::Number, Json::Number(number)) => {
            number.as_f64().map(|number| Json::from(number).to_string())
        }
        _ => None,
    };
    match (of.list, given) {
        (true, Json::Array(items)) => {
            let items: Option<Vec<_>> = items.iter().map(one).collect();
            items.map(|items| format!("[{}]", items.join(",")))
        }
        (true, _) => None,
        (false, given) => one(&given),
    }
}

/// An event of another plugin, as a subscriber gets it. Only [`Emission::for_subscriber`] makes
/// one, so nothing gets in that was not declared.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PluginEvent {
    name: PluginEventName,
    data: String,
}

impl PluginEvent {
    /// The number by which a handler is told that its event is one of another plugin.
    pub const NUMBER: i32 = 7;

    /// Its full name.
    #[must_use]
    pub const fn name(&self) -> &PluginEventName {
        &self.name
    }

    /// What `whispercms:events.read` gives: `{"event":"<full name>","data":{…}}`.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }
}
