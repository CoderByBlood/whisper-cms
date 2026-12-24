//! The events of plugins in an `AssemblyScript` project: what `package.json` declares of them, the classes
//! that the build writes for them into `assembly/events.ts`, and what calls their handlers
//! (specs/081-plugin-events research R11, contracts/sdk.md).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::marker::PhantomData;
use std::path::Path;

use application::extensions::ToolchainError;
use domain::extension::EventName;
use domain::plugin_event::{ValueKind, ValueUse};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};

use crate::assemblyscript::{START, export};
use crate::assemblyscript_services::HANDLER;
use crate::declared::Declared;
use crate::run::replace_file;

/// The file with the classes, in the project.
const FILE: Generated = Generated {
    file: "assembly/events.ts",
    holds: "classes of the events",
};

/// The first line of each file that the build writes, by which the build knows it as its own.
const WRITTEN: &str = "// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.";

/// Words that `AssemblyScript` reserves, which a parameter cannot be called.
const RESERVED: [&str; 38] = [
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
];

/// The words after those that are also reserved.
const ALSO_RESERVED: [&str; 8] = [
    "implements",
    "interface",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "await",
];

/// A file of a project that the build writes from its `package.json`.
#[derive(Clone, Copy, Debug)]
pub struct Generated {
    /// Its path, in the project.
    pub file: &'static str,
    /// What it holds.
    pub holds: &'static str,
}

impl Generated {
    /// Writes `text` into it in `project`, if there is `any`, or was. One that the build did not write is
    /// never changed.
    pub fn write(&self, project: &Path, any: bool, text: &str) -> Result<(), ToolchainError> {
        let Self { file, holds } = self;
        let path = project.join(file);
        let before = fs::read_to_string(&path).ok();
        let ours = before.as_ref().map(|text| text.starts_with(WRITTEN));
        if !any && ours != Some(true) {
            return Ok(());
        }
        if ours == Some(false) {
            return Err(refused(format!(
                "`{file}` exists, and the build did not write it: it writes the {holds} that \
                 `package.json` declares there; give your file another name"
            )));
        }
        let text = format!("{WRITTEN}\n{text}");
        if before.as_ref() == Some(&text) {
            return Ok(());
        }
        let unwritten = |error| ToolchainError::Failed {
            output: format!("`{}` cannot be written: {error}", path.display()),
        };
        replace_file(&path, text.as_bytes()).map_err(unwritten)
    }
}

/// The names of an object of JSON with their values, in the order in which they are written: that of the
/// parameters of a constructor.
#[derive(Debug)]
pub struct InOrder<T>(pub Vec<(String, T)>);

impl<T> Default for InOrder<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for InOrder<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Names(PhantomData))
    }
}

/// Reads an [`InOrder`].
struct Names<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for Names<T> {
    type Value = InOrder<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut all = Vec::new();
        while let Some(entry) = map.next_entry()? {
            all.push(entry);
        }
        Ok(InOrder(all))
    }
}

/// `package.json`, as far as it is about events of plugins.
#[derive(Debug, Default, serde::Deserialize)]
struct Package {
    #[serde(default)]
    whispercms: Ours,
}

/// Its `whispercms`.
#[derive(Debug, Default, serde::Deserialize)]
struct Ours {
    #[serde(default)]
    emits: InOrder<Own>,
    #[serde(default)]
    listens: InOrder<Others>,
}

/// What is said of an event that the plugin emits.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    description: Option<String>,
    #[serde(default)]
    values: InOrder<String>,
    #[serde(rename = "as")]
    class: Option<String>,
}

/// What is said of an event of another plugin.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Others {
    #[serde(default)]
    values: InOrder<String>,
    #[serde(rename = "as")]
    class: Option<String>,
}

/// The class of one event.
#[derive(Debug)]
struct Class {
    /// Its name, such as `ProductViewed`.
    name: String,
    /// The event's name, as it is declared.
    event: String,
    /// Whether the event is one of another plugin.
    listens: bool,
    /// What the event means.
    about: Option<String>,
    /// The values, in the order in which they are declared.
    values: Vec<(String, ValueUse)>,
}

/// What a project declares of events of plugins, and the classes for them.
#[derive(Debug, Default)]
pub struct Classes {
    /// What the manifest says.
    pub declared: Declared,
    classes: Vec<Class>,
}

