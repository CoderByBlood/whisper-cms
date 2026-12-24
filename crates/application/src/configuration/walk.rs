//! Walking a parsed file against a flat or nested schema: the settings or fields it gives, and
//! its structural problems (unknown, missing, and misplaced keys). Configuration, policy, and
//! content front matter share it, each naming its keys with its own noun (research R10).

use std::collections::BTreeMap;
use std::path::Path;

use domain::configuration::{InvalidValue, SchemaVersion};
use domain::content::TypeSlug;

use super::schema::SITE_SETTING_NAMES;
use super::validate::{code_of, help_for};
use super::{Field, Key, Node, Position, Problem, ProblemCode, SourceFile, Value};
use crate::extensions::RESERVED_MANIFEST_SETTINGS;

/// The least Jaro–Winkler similarity for a "did you mean" suggestion (research R3).
const SUGGESTION_THRESHOLD: f64 = 0.8;

/// The most characters of a key or value quoted in a message (FR-016).
const QUOTED_CHARACTERS: usize = 60;

/// What kind of file is walked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// The site configuration.
    Site,
    /// Local instance settings.
    Settings,
    /// The manifest of an extension.
    Manifest,
    /// The values that a site gives the settings of an extension.
    Values,
    /// The front matter of an item: of a hierarchical kind, as pages, or a dated one, as posts;
    /// `custom` is a declared kind's slug, `None` for posts and pages.
    Item {
        /// Whether the item's kind is hierarchical.
        hierarchical: bool,
        /// The declared kind's slug.
        custom: Option<TypeSlug>,
    },
}

impl Layer {
    /// What a key is called: `setting` or `field`.
    pub(crate) const fn noun(self) -> &'static str {
        match self {
            Self::Site | Self::Settings | Self::Manifest | Self::Values => "setting",
            Self::Item { .. } => "field",
        }
    }

    /// What holds the keys: `the file` or `the front matter`.
    const fn subject(self) -> &'static str {
        match self {
            Self::Site | Self::Settings | Self::Manifest | Self::Values => "the file",
            Self::Item { .. } => "the front matter",
        }
    }
}

/// The settings found in a file, and the structural problems: unknown and missing settings, and
/// tables where values belong.
pub(crate) struct Walk<'a> {
    file: &'a SourceFile,
    layer: Layer,
    pub(crate) leaves: Vec<Leaf<'a>>,
    pub(crate) problems: Vec<Problem>,
    /// The tables of settings, and where each is, `None` for one that is no table.
    tables: BTreeMap<String, Option<Position>>,
}

/// One setting found in a file.
pub(crate) struct Leaf<'a> {
    pub(crate) file: &'a Path,
    pub(crate) field: &'static Field,
    pub(crate) setting: String,
    pub(crate) node: &'a Node,
    pub(crate) layer: Layer,
}

impl<'a> Walk<'a> {
    /// Walks `file` against `schema`. Required settings named in `given` are not reported missing,
    /// because another source supplies them.
    pub(crate) fn new(
        file: &'a SourceFile,
        schema: &'static [Field],
        layer: Layer,
        given: &[&str],
    ) -> Self {
        let mut walk = Self {
            file,
            layer,
            leaves: Vec::new(),
            problems: Vec::new(),
            tables: BTreeMap::new(),
        };
        let mut tables = BTreeMap::new();
        match &file.root.value {
            Value::Table(entries) => walk.table(entries, "", schema, &mut tables),
            other => walk.problems.push(
                Problem::new(
                    ProblemCode::WrongType,
                    &file.path,
                    format!(
                        "{} must be a table, but is {}",
                        layer.subject(),
                        other.kind()
                    ),
                )
                .at(file.root.position),
            ),
        }
        let noun = layer.noun();
        let missing = schema
            .iter()
            .filter(|field| field.required && !given.contains(&field.name))
            .filter(|field| walk.leaves.iter().all(|leaf| leaf.field.name != field.name))
            .filter_map(|field| {
                let parent = field.name.rsplit_once('.').map(|(parent, _)| parent);
                // A parent of the wrong type is already reported; its children are not.
                let position = match parent.map(|parent| tables.get(parent)) {
                    Some(Some(None)) => return None,
                    found => found.flatten().copied().flatten(),
                };
                let problem = Problem::new(
                    ProblemCode::MissingSetting,
                    &file.path,
                    format!("the required {noun} `{}` is missing", field.name),
                )
                .setting(field.name)
                .expected(field.kind.article());
                Some(position.map_or(problem.clone(), |position| problem.at(position)))
            })
            .collect::<Vec<_>>();
        walk.problems.extend(missing);
        walk.tables = tables;
        walk
    }

