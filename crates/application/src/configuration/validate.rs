//! Checking parsed files against their schemas (research R2, R3; FR-006 to FR-010).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    KeySourceSettings, RepositorySource, SchemaVersion, SiteConfiguration, SiteDescription,
    SiteDirectory, SiteTitle, TimeZoneName, time_zone_names,
};
use domain::repository::CommitId;

use super::schema::SITE_SETTING_NAMES;
use super::{
    COMMAND_LINE, Field, FieldKind, Invalid, Key, Node, Overrides, Position, Problem, ProblemCode,
    SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, Value,
};

/// The least Jaro–Winkler similarity for a "did you mean" suggestion (research R3).
const SUGGESTION_THRESHOLD: f64 = 0.8;

/// Checks a site configuration file and builds the configuration it describes.
///
/// # Errors
///
/// [`Invalid`] with every problem in the file, in position order. When the schema version is not
/// supported, that is the only problem reported, because the rest of the file follows another
/// schema.
pub fn validate_site(file: &SourceFile) -> Result<SiteConfiguration, Invalid> {
    let walk = Walk::new(file, SITE_SCHEMA, Layer::Site, &[]);
    if let Some(problem) = walk.unsupported_schema(SchemaVersion::site) {
        return Err(Invalid::one(problem));
    }
    let mut problems = walk.problems.clone();
    take(
        walk.leaf("schema").map(|l| l.integer().map(drop)),
        &mut problems,
    );
    let title = take(
        walk.leaf("site.title")
            .map(|l| l.string().and_then(|s| l.check(SiteTitle::new(s)))),
        &mut problems,
    );
    let description = take(
        walk.leaf("site.description")
            .map(|l| l.string().and_then(|s| l.check(SiteDescription::new(s)))),
        &mut problems,
    );
    let base_address = take(
        walk.leaf("site.base_address")
            .map(|l| l.string().and_then(|s| l.check(BaseAddress::parse(s)))),
        &mut problems,
    );
    let time_zone = take(
        Some(
            walk.leaf("site.time_zone")
                .map_or(Ok(TimeZoneName::utc()), |l| {
                    l.string().and_then(|s| l.check(TimeZoneName::parse(s)))
                }),
        ),
        &mut problems,
    );
    let environments = take(
        walk.leaf("environments")
            .map(|l| l.table().and_then(|entries| environments(l, entries))),
        &mut problems,
    );
    match (
        problems.is_empty(),
        title,
        base_address,
        time_zone,
        environments,
    ) {
        (true, Some(title), Some(base_address), Some(time_zone), Some(environments)) => Ok(
            SiteConfiguration::new(title, description, base_address, time_zone, environments),
        ),
        _ => Err(Invalid::new(problems)),
    }
}