/// Whether `AssemblyScript` reserves `name`, so that nothing can be called that.
pub fn reserved(name: &str) -> bool {
    RESERVED.contains(&name) || ALSO_RESERVED.contains(&name)
}

fn refused(reason: String) -> ToolchainError {
    ToolchainError::Refused { reason }
}

/// The name of the class for `event`, whose own name has parts of lower-case letters.
fn class_of(event: &str) -> String {
    let own = event.rsplit(':').next().unwrap_or_default();
    own.split(['.', '-']).map(capitalized).collect()
}

/// `word` with a capital at its beginning.
pub fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

impl Class {
    /// The name of the function that handles the event.
    fn handler(&self) -> String {
        let mut letters = self.name.chars();
        let first = letters.next().map(|letter| letter.to_ascii_lowercase());
        first.into_iter().chain(letters).collect()
    }

    /// Where `package.json` declares it.
    fn place(&self) -> String {
        let list = if self.listens { "listens" } else { "emits" };
        format!("`{}` of `whispercms.{list}` of `package.json`", self.event)
    }

    /// Why the class cannot have its name, given the names `taken` of the classes before it.
    fn misnamed(&self, taken: &mut BTreeMap<String, String>) -> Option<String> {
        let place = self.place();
        let letters = self.name.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let named = self
            .name
            .starts_with(|first: char| first.is_ascii_uppercase());
        if !letters || !named {
            let name = &self.name;
            return Some(format!(
                "{place} has the name `{name}`, which a class cannot have: `as` must be letters and \
                 digits that begin with a capital, such as `ProductViewed`"
            ));
        }
        let handler = self.handler();
        let hosts = EventName::ALL.iter().any(|event| export(*event) == handler);
        if self.listens && (hosts || [START, HANDLER, "memory"].contains(&handler.as_str())) {
            return Some(format!(
                "{place} would be handled by `{handler}`, which has another meaning; give it another \
                 name with `\"as\"`, such as `\"as\": \"Their{}\"`",
                self.name
            ));
        }
        taken.insert(self.name.clone(), place.clone()).map(|before| {
            format!(
                "{before} and {place} would both have the class `{}`; give one of them another name \
                 with `\"as\"`",
                self.name
            )
        })
    }

    /// The class, as `AssemblyScript`.
    fn text(&self) -> String {
        let (event, name) = (&self.event, &self.name);
        let about = self.about.as_ref().map(|about| about.replace("*/", "* /"));
        let about = about.unwrap_or_else(|| format!("The event `{event}`."));
        let fields: Vec<_> = self
            .values
            .iter()
            .map(|(name, of)| field(name, *of))
            .collect();
        let required = || self.values.iter().filter(|(_, of)| !of.optional);
        let taken: Vec<_> = required()
            .map(|(name, of)| format!("{}: {}", parameter(name), written(*of)))
            .collect();
        let set: Vec<_> = required()
            .map(|(name, _)| format!("    this.{} = {};\n", member(name), parameter(name)))
            .collect();
        let use_of = if self.listens {
            self.reader()
        } else {
            self.sender()
        };
        format!(
            "/** {about} */\nexport class {name} {{\n  /** Its name. */\n  \
             static readonly NAME: string = \"{event}\";\n{}\n  constructor({}) {{\n{}  }}\n\n{use_of}}}\n",
            fields.concat(),
            taken.join(", "),
            set.concat(),
        )
    }

    /// The method that emits it.
    fn sender(&self) -> String {
        let add = |(name, of): &(String, ValueUse)| {
            let (field, method) = (member(name), method(*of));
            let method = capitalized(&method);
            if !of.optional {
                format!("    values.add{method}(\"{name}\", this.{field});\n")
            } else if nullable(*of) {
                format!(
                    "    const {field}_ = this.{field};\n    \
                     if ({field}_ != null) values.add{method}(\"{name}\", {field}_);\n"
                )
            } else {
                format!(
                    "    if (this.{}) values.add{method}(\"{name}\", this.{field});\n",
                    has(name)
                )
            }
        };
        let values: Vec<_> = self.values.iter().map(add).collect();
        format!(
            "  /** Sends it to the plugins that listen to it, after the handlers of the current event. */\n  \
             emit(): Emitted {{\n    const values = new PluginValues();\n{}    \
             return values.emit({}.NAME);\n  }}\n",
            values.concat(),
            self.name
        )
    }

