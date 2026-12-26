//! How reports show the settings of extensions, and never the value that a site gives one
//! (specs/029-extension-configuration contracts/configuration.md, *Reports*).

use application::configuration::Invalid;
use application::extensions::CheckedSettings;
use domain::content::{FieldRules, FieldValue};
use domain::extension::{Manifest, ShownText};
use domain::setting::{
    About, GroupField, SETTINGS_DIRECTORY, SettingChange, SettingDeclaration, SettingName,
    SettingType, SettingValue, Shape, Single, Source,
};
use serde_json::{Value, json};

use crate::validate::problem_lines;

/// What everybody should know who writes a settings file.
const OPEN: &str = "  Everybody who can read the site's repository can read settings. Keep \
                    passwords and keys in the secrets store.\n";

/// The settings of `manifest` as lines for people, with where the site has the values from, if one was
/// named, and the lines that give a value to those that need one and have none. Nothing for an
/// extension without settings.
pub fn lines_of(manifest: &Manifest, checked: Option<&CheckedSettings>) -> String {
    let declared = &manifest.settings;
    if declared.is_empty() {
        return String::new();
    }
    let all = listed(manifest, checked);
    let missing = |one: &&SettingDeclaration| {
        one.about().required
            && checked.is_none_or(|checked| {
                sources(checked, one.name()).any(|(_, source)| source == Source::None)
            })
    };
    let names: Vec<_> = declared.all().iter().filter(missing).collect();
    let names: Vec<_> = names.into_iter().map(|one| one.name().clone()).collect();
    let to_set = if names.is_empty() {
        String::new()
    } else {
        let lines = format!("schema = 1\n\n{}", declared.to_set(&names));
        let lines = lines.lines().map(|line| format!("    {line}"));
        let lines: Vec<_> = lines.map(|line| format!("{}\n", line.trim_end())).collect();
        format!(
            "  A site must give a value in {SETTINGS_DIRECTORY}/{}/settings.toml, such as:\n{}",
            manifest.id(),
            lines.concat()
        )
    };
    format!("settings\n{all}{to_set}{OPEN}")
}

/// The settings of each of `extensions`, with where a server has the values from. Nothing if none has
/// any.
pub fn lines_of_all<'a>(
    extensions: impl Iterator<Item = (&'a Manifest, &'a CheckedSettings)>,
) -> String {
    let with = extensions.filter(|(manifest, _)| !manifest.settings.is_empty());
    let all = with.map(|(manifest, checked)| {
        let listed = listed(manifest, Some(checked));
        format!("settings    {}\n{listed}", manifest.id())
    });
    let all = all.collect::<Vec<_>>().concat();
    if all.is_empty() { all } else { all + OPEN }
}

/// Each setting of `manifest`, with where its value comes from in each environment, if that is known.
fn listed(manifest: &Manifest, checked: Option<&CheckedSettings>) -> String {
    let all = manifest.settings.all().iter();
    let all = all.map(|one| {
        let sources = checked.map_or_default(|checked| {
            let sources = sources(checked, one.name());
            let sources = sources.map(|(name, source)| format!("{name}: {}", source.as_str()));
            format!("    {}\n", sources.collect::<Vec<_>>().join("; "))
        });
        format!("{}{sources}", lines(one))
    });
    all.collect::<Vec<_>>().concat()
}

/// Where the value of `name` comes from in each environment.
fn sources<'a>(
    checked: &'a CheckedSettings,
    name: &'a SettingName,
) -> impl Iterator<Item = (&'a str, Source)> {
    checked.environments.iter().flat_map(move |one| {
        let sources = one.sources.iter().filter(move |(other, _)| other == name);
        sources.map(|(_, source)| (one.name.as_str(), *source))
    })
}

/// One setting, with the fields of a group below it.
fn lines(one: &SettingDeclaration) -> String {
    let default = one.default().map(SettingValue::to_json);
    let head = |of: &str| line("  ", one.name(), of, one.about(), default.as_deref());
    match one.shape() {
        Shape::Single(single) => head(&described(single)),
        Shape::Group(group) => {
            let (min, max) = group.counts();
            let counts = [counted("at least", min, ""), counted("at most", max, "")];
            let counts: Vec<_> = counts.into_iter().flatten().collect();
            let of = if counts.is_empty() {
                "group".to_owned()
            } else {
                format!("group of {} entries", counts.join(" and "))
            };
            let fields = group.fields().iter().map(|field| {
                let single = field.single();
                let default = single.default().map(SettingValue::to_json);
                let of = described(single);
                line("    ", field.name(), &of, field.about(), default.as_deref())
            });
            head(&of) + &fields.collect::<Vec<_>>().concat()
        }
    }
}

/// The line of `name`, which begins with `before`, and one for what its author says of it.
fn line(
    before: &str,
    name: &SettingName,
    of: &str,
    about: &About,
    default: Option<&str>,
) -> String {
    let label = about.label.as_ref();
    let label = label.map_or_default(|label| format!(" ({})", label.as_str()));
    let value = match (about.required, default) {
        (true, _) => "; needed".to_owned(),
        (false, Some(default)) => format!("; default {default}"),
        (false, None) => String::new(),
    };
    let meaning = about.description.as_ref().map(ShownText::as_str);
    let meaning = meaning.map_or_default(|text| format!("{before}  {text}\n"));
    format!("{before}{name}{label}: {of}{value}\n{meaning}")
}