/// Checks the local instance settings: the settings file, if there is one, with `overrides`
/// taking precedence over it. Relative paths in the file are resolved against the file's
/// directory, and those in `overrides` against `overrides.base`.
///
/// # Errors
///
/// [`Invalid`] with every problem, grouped by the file or [`COMMAND_LINE`] they come from.
pub fn validate_settings(
    file: Option<&SourceFile>,
    overrides: &Overrides,
) -> Result<InstanceSettings, Invalid> {
    let given: Vec<&str> = [
        overrides.site_directory.as_ref().map(|_| "site_directory"),
        overrides.repository.as_ref().map(|_| "repository"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let walk = file.map(|file| Walk::new(file, SETTINGS_SCHEMA, Layer::Settings, &given));
    let unsupported = walk
        .as_ref()
        .and_then(|walk| walk.unsupported_schema(SchemaVersion::settings));
    if let Some(problem) = unsupported {
        return Err(Invalid::one(problem));
    }
    let mut problems = walk.as_ref().map_or_default(|w| w.problems.clone());
    take(
        walk.as_ref()
            .and_then(|w| w.leaf("schema"))
            .map(|l| l.integer().map(drop)),
        &mut problems,
    );
    let directory = file.map_or_else(PathBuf::new, |f| {
        f.path.parent().map_or_default(Path::to_path_buf)
    });
    let command_line = Path::new(COMMAND_LINE);
    let site_directory = take(
        match &overrides.site_directory {
            Some(path) => Some(SiteDirectory::new(overrides.base.join(path)).map_err(|e| {
                override_problem("site_directory", "--site-dir or WHISPER_SITE_DIR", &e)
            })),
            None => walk
                .as_ref()
                .and_then(|w| w.leaf("site_directory"))
                .map(|l| {
                    l.string()
                        .and_then(|s| l.check(SiteDirectory::new(directory.join(s))))
                }),
        },
        &mut problems,
    );
    let repository = take(
        match &overrides.repository {
            Some(text) => Some(
                RepositorySource::parse(text, &overrides.base)
                    .map(Some)
                    .map_err(|e| {
                        override_problem("repository", "--repository or WHISPER_REPOSITORY", &e)
                    }),
            ),
            None => Some(
                walk.as_ref()
                    .and_then(|w| w.leaf("repository"))
                    .map(|l| {
                        l.string()
                            .and_then(|s| l.check(RepositorySource::parse(s, &directory)))
                    })
                    .transpose(),
            ),
        },
        &mut problems,
    );
    let certificate = optional(
        walk.as_ref(),
        "repository_certificate",
        &mut problems,
        |l| l.string().map(|s| directory.join(s)),
    );
    let trusted = optional(walk.as_ref(), "trusted_commit", &mut problems, |l| {
        l.string().and_then(|s| l.check(CommitId::parse(s)))
    });
    let secrets = take(
        Some(key_source(
            walk.as_ref(),
            &directory,
            site_directory.as_ref(),
        )),
        &mut problems,
    );
    if walk.is_none() && site_directory.is_none() && problems.is_empty() {
        problems.push(
            Problem::new(
                ProblemCode::MissingSetting,
                command_line,
                "no site directory was given",
            )
            .setting("site_directory")
            .help(Some(
                "give a settings file, or --site-dir or WHISPER_SITE_DIR".to_owned(),
            )),
        );
    }
    match (problems.is_empty(), site_directory, repository, secrets) {
        (true, Some(site_directory), Some(repository), Some(secrets)) => {
            Ok(InstanceSettings::new(site_directory, repository)
                .with_repository_certificate(certificate)
                .with_trusted_commit(trusted)
                .with_secrets(secrets))
        }
        _ => Err(Invalid::new(problems)),
    }
}

/// The optional setting `name`, read with `read` when the file has it; its problems are added to
/// `problems`.
fn optional<T>(
    walk: Option<&Walk<'_>>,
    name: &str,
    problems: &mut Vec<Problem>,
    read: impl FnOnce(&Leaf<'_>) -> Result<T, Vec<Problem>>,
) -> Option<T> {
    take(walk.and_then(|w| w.leaf(name)).map(read), problems)
}

/// The `[secrets]` settings: where the protection key comes from (specs/006-secrets-store
/// data-model.md "Settings"). Relative key files are resolved against `directory`.
fn key_source(
    walk: Option<&Walk<'_>>,
    directory: &Path,
    site_directory: Option<&SiteDirectory>,
) -> Result<KeySourceSettings, Vec<Problem>> {
    let key = walk.and_then(|w| w.leaf("secrets.key"));
    let key_file = walk.and_then(|w| w.leaf("secrets.key_file"));
    let kind = key.map_or(Ok("platform"), Leaf::string)?;
    match (kind, key, key_file) {
        ("file", _, Some(leaf)) => {
            let path = directory.join(leaf.string()?);
            leaf.check(
                site_directory.map_or(Ok(KeySourceSettings::File(path.clone())), |site| {
                    KeySourceSettings::file(path, site)
                }),
            )
        }
        ("platform", _, None) => Ok(KeySourceSettings::Platform),
        ("environment", _, None) => Ok(KeySourceSettings::Environment),
        ("platform" | "environment", _, Some(leaf)) => {
            Err(vec![leaf.problem(&InvalidValue::Malformed {
                reason: "is used only when `secrets.key` is \"file\"",
            })])
        }
        ("file", Some(leaf), None) => Err(vec![
            Problem::new(
                ProblemCode::MissingSetting,
                leaf.file,
                "the setting `secrets.key_file` is required when `secrets.key` is \"file\"",
            )
            .at(leaf.node.position)
            .setting("secrets.key_file")
            .expected(FieldKind::String.article()),
        ]),
        (_, leaf, _) => Err(leaf
            .map(|leaf| {
                leaf.problem(&InvalidValue::Malformed {
                    reason: "must be \"platform\", \"file\", or \"environment\"",
                })
            })
            .into_iter()
            .collect()),
    }
}

/// Moves the problems of `slot` into `problems` and returns its value, if any.
fn take<T>(slot: Option<Result<T, Vec<Problem>>>, problems: &mut Vec<Problem>) -> Option<T> {
    match slot {
        Some(Ok(value)) => Some(value),
        Some(Err(found)) => {
            problems.extend(found);
            None
        }
        None => None,
    }
}

/// A problem with a value given as an option or environment variable.
fn override_problem(setting: &str, given_by: &str, error: &InvalidValue) -> Vec<Problem> {
    vec![
        Problem::new(
            code_of(error),
            Path::new(COMMAND_LINE),
            format!("`{setting}` {error}"),
        )
        .setting(setting)
        .help(Some(format!("it was given by {given_by}"))),
    ]
}

/// The problem code for a rejected value.
const fn code_of(error: &InvalidValue) -> ProblemCode {
    match error {
        InvalidValue::Credentials => ProblemCode::CredentialInAddress,
        InvalidValue::Insecure => ProblemCode::InsecureAddress,
        InvalidValue::DuplicateBranch { .. } => ProblemCode::DuplicateBranch,
        InvalidValue::Unsupported { .. } => ProblemCode::UnsupportedSchema,
        _ => ProblemCode::InvalidValue,
    }
}

/// Help for a rejected value, when there is a specific fix.
fn help_for(error: &InvalidValue, time_zone: Option<&str>) -> Option<String> {
    match error {
        InvalidValue::UnknownTimeZone => {
            let zones = time_zone_names();
            time_zone
                .and_then(|name| suggestion(name, zones.iter().map(String::as_str)))
                .map(|zone| format!("did you mean `{zone}`?"))
        }
        InvalidValue::Credentials => Some(
            "remove the user name and password; credentials are never kept in configuration files"
                .to_owned(),
        ),
        _ => None,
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

/// Which layer a file belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Site,
    Settings,
}

/// The settings found in a file, and the structural problems: unknown and missing settings, and
/// tables where values belong.
struct Walk<'a> {
    file: &'a SourceFile,
    leaves: Vec<Leaf<'a>>,
    problems: Vec<Problem>,
}

/// One setting found in a file.
struct Leaf<'a> {
    file: &'a Path,
    field: &'static Field,
    setting: String,
    node: &'a Node,
}

impl<'a> Walk<'a> {
    /// Walks `file` against `schema`. Required settings named in `given` are not reported missing,
    /// because another source supplies them.
    fn new(file: &'a SourceFile, schema: &'static [Field], layer: Layer, given: &[&str]) -> Self {
        let mut walk = Self {
            file,
            leaves: Vec::new(),
            problems: Vec::new(),
        };
        let mut tables = BTreeMap::new();
        match &file.root.value {
            Value::Table(entries) => walk.table(entries, "", schema, layer, &mut tables),
            other => walk.problems.push(
                Problem::new(
                    ProblemCode::WrongType,
                    &file.path,
                    format!("the file must be a table, but is {}", other.kind()),
                )
                .at(file.root.position),
            ),
        }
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
                    format!("the required setting `{}` is missing", field.name),
                )
                .setting(field.name)
                .expected(field.kind.article());
                Some(position.map_or(problem.clone(), |position| problem.at(position)))
            })
            .collect::<Vec<_>>();
        walk.problems.extend(missing);
        walk
    }

    /// Walks the entries of the table at `prefix`.
    fn table(
        &mut self,
        entries: &'a [(Key, Node)],
        prefix: &str,
        schema: &'static [Field],
        layer: Layer,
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
                });
            } else if schema.iter().any(|field| field.name.starts_with(&nested)) {
                match &node.value {
                    Value::Table(inner) => {
                        tables.insert(setting.clone(), Some(key.position));
                        self.table(inner, &setting, schema, layer, tables);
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
                    .push(self.unknown(key, &setting, prefix, schema, layer));
            }
        }
    }

    /// The problem for a key the schema does not have.
    fn unknown(
        &self,
        key: &Key,
        setting: &str,
        prefix: &str,
        schema: &'static [Field],
        layer: Layer,
    ) -> Problem {
        let siblings = siblings(schema, prefix);
        if layer == Layer::Settings && prefix.is_empty() && SITE_SETTING_NAMES.contains(&setting) {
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
            let help = suggestion(&key.name, siblings.iter().copied())
                .map(|name| format!("did you mean `{}`?", join(prefix, name)));
            let names: Vec<String> = siblings.iter().map(|name| format!("`{name}`")).collect();
            Problem::new(
                ProblemCode::UnknownSetting,
                &self.file.path,
                format!("unknown setting `{setting}`"),
            )
            .at(key.position)
            .setting(setting)
            .expected(format!("one of {}", names.join(", ")))
            .help(help)
        }
    }

    /// The setting named `name`, if the file has it.
    fn leaf(&self, name: &str) -> Option<&Leaf<'a>> {
        self.leaves.iter().find(|leaf| leaf.field.name == name)
    }

    /// The problem with the file's `schema` setting, when its version is not supported.
    fn unsupported_schema(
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
    fn string(&self) -> Result<&str, Vec<Problem>> {
        match &self.node.value {
            Value::String(text) => Ok(text),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// The value as a whole number.
    fn integer(&self) -> Result<i64, Vec<Problem>> {
        match &self.node.value {
            Value::Integer(n) => Ok(*n),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// The value as a table.
    fn table(&self) -> Result<&[(Key, Node)], Vec<Problem>> {
        match &self.node.value {
            Value::Table(entries) => Ok(entries),
            other => Err(vec![self.wrong_type(other)]),
        }
    }

    /// `result`, with a rejected value turned into a problem at this setting.
    fn check<T>(&self, result: Result<T, InvalidValue>) -> Result<T, Vec<Problem>> {
        result.map_err(|e| vec![self.problem(&e)])
    }

    /// The problem for a rejected value of this setting.
    fn problem(&self, error: &InvalidValue) -> Problem {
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
    fn wrong_type(&self, found: &Value) -> Problem {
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

/// Checks each entry of the `environments` table, then the set as a whole.
fn environments(leaf: &Leaf<'_>, entries: &[(Key, Node)]) -> Result<Environments, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut map = BTreeMap::new();
    for (key, node) in entries {
        let setting = format!("environments.{}", key.name);
        let entry = Leaf {
            file: leaf.file,
            field: leaf.field,
            setting,
            node,
        };
        let name = EnvironmentName::new(key.name.clone()).map_err(|e| {
            vec![
                Problem::new(
                    ProblemCode::InvalidValue,
                    leaf.file,
                    format!("the environment name `{}` {e}", key.name),
                )
                .at(key.position)
                .setting(&entry.setting),
            ]
        });
        let branch = match &node.value {
            Value::String(text) => entry.check(BranchName::new(text.clone())),
            other => Err(vec![
                Problem::new(
                    ProblemCode::WrongType,
                    leaf.file,
                    format!(
                        "`{}` must be a string, but is {}",
                        entry.setting,
                        other.kind()
                    ),
                )
                .at(node.position)
                .setting(&entry.setting)
                .expected(FieldKind::String.article()),
            ]),
        };
        match (name, branch) {
            (Ok(name), Ok(branch)) => {
                map.insert(name, (branch, node.position));
            }
            (name, branch) => {
                problems.extend(name.err().into_iter().flatten());
                problems.extend(branch.err().into_iter().flatten());
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let positions: BTreeMap<EnvironmentName, Position> = map
        .iter()
        .map(|(name, (_, position))| (name.clone(), *position))
        .collect();
    let branches = map
        .into_iter()
        .map(|(name, (branch, _))| (name, branch))
        .collect();
    Environments::new(branches).map_err(|error| {
        let at = match &error {
            InvalidValue::DuplicateBranch { environment, .. } => {
                positions.get(environment).copied()
            }
            _ => None,
        };
        let setting = match &error {
            InvalidValue::DuplicateBranch { environment, .. } => {
                format!("environments.{environment}")
            }
            _ => leaf.setting.clone(),
        };
        let problem = Problem::new(code_of(&error), leaf.file, format!("`{setting}` {error}"))
            .setting(setting)
            .at(at.unwrap_or(leaf.node.position));
        vec![problem]
    })
}

/// The names one level below `prefix` in `schema`, in schema order, without repeats.
fn siblings(schema: &'static [Field], prefix: &str) -> Vec<&'static str> {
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
fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}
