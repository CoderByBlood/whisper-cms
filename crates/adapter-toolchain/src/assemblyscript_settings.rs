//! The settings of an `AssemblyScript` project: what `package.json` declares of them, and the classes that the
//! build writes for them into `assembly/settings.ts` (specs/029-extension-configuration contracts/sdk.md).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use application::configuration::{Key, Node, Value};
use application::extensions::ToolchainError;
use domain::setting::{About, GroupField, SettingDeclaration, SettingDeclarations, SettingType};
use domain::setting::{Shape, Single};

use crate::assemblyscript_events::{Generated, InOrder, capitalized, reserved};
use crate::settings::{Ordered, declared, named};

/// The file with the classes, in the project.
const FILE: Generated = Generated {
    file: "assembly/settings.ts",
    holds: "classes of the settings",
};

/// The class with every setting, and what the file has from the SDK.
const TAKEN: [&str; 3] = ["Settings", "SettingValue", "Array"];

/// `package.json`, as far as it is about settings.
#[derive(Debug, Default, serde::Deserialize)]
struct Package {
    #[serde(default)]
    whispercms: Ours,
}

/// Its `whispercms`.
#[derive(Debug, Default, serde::Deserialize)]
struct Ours {
    #[serde(default)]
    settings: InOrder<Ordered>,
}

/// What a project declares of settings, and the names of the classes for the entries of groups.
#[derive(Debug, Default)]
pub struct Configured {
    /// What the manifest says.
    pub declared: SettingDeclarations,
    /// The class for each group, by the group's name.
    classes: BTreeMap<String, String>,
}

fn refused(reason: String) -> ToolchainError {
    ToolchainError::Refused { reason }
}

/// Takes the name of the class out of the declaration `value` of the setting `name`: `as`, or that of the
/// group. `None` for what is no group.
fn class(name: &str, value: &mut Value) -> Result<Option<String>, String> {
    let Value::Table(all) = value else {
        return Ok(None);
    };
    let text = |(_, node): &(Key, Node)| match &node.value {
        Value::String(text) => Some(text.clone()),
        _ => None,
    };
    let group = all.iter().find(|(key, _)| key.name == "type");
    let group = group.and_then(text).is_some_and(|of| of == "group");
    let at = all.iter().position(|(key, _)| key.name == "as");
    let given = at.map(|at| text(&all.remove(at)).unwrap_or_default());
    match (group, given) {
        (true, given) => Ok(Some(given.unwrap_or_else(|| capitalized(&member(name))))),
        (false, None) => Ok(None),
        (false, Some(_)) => Err(format!(
            "`{name}` of `whispercms.settings` of `package.json` has `as`, which names the class for the \
             entries of a group; delete it"
        )),
    }
}

/// The names that the names `all` get in a class at `place`, and those of the fields that say whether one is
/// there, if each is another.
fn members<'a>(
    place: &str,
    all: impl Iterator<Item = (&'a str, bool)>,
    problems: &mut Vec<String>,
) {
    let mut taken = BTreeMap::new();
    for (name, says) in all {
        let there = says.then(|| has(name));
        for field in [Some(member(name)), there].into_iter().flatten() {
            if let Some(before) = taken.insert(field.clone(), name) {
                problems.push(format!(
                    "`{before}` and `{name}` of {place} of `package.json` would both be `{field}` in \
                     `{}`; give one of them another name",
                    FILE.file
                ));
            }
        }
    }
}

impl Configured {
    /// What the project at `project` declares.
    pub fn read(project: &Path) -> Result<Self, ToolchainError> {
        // It was read before, and is JSON; what is wrong is what it says of settings.
        let text = fs::read(project.join("package.json")).unwrap_or_default();
        let package: Package = serde_json::from_slice(&text).map_err(|error| {
            refused(format!(
                "`whispercms.settings` of `package.json` must give each setting an object, such as `{{ \
                 \"days\": {{ \"type\": \"integer\", \"default\": 14 }} }}`: {error}"
            ))
        })?;
        let mut classes = BTreeMap::new();
        let mut problems = Vec::new();
        let mut all = Vec::new();
        for (name, Ordered(mut value)) in package.whispercms.settings.0 {
            match class(&name, &mut value) {
                Ok(class) => classes.extend(class.map(|class| (name.clone(), class))),
                Err(problem) => problems.push(problem),
            }
            all.push(named(&name, value));
        }
        let declared = declared(all).map_err(|found| {
            problems.push(found);
            refused(problems.join("\n"))
        })?;
        let configured = Self { declared, classes };
        problems.extend(configured.misnamed());
        if problems.is_empty() {
            Ok(configured)
        } else {
            Err(refused(problems.join("\n")))
        }
    }

