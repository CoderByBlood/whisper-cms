//! Checking parsed files against their schemas (research R2, R3; FR-006 to FR-010).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    KeySourceSettings, RepositorySource, SchemaVersion, SiteConfiguration, SiteDescription,
    SiteDirectory, SiteTitle, TimeZoneName, time_zone_names,
};
use domain::repository::CommitId;

use super::walk::{Layer, Leaf, Walk, suggestion, take};
use super::{
    COMMAND_LINE, FieldKind, Invalid, Key, Node, Overrides, Position, Problem, ProblemCode,
    SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, Value,
};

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
pub(super) const fn code_of(error: &InvalidValue) -> ProblemCode {
    match error {
        InvalidValue::Credentials => ProblemCode::CredentialInAddress,
        InvalidValue::Insecure => ProblemCode::InsecureAddress,
        InvalidValue::DuplicateBranch { .. } => ProblemCode::DuplicateBranch,
        InvalidValue::Unsupported { .. } => ProblemCode::UnsupportedSchema,
        _ => ProblemCode::InvalidValue,
    }
}

/// Help for a rejected value, when there is a specific fix.
pub(super) fn help_for(error: &InvalidValue, time_zone: Option<&str>) -> Option<String> {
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
            layer: leaf.layer,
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