    /// The function that reads it.
    fn reader(&self) -> String {
        let name = &self.name;
        let read = |(name, of): &(String, ValueUse)| format!("values.{}(\"{name}\")", method(*of));
        let required = self.values.iter().filter(|(_, of)| !of.optional);
        let required: Vec<_> = required.map(read).collect();
        let optional = self.values.iter().filter(|(_, of)| of.optional);
        let optional = optional.map(|value| {
            let (name, of) = value;
            let there = if nullable(*of) {
                String::new()
            } else {
                format!("\n      event.{} = true;", has(name))
            };
            format!(
                "    if (values.has(\"{name}\")) {{\n      event.{} = {};{there}\n    }}\n",
                member(name),
                read(value)
            )
        });
        let optional: Vec<_> = optional.collect();
        format!(
            "  /** Reads it from its values; only what the build writes calls it. */\n  \
             static read(values: PluginValues): {name} {{\n    \
             const event = new {name}({});\n{}    return event;\n  }}\n",
            required.join(", "),
            optional.concat()
        )
    }
}

/// The type of the field for a value.
fn written(of: ValueUse) -> String {
    let item = match of.of.kind {
        ValueKind::Text => "string",
        ValueKind::Integer => "i64",
        ValueKind::Number => "f64",
        ValueKind::Boolean => "bool",
    };
    let list = if of.of.list { "[]" } else { "" };
    format!("{item}{list}")
}

/// The method of `PluginValues` that reads a value, and with `add` and a capital the one that adds it.
fn method(of: ValueUse) -> String {
    let item = of.of.kind.as_str();
    format!("{item}{}", if of.of.list { "s" } else { "" })
}

/// Whether the field for a value that may be missing can be `null`.
fn nullable(of: ValueUse) -> bool {
    of.of.list || of.of.kind == ValueKind::Text
}

/// The field that says whether the value `name` is there, if it cannot be `null`.
fn has(name: &str) -> String {
    format!("has{}", capitalized(name))
}

/// The field of the value `name`: other than the constructor and the methods of the class.
fn member(name: &str) -> String {
    if ["constructor", "emit"].contains(&name) {
        format!("{name}_")
    } else {
        name.to_owned()
    }
}

/// The parameter of the constructor for the value `name`.
fn parameter(name: &str) -> String {
    if reserved(name) {
        format!("{name}_")
    } else {
        member(name)
    }
}

/// The declaration of the field of the value `name`.
fn field(name: &str, of: ValueUse) -> String {
    let (field, kind) = (member(name), written(of));
    let about = format!("  /** The value `{name}`");
    if !of.optional {
        format!("{about}. */\n  {field}: {kind};\n")
    } else if nullable(of) {
        format!("{about}; `null` when it is missing. */\n  {field}: {kind} | null = null;\n")
    } else {
        let (has, none) = (has(name), if kind == "bool" { "false" } else { "0" });
        format!(
            "{about}, if `{has}`. */\n  {field}: {kind} = {none};\n  \
             /** Whether `{name}` is there. */\n  {has}: bool = false;\n"
        )
    }
}

impl Classes {
    /// What the project at `project`, a plugin or not, declares.
    pub fn read(project: &Path, plugin: bool) -> Result<Self, ToolchainError> {
        let file = project.join("package.json");
        // It was read before, and is JSON; what is wrong is what it says of events.
        let text = fs::read(&file).unwrap_or_default();
        let package: Package = serde_json::from_slice(&text).map_err(|error| {
            refused(format!(
                "`whispercms.emits` and `whispercms.listens` of `package.json` must give each event an \
                 object with its `values`, such as `{{ \"product.viewed\": {{ \"values\": {{ \"product\": \
                 \"text\" }} }} }}`: {error}"
            ))
        })?;
        let Ours { emits, listens } = package.whispercms;
        let any = !emits.0.is_empty() || !listens.0.is_empty();
        if any && !plugin {
            return Err(refused(
                "`package.json` has `whispercms.emits` or `whispercms.listens`, which only plugins have; \
                 delete it"
                    .to_owned(),
            ));
        }
        let mut all = Self::default();
        for (event, own) in emits.0 {
            all.add(event, false, own.description, own.values, own.class)?;
        }
        for (event, others) in listens.0 {
            all.add(event, true, None, others.values, others.class)?;
        }
        let mut taken = BTreeMap::new();
        let misnamed = all
            .classes
            .iter()
            .filter_map(|class| class.misnamed(&mut taken));
        let misnamed: Vec<_> = misnamed.collect();
        if misnamed.is_empty() {
            Ok(all)
        } else {
            Err(refused(misnamed.join("\n")))
        }
    }