/// `least number unit`, if there is a number.
fn counted(least: &str, number: Option<usize>, unit: &str) -> Option<String> {
    number.map(|number| format!("{least} {number}{unit}"))
}

/// The type and the rules of what is no group.
fn described(single: &Single) -> String {
    let rules = single.rules();
    let choices: Vec<_> = rules.values.iter().map(|one| format!("`{one}`")).collect();
    let mut all = vec![if single.is_list() {
        format!("list of {}", single.setting_type().as_str())
    } else {
        single.setting_type().as_str().to_owned()
    }];
    if single.setting_type() == SettingType::Choice {
        all.push(format!("one of {}", choices.join(", ")));
    }
    let bound =
        |least, value: &Option<FieldValue>| value.as_ref().map(|value| format!("{least} {value}"));
    all.extend(bound("at least", &rules.min));
    all.extend(bound("at most", &rules.max));
    all.extend(counted("at least", rules.min_length, " characters"));
    all.extend(counted("at most", rules.max_length, " characters"));
    all.extend(counted("at least", rules.min_count, " values"));
    all.extend(counted("at most", rules.max_count, " values"));
    all.join(", ")
}

/// How the settings of a new version differ from those before, a line for each. Nothing if they do not.
pub fn changes(changes: &[(SettingName, SettingChange)]) -> String {
    let lines = changes.iter();
    let lines = lines.map(|(name, change)| format!("  {name}  {}\n", change.as_str()));
    let lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("changed settings\n{}", lines.concat())
    }
}

/// The problems of the values that the site has for the extension, if it has any.
pub fn problems(checked: Option<&CheckedSettings>) -> Invalid {
    let problems = checked.into_iter().flat_map(|checked| &checked.problems);
    Invalid::new(problems.map(|(problem, _)| problem.clone()).collect())
}

/// The same, as lines for people.
pub fn problems_text(checked: Option<&CheckedSettings>) -> String {
    let invalid = problems(checked);
    let all = invalid.files.iter();
    let all = all.flat_map(|(_, problems)| problems.iter().map(problem_lines));
    let all: Vec<_> = all.collect();
    if all.is_empty() {
        String::new()
    } else {
        format!(
            "The site's settings do not fit, so a server would not load the extension:\n{}",
            all.concat()
        )
    }
}

/// The settings of `manifest`, as docs/schemas/extension-report.schema.json describes them.
pub fn json_of(manifest: &Manifest, checked: Option<&CheckedSettings>) -> Vec<Value> {
    let all = manifest.settings.all().iter();
    all.map(|one| {
        let mut json = json(one);
        let sources = checked.map(|checked| {
            let sources = sources(checked, one.name());
            let sources = sources
                .map(|(name, source)| json!({ "environment": name, "source": source.as_str() }));
            sources.collect::<Vec<_>>()
        });
        json.as_object_mut().into_iter().for_each(|json| {
            json.insert("sources".to_owned(), json!(sources));
        });
        json
    })
    .collect()
}

/// One of them, without where its value comes from.
fn json(one: &SettingDeclaration) -> Value {
    let default = one.default().map(SettingValue::to_json);
    match one.shape() {
        Shape::Single(single) => of_single(one.name(), one.about(), single, default),
        Shape::Group(group) => {
            let (min_count, max_count) = group.counts();
            let rules = FieldRules {
                min_count,
                max_count,
                ..FieldRules::default()
            };
            let fields: Vec<_> = group.fields().iter().map(field).collect();
            object(
                one.name(),
                one.about(),
                ("group", false),
                &rules,
                default,
                &fields,
            )
        }
    }
}

/// One field of a group, or one value of a component, which has the same rules.
pub fn field(field: &GroupField) -> Value {
    let default = field.single().default().map(SettingValue::to_json);
    of_single(field.name(), field.about(), field.single(), default)
}

fn of_single(name: &SettingName, about: &About, one: &Single, default: Option<String>) -> Value {
    let of = (one.setting_type().as_str(), one.is_list());
    object(name, about, of, one.rules(), default, &[])
}

fn object(
    name: &SettingName,
    about: &About,
    (of, list): (&str, bool),
    rules: &FieldRules,
    default: Option<String>,
    fields: &[Value],
) -> Value {
    let bound = |value: &Option<FieldValue>| {
        value.as_ref().map(|value| match value {
            FieldValue::Integer(number) => json!(number),
            FieldValue::Decimal(number) => json!(number.get()),
            other => json!(other.to_string()),
        })
    };
    json!({
        "name": name.as_str(),
        "type": of,
        "list": list,
        "label": about.label.as_ref().map(ShownText::as_str),
        "description": about.description.as_ref().map(ShownText::as_str),
        "required": about.required,
        "default": default.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
        "min": bound(&rules.min),
        "max": bound(&rules.max),
        "min_length": rules.min_length,
        "max_length": rules.max_length,
        "min_count": rules.min_count,
        "max_count": rules.max_count,
        "values": rules.values,
        "fields": fields,
    })
}
