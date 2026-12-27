//! Declarations as a manifest has them.

use std::fmt::Display;

use super::value::{Kept, One};
use super::{
    About, GroupField, SettingDeclaration, SettingDeclarations, SettingName, SettingType,
    SettingValue, Shape, Single,
};
use crate::content::FieldValue;
use crate::extension::starter::quoted;

impl SettingDeclaration {
    /// The tables of the declaration, in the TOML of a manifest. Reading them gives the same declaration.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let path = format!("settings.{}", self.name().as_str());
        match self.shape() {
            Shape::Single(single) => table(&path, self.about(), single),
            Shape::Group(group) => {
                let (min, max) = group.counts();
                let default = group.default().map(|value| {
                    let fields = group.fields().iter();
                    let dates = fields.filter(|field| is_date(field.single()));
                    let dates: Vec<_> = dates.map(|field| field.name().as_str()).collect();
                    written(value, &dates, "")
                });
                let lines = [
                    ("min_count", text(min)),
                    ("max_count", text(max)),
                    ("default", default),
                ];
                let head = head(&path, "group", self.about());
                let fields = group.fields().iter().map(|field| {
                    let path = format!("{path}.fields.{}", field.name().as_str());
                    table(&path, field.about(), field.single())
                });
                let lines = settings(lines);
                std::iter::once(head + &lines).chain(fields).collect()
            }
        }
    }
}

impl SettingDeclarations {
    /// The lines of a settings file that give each of `names` a value to be changed: one of its type
    /// that, where one can be told, keeps its rules.
    ///
    /// ```
    /// use domain::content::FieldRules;
    /// use domain::setting::{
    ///     About, SettingDeclaration, SettingDeclarations, SettingName, SettingType,
    /// };
    ///
    /// let days = SettingName::new("days")?;
    /// let of = (SettingType::Integer, false);
    /// let rules = FieldRules::default();
    /// let one = SettingDeclaration::single(days.clone(), About::default(), of, rules, None)?;
    /// let declared = SettingDeclarations::new(vec![one])?;
    /// assert_eq!(declared.to_set(&[days]), "[settings]\ndays = 1\n");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn to_set(&self, names: &[SettingName]) -> String {
        let of = |groups: bool| {
            let all = self.all().iter();
            all.filter(move |one| {
                names.contains(one.name()) && matches!(one.shape(), Shape::Group(_)) == groups
            })
        };
        let single = of(false).map(SettingDeclaration::example);
        // What follows the table of a group belongs to it.
        let lines = single.chain(of(true).map(SettingDeclaration::example));
        std::iter::once("[settings]\n".to_owned())
            .chain(lines)
            .collect()
    }
}

/// The most values that an example has.
const EXAMPLES: usize = 10;

impl SettingDeclaration {
    /// The lines that give it a value to be changed.
    fn example(&self) -> String {
        let name = self.name().as_str();
        match self.shape() {
            Shape::Single(single) => format!("{name} = {}\n", single.example()),
            Shape::Group(group) => {
                let needed = |field: &&GroupField| field.about().required;
                let mut fields: Vec<_> = group.fields().iter().filter(needed).collect();
                if fields.is_empty() {
                    fields.extend(group.fields().first());
                }
                let lines = fields.iter().map(|field| {
                    format!("{} = {}\n", field.name().as_str(), field.single().example())
                });
                let entry = format!(
                    "\n[[settings.{name}]]\n{}",
                    lines.collect::<Vec<_>>().concat()
                );
                entry.repeat(examples(group.counts().0))
            }
        }
    }
}

/// How many values an example has of at least `min`.
fn examples(min: Option<usize>) -> usize {
    min.unwrap_or(1).min(EXAMPLES)
}

impl Single {
    /// A value to be changed, or a list of them.
    fn example(&self) -> String {
        if self.is_list() {
            let count = examples(self.rules().min_count);
            let all: Vec<_> = (0..count).map(|at| self.one_example(at)).collect();
            format!("[{}]", all.join(", "))
        } else {
            self.one_example(0)
        }
    }

    /// The example number `at`, as TOML has it. Each is another, as a list has nothing twice.
    fn one_example(&self, at: usize) -> String {
        let plain = self.plain_example(at);
        match self.setting_type() {
            SettingType::Integer
            | SettingType::Decimal
            | SettingType::Boolean
            | SettingType::Date => plain,
            _ => quoted(&plain),
        }
    }