    /// Adds `event`, with its class.
    fn add(
        &mut self,
        event: String,
        listens: bool,
        about: Option<String>,
        values: InOrder<String>,
        class: Option<String>,
    ) -> Result<(), ToolchainError> {
        let named = values
            .0
            .iter()
            .map(|(name, of)| (name.as_str(), of.as_str()));
        let added = if listens {
            self.declared.listen(&event, named)
        } else {
            self.declared.emit(&event, about.as_deref(), named)
        };
        added.map_err(refused)?;
        let used = values.0.into_iter();
        let used = used.filter_map(|(name, of)| ValueUse::parse(&of).ok().map(|of| (name, of)));
        self.classes.push(Class {
            name: class.unwrap_or_else(|| class_of(&event)),
            event,
            listens,
            about,
            values: used.collect(),
        });
        Ok(())
    }

    /// The classes of the events of other plugins.
    fn listened(&self) -> impl Iterator<Item = &Class> {
        self.classes.iter().filter(|class| class.listens)
    }

    /// The names of the functions that handle the events of other plugins.
    pub fn handlers(&self) -> impl Iterator<Item = String> {
        self.listened().map(Class::handler)
    }

    /// What is wrong when the entry file exports only `exports`: a message for each event of another plugin
    /// without a handler.
    pub fn unhandled(&self, exports: &[String]) -> impl Iterator<Item = String> {
        let without = self
            .listened()
            .filter(|class| !exports.contains(&class.handler()));
        without.map(|class| {
            let (handler, name) = (class.handler(), &class.name);
            format!(
                "{} has no handler; export `{handler}(event: {name}): void` from `assembly/index.ts`, or \
                 delete it",
                class.place()
            )
        })
    }

    /// Writes the classes into `assembly/events.ts` of `project`, if there are any, or were. A file there that
    /// the build did not write is never changed.
    pub fn write(&self, project: &Path) -> Result<(), ToolchainError> {
        FILE.write(project, !self.classes.is_empty(), &self.text())
    }

    /// The file with the classes, without its first line.
    fn text(&self) -> String {
        let emits = self.classes.iter().any(|class| !class.listens);
        let import = match (emits, self.classes.is_empty()) {
            (_, true) => "",
            (true, _) => "\nimport { Emitted, PluginValues } from \"@whispercms/sdk\";\n",
            (false, _) => "\nimport { PluginValues } from \"@whispercms/sdk\";\n",
        };
        let classes: Vec<_> = self
            .classes
            .iter()
            .map(|class| format!("\n{}", class.text()))
            .collect();
        format!("{import}{}", classes.concat())
    }

    /// The part of the generated entry that calls the handlers of the events of other plugins, and those of
    /// the host's, if there are any of the first.
    pub fn entry(&self) -> Option<String> {
        let each = self.listened().map(|class| {
            let (name, handler) = (&class.name, class.handler());
            format!(
                "  if (told.name == events.{name}.NAME) {{\n    \
                 const event = events.{name}.read(told.values);\n    told.check();\n    \
                 plugin.{handler}(event);\n  }}\n"
            )
        });
        let each: Vec<_> = each.collect();
        (!each.is_empty()).then(|| {
            format!(
                "\nimport * as events from \"../../assembly/events\";\n\
                 import {{ PLUGIN_EVENT, pluginEvent }} from \"@whispercms/sdk/entry\";\n\n\
                 function whispercms_plugin_event(length: i32): void {{\n  \
                 const told = pluginEvent(length);\n{}}}\n\n\
                 export function whispercms_event(event: i32, length: i32): void {{\n  \
                 if (event == PLUGIN_EVENT) whispercms_plugin_event(length);\n  \
                 else dispatch(event, length, handlers);\n}}\n",
                each.concat()
            )
        })
    }
}
