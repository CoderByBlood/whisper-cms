//! Components for tests: those of a plugin `acme/shop`, one of each sort (specs/036-content-components).

use domain::component::{Component, ComponentName, ComponentValue, Components, OfferedComponents};
use domain::content::{FieldRules, FieldValue, Written};
use domain::extension::ShownText;
use domain::policy::ExtensionId;
use domain::setting::{About, GroupField, SettingName, SettingType};

/// A component as written: its name, its values, whether it has an inside and stands in a sentence, and its form.
type Declared<'a> = (&'a str, Vec<Option<ComponentValue>>, (bool, bool), &'a str);

/// The value `name` of the type `of`.
fn value(
    name: &str,
    of: SettingType,
    required: bool,
    rules: FieldRules,
    default: Option<&str>,
) -> Option<ComponentValue> {
    let about = About {
        required,
        ..About::default()
    };
    let default = default.map(Written::Text);
    { SettingName::new(name).ok() }
        .and_then(|name| GroupField::new(name, about, (of, false), rules, default.as_ref()).ok())
        .and_then(|field| ComponentValue::new(field).ok())
}

/// The value `name` of the type `of`, without rules.
fn plain(name: &str, of: SettingType, required: bool) -> Option<ComponentValue> {
    value(name, of, required, FieldRules::default(), None)
}

/// The rules of a choice of `values`.
fn among(values: &[&str]) -> FieldRules {
    FieldRules {
        values: values.iter().map(|value| (*value).to_owned()).collect(),
        ..FieldRules::default()
    }
}

/// The components of `acme/shop`:
///
/// - `notice` has an inside, and the value `kind`, which is `note` or `warning`;
/// - `facts` has the values `time`, which is needed and from 1 to 100, and `difficulty`;
/// - `key` has an inside and stands in a sentence;
/// - `button` stands in a sentence, and leads to its value `to`, with the words of `label`;
/// - `picture` shows its value `file`, with the words of `alt`;
/// - `day` stands in a sentence, and shows the date `on`.
#[must_use]
pub fn shop() -> OfferedComponents {
    let minutes = FieldRules {
        min: Some(FieldValue::Integer(1)),
        max: Some(FieldValue::Integer(100)),
        ..FieldRules::default()
    };
    let choice = SettingType::Choice;
    let all: [Declared<'_>; 6] = [
        (
            "notice",
            vec![value(
                "kind",
                choice,
                false,
                among(&["note", "warning"]),
                Some("note"),
            )],
            (true, false),
            "<div>\n<p><strong>{% if kind == \"warning\" %}Warning{% else %}Note{% endif %}</strong></p>\n\
             {{ inside }}\n</div>",
        ),
        (
            "facts",
            vec![
                value("time", SettingType::Integer, true, minutes, None),
                value("difficulty", choice, false, among(&["easy", "hard"]), None),
            ],
            (false, false),
            "<ul>\n<li>Time: {{ time }}</li>{% if difficulty %}\n<li>{{ difficulty }}</li>{% endif %}\n</ul>",
        ),
        ("key", Vec::new(), (true, true), "<kbd>{{ inside }}</kbd>"),
        (
            "button",
            vec![
                plain("to", SettingType::Address, true),
                plain("label", SettingType::Text, true),
            ],
            (false, true),
            "<a href=\"{{ to }}\" title=\"{{ label }}\">{{ label }}</a>",
        ),
        (
            "picture",
            vec![
                plain("file", SettingType::Media, true),
                plain("alt", SettingType::Text, false),
            ],
            (false, false),
            "<figure><img src=\"{{ file }}\" alt=\"{{ alt }}\"></figure>",
        ),
        (
            "day",
            vec![plain("on", SettingType::Date, true)],
            (false, true),
            "<time datetime=\"{{ on }}\">{{ on|date(\"%-d %B %Y\") }}</time>",
        ),
    ];
    let made = all.into_iter().filter_map(|(name, values, place, form)| {
        let about = ShownText::new("For tests", ShownText::DESCRIPTION).ok();
        let values = values.into_iter().collect::<Option<Vec<_>>>();
        let whole = ComponentName::new(name).ok().zip(about).zip(values);
        whole.and_then(|((name, about), values)| {
            Component::new(name, about, values, place, form).ok()
        })
    });
    OfferedComponents::new(made.collect()).unwrap_or_default()
}

/// [`shop`] as the manifest of a plugin declares it.
#[must_use]
pub fn declared() -> String {
    shop().all().iter().map(Component::to_toml).collect()
}

/// The components of a site whose plugins are `ids`, each with those of [`shop`].
#[must_use]
pub fn of_plugins(ids: &[&str]) -> Components {
    let ids = ids.iter().filter_map(|id| ExtensionId::parse(id).ok());
    Components::new(ids.map(|id| (id, shop())))
}