    /// The example number `at`, as a text without quotes.
    pub(crate) fn plain_example(&self, at: usize) -> String {
        let rules = self.rules();
        let numbered = |text: &str| match at {
            0 => text.to_owned(),
            at => format!("{text}-{}", at + 1),
        };
        match self.setting_type() {
            SettingType::Text | SettingType::LongText => {
                let least = rules.min_length.unwrap_or(0);
                let most = rules.max_length.unwrap_or(usize::MAX);
                let text = numbered("text");
                // From the end, so that the numbers stay different.
                let text: String = "x".repeat(least.saturating_sub(text.len())) + &text;
                let short = text.len().saturating_sub(most);
                text.get(short..).unwrap_or_default().to_owned()
            }
            SettingType::Integer => {
                let whole = |value: &FieldValue| value.to_string().parse::<i64>().ok();
                let (min, max) = (rules.min.as_ref(), rules.max.as_ref());
                let from = min.and_then(whole).unwrap_or(1);
                let from = max.and_then(whole).map_or(from, |max| from.min(max));
                (0..at)
                    .fold(from, |number, _| number.saturating_add(1))
                    .to_string()
            }
            SettingType::Decimal => {
                let number = |value: &FieldValue| value.to_string().parse::<f64>().ok();
                let (min, max) = (rules.min.as_ref(), rules.max.as_ref());
                let from = min.and_then(number).unwrap_or(1.0);
                let from = max.and_then(number).map_or(from, |max| from.min(max));
                let up = (0..at).fold(from, |number, _| number + 1.0);
                format!("{up:?}")
            }
            SettingType::Boolean => (at == 0).to_string(),
            SettingType::Date => {
                let given = rules.min.as_ref().or(rules.max.as_ref());
                given
                    .filter(|_| at == 0)
                    .map_or_else(|| format!("2026-01-{:02}T00:00:00Z", at + 1), bound)
            }
            SettingType::Choice => {
                let value = rules.values.get(at).or(rules.values.first());
                value.cloned().unwrap_or_default()
            }
            SettingType::Color => format!("#33669{at}"),
            SettingType::Address => format!("https://example.com/{}", numbered("page")),
            SettingType::Media => format!("{}.png", numbered("picture")),
        }
    }
}

/// The table at `path` of what is no group.
pub(crate) fn table(path: &str, about: &About, single: &Single) -> String {
    let of = single.setting_type();
    let rules = single.rules();
    let choices: Vec<_> = rules.values.iter().map(|value| quoted(value)).collect();
    let default = single.default();
    let lines = [
        ("list", single.is_list().then(|| "true".to_owned())),
        (
            "values",
            (!choices.is_empty()).then(|| format!("[{}]", choices.join(", "))),
        ),
        ("min", rules.min.as_ref().map(bound)),
        ("max", rules.max.as_ref().map(bound)),
        ("min_length", text(rules.min_length)),
        ("max_length", text(rules.max_length)),
        ("min_count", text(rules.min_count)),
        ("max_count", text(rules.max_count)),
        (
            "default",
            default.map(|value| {
                let dates: &[_] = if is_date(single) { &[""] } else { &[] };
                written(value, dates, "")
            }),
        ),
    ];
    head(path, of.as_str(), about) + &settings(lines)
}

/// The first lines of a table: what every declaration has.
fn head(path: &str, of: &str, about: &About) -> String {
    let shown = [("label", &about.label), ("description", &about.description)];
    let shown = shown.map(|(key, text)| (key, text.as_ref().map(|text| quoted(text.as_str()))));
    let needed = ("required", about.required.then(|| "true".to_owned()));
    let lines = [("type", Some(quoted(of)))].into_iter().chain(shown);
    format!("\n[{path}]\n{}", settings(lines.chain([needed])))
}

/// One line for each setting that is there.
fn settings<'a>(lines: impl IntoIterator<Item = (&'a str, Option<String>)>) -> String {
    let lines = lines.into_iter();
    lines
        .filter_map(|(key, value)| value.map(|value| format!("{key} = {value}\n")))
        .collect()
}

/// A number as text, if there is one.
fn text(number: Option<impl Display>) -> Option<String> {
    number.map(|number| number.to_string())
}

/// A bound of a range. A number with a fraction keeps its point.
fn bound(value: &FieldValue) -> String {
    match value {
        FieldValue::Decimal(number) => format!("{:?}", number.get()),
        other => other.to_string(),
    }
}

/// Whether what `single` declares is a date.
fn is_date(single: &Single) -> bool {
    single.setting_type() == SettingType::Date
}

/// A value of the field `name`. The fields `dates` are dates; the name of what is no field is empty.
fn written(value: &SettingValue, dates: &[&str], name: &str) -> String {
    let one = |one: &One| match one {
        One::Text(text) if dates.contains(&name) => text.clone(),
        One::Text(text) => quoted(text),
        One::Field(value) => bound(value),
        One::Media(reference) => quoted(&reference.to_string()),
        One::OnSite(path) => quoted(path.as_str()),
    };
    match &value.0 {
        Kept::One(value) => one(value),
        Kept::List(list) => {
            let list: Vec<_> = list.iter().map(one).collect();
            format!("[{}]", list.join(", "))
        }
        Kept::Entries(entries) => {
            let entries = entries.iter().map(|entry| {
                let fields = entry.iter().map(|(name, value)| {
                    let name = name.as_str();
                    format!("{name} = {}", written(value, dates, name))
                });
                format!("{{ {} }}", fields.collect::<Vec<_>>().join(", "))
            });
            format!("[{}]", entries.collect::<Vec<_>>().join(", "))
        }
    }
}