    /// What is wrong with the names in the classes.
    fn misnamed(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let all = self.declared.all().iter();
        let all = all.map(|one| (one.name().as_str(), says(one)));
        members("`whispercms.settings`", all, &mut problems);
        let mut taken: BTreeMap<&str, &str> = BTreeMap::new();
        for (name, class) in &self.classes {
            let place = format!("`{name}` of `whispercms.settings` of `package.json`");
            let letters = class.bytes().all(|byte| byte.is_ascii_alphanumeric());
            if !letters || !class.starts_with(|first: char| first.is_ascii_uppercase()) {
                problems.push(format!(
                    "{place} has the name `{class}`, which a class cannot have: `as` must be letters and \
                     digits that begin with a capital, such as `Rate`"
                ));
            } else if TAKEN.contains(&class.as_str()) {
                problems.push(format!(
                    "{place} would have the class `{class}`, which has another meaning; give it another \
                     name with `\"as\"`"
                ));
            } else if let Some(before) = taken.insert(class, name) {
                problems.push(format!(
                    "`{before}` and {place} would both have the class `{class}`; give one of them another \
                     name with `\"as\"`"
                ));
            }
        }
        for (name, fields) in self.declared.all().iter().filter_map(fields) {
            let fields = fields
                .iter()
                .map(|field| (field.name().as_str(), field_says(field)));
            let place = format!("`fields` of `{name}` of `whispercms.settings`");
            members(&place, fields, &mut problems);
        }
        problems
    }

    /// Writes the classes into `assembly/settings.ts` of `project`, if there are any, or were. A file there
    /// that the build did not write is never changed.
    pub fn write(&self, project: &Path) -> Result<(), ToolchainError> {
        let any = !self.declared.is_empty();
        FILE.write(project, any, &self.text())
    }

    /// The file with the classes, without its first line.
    fn text(&self) -> String {
        let Some(first) = self.declared.all().first() else {
            return String::new();
        };
        let class = |name: &str| self.classes.get(name).map_or("", String::as_str);
        let groups = self.declared.all().iter().filter_map(fields);
        let groups: Vec<_> = groups
            .map(|(name, fields)| entry(name, class(name), fields))
            .collect();
        let all = self.declared.all().iter();
        let all: Vec<_> = all
            .map(|one| getter(one, class(one.name().as_str())))
            .collect();
        format!(
            "\nimport {{ SettingValue, grantsSettings, readSetting }} from \"@whispercms/sdk\";\n{}\n\
             /** The settings of this extension: the values of the site, and the defaults. */\n\
             export class Settings {{\n  \
             /** The settings; `null` when the site does not grant `read-settings`. */\n  \
             static read(): Settings | null {{\n    \
             return grantsSettings(\"{}\") ? new Settings() : null;\n  }}\n{}}}\n",
            groups.concat(),
            first.name().as_str(),
            all.concat()
        )
    }
}

/// The name of a group with its fields; `None` for another setting.
fn fields(one: &SettingDeclaration) -> Option<(&str, &[GroupField])> {
    match one.shape() {
        Shape::Group(group) => Some((one.name().as_str(), group.fields())),
        Shape::Single(_) => None,
    }
}

/// Words that stand before a member of a class, which none can be called.
const MODIFIERS: [&str; 6] = [
    "abstract",
    "constructor",
    "declare",
    "of",
    "override",
    "readonly",
];

/// The name of the setting `name` in a class: `max_items` as `maxItems`, and `class` as `class_`.
fn member(name: &str) -> String {
    let mut parts = name.split('_').filter(|part| !part.is_empty());
    let first = parts.next().unwrap_or_default().to_owned();
    let name = parts.fold(first, |name, part| name + &capitalized(part));
    if reserved(&name) || MODIFIERS.contains(&name.as_str()) {
        name + "_"
    } else {
        name
    }
}

/// The field that says whether the setting `name` is there, if it cannot be `null`.
fn has(name: &str) -> String {
    let member = member(name);
    format!("has{}", capitalized(member.trim_end_matches('_')))
}

/// Whether what has a default, or is needed, is always there.
const fn always(about: &About, default: bool) -> bool {
    about.required || default
}

/// Whether a value can be `null` when it is missing.
fn nullable(single: &Single) -> bool {
    single.is_list() || kind(single.setting_type()).0 == "string"
}

/// Whether a field of its own says that the setting `one` is there.
fn says(one: &SettingDeclaration) -> bool {
    match one.shape() {
        Shape::Single(single) => {
            !always(one.about(), single.default().is_some()) && !nullable(single)
        }
        Shape::Group(_) => false,
    }
}

/// The same for a field of a group.
fn field_says(field: &GroupField) -> bool {
    let single = field.single();
    !always(field.about(), single.default().is_some()) && !nullable(single)
}

