//! The settings that a project declares, in either language, read with the function that reads those of a
//! manifest, so that both are refused for the same reasons (specs/029-extension-configuration research R10).

use std::fmt;
use std::path::Path;

use application::configuration::{Key, Node, Position, Problem, Value};
use application::extensions::{
    ToolchainError, component_declarations, crawler_declaration, declarations, media_declaration,
};
use domain::component::OfferedComponents;
use domain::configuration::CrawlerRules;
use domain::extension::project::{Language, Setting};
use domain::media::MediaProvider;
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

/// What a project says about its components, media, and crawlers, each as it was read, if it is there.
#[derive(Default)]
pub struct Said {
    /// The components.
    pub components: Option<serde_json::Result<Ordered>>,
    /// The media.
    pub media: Option<serde_json::Result<Ordered>>,
    /// What crawlers may not read.
    pub discovery: Option<serde_json::Result<Ordered>>,
}

impl Said {
    /// All of it as a project in `language` has it, or what is wrong with one.
    pub fn check(
        self,
        language: Language,
    ) -> Result<(OfferedComponents, Option<MediaProvider>, CrawlerRules), ToolchainError> {
        let source = |setting: Setting| setting.source(language);
        let components = source(Setting::Components);
        let components = said(components, self.components, component_declarations)?;
        let media = said(source(Setting::Media), self.media, media_declaration)?;
        let discovery = source(Setting::Discovery);
        let crawlers = said(discovery, self.discovery, crawler_declaration)?;
        Ok((
            components.unwrap_or_default(),
            media,
            crawlers.unwrap_or_default(),
        ))
    }
}

/// What `check` makes of what was `read`, which the project has as `setting`, or what is wrong with it.
fn said<T>(
    setting: &str,
    read: Option<serde_json::Result<Ordered>>,
    check: impl FnOnce(&Path, &str, &Node) -> Result<T, Vec<Problem>>,
) -> Result<Option<T>, ToolchainError> {
    let refused = |reason: String| ToolchainError::Refused { reason };
    let Some(read) = read else {
        return Ok(None);
    };
    let Ordered(value) = read.map_err(|error| refused(format!("`{setting}`: {error}")))?;
    let checked = check(Path::new(""), setting, &node(value));
    checked.map(Some).map_err(|problems| {
        let problems: Vec<_> = problems.iter().map(told).collect();
        refused(problems.join("\n"))
    })
}

/// A `package.json`, as far as it is about components, media, and crawlers, in its order.
#[derive(serde::Deserialize)]
struct Package {
    whispercms: Ours,
}

/// Its `whispercms`.
#[derive(serde::Deserialize)]
struct Ours {
    components: Option<Ordered>,
    media: Option<Ordered>,
    discovery: Option<Ordered>,
}

/// What the `package.json` with `text` says about components, media, and crawlers, in its order.
pub fn in_package(text: &[u8]) -> Said {
    let package: serde_json::Result<Package> = serde_json::from_slice(text);
    match package {
        Ok(Package { whispercms }) => Said {
            components: whispercms.components.map(Ok),
            media: whispercms.media.map(Ok),
            discovery: whispercms.discovery.map(Ok),
        },
        Err(error) => Said {
            components: Some(Err(error)),
            ..Said::default()
        },
    }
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
