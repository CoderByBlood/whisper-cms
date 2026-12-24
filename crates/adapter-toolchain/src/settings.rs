//! The settings that a project declares, in either language, read with the function that reads those of a
//! manifest, so that both are refused for the same reasons (specs/029-extension-configuration research R10).

use std::fmt;
use std::path::Path;

use application::configuration::{Key, Node, Position, Problem, Value};
use application::extensions::declarations;
use domain::setting::SettingDeclarations;
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Unexpected, Visitor};

/// A value of JSON whose names are in the order in which they are written, each of them once.
#[derive(Clone, Debug)]
pub struct Ordered(pub Value);

/// `value` as part of a file. Projects tell of their settings by name, and not by line.
pub fn node(value: Value) -> Node {
    Node {
        position: Position::new(1, 1),
        value,
    }
}

/// `value` with its `name`.
pub fn named(name: &str, value: Value) -> (Key, Node) {
    let key = Key {
        name: name.to_owned(),
        position: Position::new(1, 1),
    };
    (key, node(value))
}

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Any).map(Self)
    }
}

/// Reads an [`Ordered`].
struct Any;

impl<'de> Visitor<'de> for Any {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a whole number of at most {}", i64::MAX)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Boolean(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Integer(value))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        let read = i64::try_from(value).map(Value::Integer);
        read.map_err(|_| E::invalid_value(Unexpected::Unsigned(value), &self))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Nothing)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut all = Vec::new();
        while let Some(Ordered(item)) = items.next_element()? {
            all.push(node(item));
        }
        Ok(Value::Array(all))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut names: A) -> Result<Value, A::Error> {
        let mut all: Vec<(Key, Node)> = Vec::new();
        while let Some((name, Ordered(value))) = names.next_entry::<String, _>()? {
            if all.iter().any(|(key, _)| key.name == name) {
                return Err(A::Error::custom(format!("`{name}` is there twice")));
            }
            all.push(named(&name, value));
        }
        Ok(Value::Table(all))
    }
}

/// The settings that `all` declares, each a table of a manifest by its name, or what is wrong with them.
pub fn declared(all: Vec<(Key, Node)>) -> Result<SettingDeclarations, String> {
    let table = node(Value::Table(all));
    declarations(Path::new(""), "settings", &table).map_err(|problems| {
        let problems: Vec<_> = problems.iter().map(told).collect();
        problems.join("\n")
    })
}

/// `problem` in a line.
fn told(problem: &Problem) -> String {
    let expected = problem.expected.as_ref();
    let expected = expected.map(|expected| format!("; expected {expected}"));
    let help = problem.help.as_ref().map(|help| format!("; {help}"));
    [Some(problem.message.clone()), expected, help]
        .into_iter()
        .flatten()
        .collect()
}