    /// Walks the entries of the table at `prefix`.
    fn table(
        &mut self,
        entries: &'a [(Key, Node)],
        prefix: &str,
        schema: &'static [Field],
        tables: &mut BTreeMap<String, Option<Position>>,
    ) {
        for (key, node) in entries {
            let setting = join(prefix, &key.name);
            let nested = format!("{setting}.");
            if let Some(field) = schema.iter().find(|field| field.name == setting) {
                self.leaves.push(Leaf {
                    file: &self.file.path,
                    field,
                    setting,
                    node,
                    layer: self.layer,
                });
            } else if schema.iter().any(|field| field.name.starts_with(&nested)) {
                match &node.value {
                    Value::Table(inner) => {
                        tables.insert(setting.clone(), Some(key.position));
                        self.table(inner, &setting, schema, tables);
                    }
                    other => {
                        tables.insert(setting.clone(), None);
                        self.problems.push(
                            Problem::new(
                                ProblemCode::WrongType,
                                &self.file.path,
                                format!("`{setting}` must be a table, but is {}", other.kind()),
                            )
                            .at(node.position)
                            .setting(setting)
                            .expected("a table"),
                        );
                    }
                }
            } else {
                self.problems
                    .push(self.unknown(key, &setting, prefix, schema));
            }
        }
    }

    /// What an item's field `setting` belongs to, and the help, when it is a field of the other
    /// shape: `parent` on a dated item, or `sticky` on a hierarchical one
    /// (specs/013-custom-content-types research R4).
    fn other_kind(layer: Layer, setting: &str) -> Option<(String, String)> {
        let Layer::Item {
            hierarchical,
            custom,
        } = layer
        else {
            return None;
        };
        let (shape, field) = if hierarchical {
            ("dated", "sticky")
        } else {
            ("hierarchical", "parent")
        };
        (setting == field).then(|| match custom {
            None if hierarchical => (
                "posts, not pages".to_owned(),
                "remove it, or move the file to `content/posts/` if it is meant to be one"
                    .to_owned(),
            ),
            None => (
                "pages, not posts".to_owned(),
                "remove it, or move the file to `content/pages/` if it is meant to be one"
                    .to_owned(),
            ),
            Some(slug) => (
                format!("{shape} items, and `{slug}` is not {shape}"),
                format!(
                    "remove it, or change `hierarchical` of `[types.{slug}]` in site.toml if its \
                 items are meant to be {shape}"
                ),
            ),
        })
    }

    /// The problem for a key the schema does not have.
    fn unknown(&self, key: &Key, setting: &str, prefix: &str, schema: &'static [Field]) -> Problem {
        let siblings = siblings(schema, prefix);
        let shown = shown(setting);
        if let Some((belongs, help)) = Self::other_kind(self.layer, setting) {
            Problem::new(
                ProblemCode::FieldOfOtherKind,
                &self.file.path,
                format!("`{setting}` is a field of {belongs}"),
            )
            .at(key.position)
            .setting(setting)
            .help(Some(help))
        } else if self.layer == Layer::Manifest && RESERVED_MANIFEST_SETTINGS.contains(&setting) {
            Problem::new(
                ProblemCode::NotSupportedYet,
                &self.file.path,
                format!(
                    "this version of WhisperCMS does not support `{setting}` of extensions yet"
                ),
            )
            .at(key.position)
            .setting(setting)
            .help(Some(
                "update WhisperCMS, or use a version of the extension that does without it"
                    .to_owned(),
            ))
        } else if self.layer == Layer::Settings
            && prefix.is_empty()
            && SITE_SETTING_NAMES.contains(&setting)
        {
            Problem::new(
                ProblemCode::SiteSettingInLocalSettings,
                &self.file.path,
                format!("`{setting}` is a site setting, which local settings cannot change"),
            )
            .at(key.position)
            .setting(setting)
            .help(Some(
                "set it in `site.toml` in the site repository instead".to_owned(),
            ))
        } else {
            let help = if self.layer == Layer::Manifest && setting == "configuration" {
                Some("declare what a site can set in tables such as `[settings.days]`".to_owned())
            } else if self.layer == Layer::Values {
                Some("put the extension's settings below the line `[settings]`".to_owned())
            } else {
                suggestion(&key.name, siblings.iter().copied())
                    .map(|name| format!("did you mean `{}`?", join(prefix, name)))
            };
            let names: Vec<String> = siblings.iter().map(|name| format!("`{name}`")).collect();
            Problem::new(
                ProblemCode::UnknownSetting,
                &self.file.path,
                format!("unknown {} `{shown}`", self.layer.noun()),
            )
            .at(key.position)
            .setting(shown)
            .expected(format!("one of {}", names.join(", ")))
            .help(help)
        }
    }