/// The type of a value of `of`, the method of `SettingValue` that reads it, and what stands for one that is
/// missing.
const fn kind(of: SettingType) -> (&'static str, &'static str, &'static str) {
    match of {
        SettingType::Integer => ("i64", "integer", "0"),
        SettingType::Decimal => ("f64", "decimal", "0"),
        SettingType::Boolean => ("bool", "boolean", "false"),
        SettingType::Text
        | SettingType::LongText
        | SettingType::Date
        | SettingType::Choice
        | SettingType::Color
        | SettingType::Address
        | SettingType::Media => ("string", "text", "\"\""),
    }
}

/// The type of what `single` holds, the method that reads it, and what stands for one that is missing.
fn written(single: &Single) -> (String, String, &'static str) {
    let (of, method, none) = kind(single.setting_type());
    if single.is_list() {
        (format!("{of}[]"), format!("{method}s"), "[]")
    } else {
        (of.to_owned(), method.to_owned(), none)
    }
}

/// The comment of what is called `name`, with `after` at its end.
fn comment(about: &About, name: &str, what: &str, after: &str) -> String {
    let said = about.description.as_ref().or(about.label.as_ref());
    let said = said.map(|text| text.as_str().replace("*/", "* /"));
    let said = said.unwrap_or_else(|| format!("The {what} `{name}`."));
    format!("  /** {said}{after} */\n")
}

/// The getter of `Settings` for the setting `one`, whose entries are of `class` if it is a group.
fn getter(one: &SettingDeclaration, class: &str) -> String {
    let name = one.name().as_str();
    let field = member(name);
    let read = format!("readSetting(\"{name}\")");
    let (always, of, value) = match one.shape() {
        Shape::Single(single) => {
            let (of, method, _) = written(single);
            let always = always(one.about(), single.default().is_some());
            (always, of, format!(".{method}()"))
        }
        Shape::Group(group) => (
            always(one.about(), group.default().is_some()),
            format!("{class}[]"),
            format!(
                ".entries().map<{class}>((entry: SettingValue): {class} => {class}.read(entry))"
            ),
        ),
    };
    let about = |after| comment(one.about(), name, "setting", after);
    if always {
        let about = about("");
        format!("\n{about}  get {field}(): {of} {{\n    return {read}{value};\n  }}\n")
    } else if says(one) {
        let has = has(name);
        let about = about(&format!(" Only if `{has}`."));
        format!(
            "\n{about}  get {field}(): {of} {{\n    return {read}{value};\n  }}\n\n  \
             /** Whether `{field}` is there. */\n  \
             get {has}(): bool {{\n    return {read}.given;\n  }}\n"
        )
    } else {
        let about = about(" `null` when there is none.");
        format!(
            "\n{about}  get {field}(): {of} | null {{\n    const value = {read};\n    \
             return value.given ? value{value} : null;\n  }}\n"
        )
    }
}

/// The class `class` for the entries of the group `group` with `fields`.
fn entry(group: &str, class: &str, fields: &[GroupField]) -> String {
    let lines = fields.iter().map(|field| {
        let name = field.name().as_str();
        let (of, _, none) = written(field.single());
        let about = |after: &str| comment(field.about(), name, "value", after);
        let member = member(name);
        if always(field.about(), field.single().default().is_some()) {
            format!("{}  {member}: {of} = {none};\n", about(""))
        } else if field_says(field) {
            let has = has(name);
            format!(
                "{}  {member}: {of} = {none};\n  /** Whether `{member}` is there. */\n  \
                 {has}: bool = false;\n",
                about(&format!(" Only if `{has}`."))
            )
        } else {
            let about = about(" `null` when there is none.");
            format!("{about}  {member}: {of} | null = null;\n")
        }
    });
    let read = fields.iter().map(|field| {
        let name = field.name().as_str();
        let (_, method, _) = written(field.single());
        let member = member(name);
        if always(field.about(), field.single().default().is_some()) {
            return format!("    read.{member} = entry.field(\"{name}\").{method}();\n");
        }
        let there = if field_says(field) {
            format!("\n      read.{} = true;", has(name))
        } else {
            String::new()
        };
        format!(
            "    if (entry.field(\"{name}\").given) {{\n      \
             read.{member} = entry.field(\"{name}\").{method}();{there}\n    }}\n"
        )
    });
    format!(
        "\n/** An entry of the setting `{group}`. */\nexport class {class} {{\n{}\n  \
         /** Reads one; only what the build writes calls it. */\n  \
         static read(entry: SettingValue): {class} {{\n    const read = new {class}();\n{}    \
         return read;\n  }}\n}}\n",
        lines.collect::<Vec<_>>().concat(),
        read.collect::<Vec<_>>().concat()
    )
}