    /// The path of the file walked.
    pub(crate) fn file_path(&self) -> &'a Path {
        &self.file.path
    }

    /// Where the table of settings `name` is, if the file has it, also when it is empty.
    pub(crate) fn table_at(&self, name: &str) -> Option<Position> {
        self.tables.get(name).copied().flatten()
    }

    /// The setting named `name`, if the file has it.
    pub(crate) fn leaf(&self, name: &str) -> Option<&Leaf<'a>> {
        self.leaves.iter().find(|leaf| leaf.field.name == name)
    }

    /// The problem with the file's `schema` setting, when its version is not supported.
    pub(crate) fn unsupported_schema(
        &self,
        check: fn(i64) -> Result<SchemaVersion, InvalidValue>,
    ) -> Option<Problem> {
        self.leaf("schema")
            .and_then(|leaf| leaf.integer().ok().map(|n| (leaf, n)))
            .and_then(|(leaf, n)| check(n).err().map(|e| leaf.problem(&e)))
    }
}

impl Leaf<'_> {
    /// The value as text.
    pub(crate) fn string(&self) -> Result<&str, Vec<Problem>> {
        match &self.node.value {
            Value::String(text) => Ok(text),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// The value as a whole number.
    pub(crate) fn integer(&self) -> Result<i64, Vec<Problem>> {
        match &self.node.value {
            Value::Integer(n) => Ok(*n),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// The value as `true` or `false`.
    pub(crate) fn boolean(&self) -> Result<bool, Vec<Problem>> {
        match &self.node.value {
            Value::Boolean(value) => Ok(*value),
            other => {
                Err(vec![self.wrong_type(other).help(Some(
                    "write `true` or `false`, without quotes".to_owned(),
                ))])
            }
        }
    }

    /// The value as a table.
    pub(crate) fn table(&self) -> Result<&[(Key, Node)], Vec<Problem>> {
        match &self.node.value {
            Value::Table(entries) => Ok(entries),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// `result`, with a rejected value turned into a problem at this setting.
    pub(crate) fn check<T>(&self, result: Result<T, InvalidValue>) -> Result<T, Vec<Problem>> {
        result.map_err(|e| vec![self.problem(&e)])
    }

    /// The problem for a rejected value of this setting.
    pub(crate) fn problem(&self, error: &InvalidValue) -> Problem {
        let time_zone = match &self.node.value {
            Value::String(text) if self.field.name == "site.time_zone" => Some(text.as_str()),
            _ => None,
        };
        Problem::new(
            code_of(error),
            self.file,
            format!("`{}` {error}", self.setting),
        )
        .at(self.node.position)
        .setting(&self.setting)
        .help(help_for(error, time_zone))
    }

    /// The problem for a value of the wrong kind.
    pub(crate) fn wrong_type(&self, found: &Value) -> Problem {
        Problem::new(
            ProblemCode::WrongType,
            self.file,
            format!(
                "`{}` must be {}, but is {}",
                self.setting,
                self.field.kind.article(),
                found.kind()
            ),
        )
        .at(self.node.position)
        .setting(&self.setting)
        .expected(self.field.kind.article())
    }
}

/// Moves the problems of `slot` into `problems` and returns its value, if any.
pub(crate) fn take<T>(
    slot: Option<Result<T, Vec<Problem>>>,
    problems: &mut Vec<Problem>,
) -> Option<T> {
    match slot {
        Some(Ok(value)) => Some(value),
        Some(Err(found)) => {
            problems.extend(found);
            None
        }
        None => None,
    }
}

/// The candidate most like `name`, if it is similar enough.
pub(crate) fn suggestion<'a>(
    name: &str,
    candidates: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    candidates
        .map(|candidate| (strsim::jaro_winkler(name, candidate), candidate))
        .filter(|(score, _)| *score >= SUGGESTION_THRESHOLD)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, candidate)| candidate)
}

/// The names one level below `prefix` in `schema`, in schema order, without repeats.
pub(crate) fn siblings(schema: &'static [Field], prefix: &str) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for field in schema {
        let rest = if prefix.is_empty() {
            Some(field.name)
        } else {
            field
                .name
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_prefix('.'))
        };
        if let Some(name) = rest.and_then(|rest| rest.split('.').next())
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// `prefix.name`, or `name` at the top level.
pub(crate) fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}

/// `text` as it may be quoted in a message: at most 60 characters, with control and
/// direction-changing characters escaped, so a message shows what is there and nothing else
/// (FR-016).
pub(crate) fn shown(text: &str) -> String {
    shown_up_to(text, QUOTED_CHARACTERS)
}

/// `text` as [`shown`] gives it, but of at most `most` characters, before any is escaped.
pub(crate) fn shown_up_to(text: &str, most: usize) -> String {
    let mut shown: String = text
        .chars()
        .take(most)
        .flat_map(|c| {
            let hidden = c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{feff}');
            let escaped: Vec<char> = if hidden {
                c.escape_unicode().collect()
            } else {
                vec![c]
            };
            escaped
        })
        .collect();
    if text.chars().nth(most).is_some() {
        shown.push('…');
    }
    shown
}
