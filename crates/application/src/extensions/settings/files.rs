//! The settings files of a site: which there are, and what each gives (specs/029-extension-configuration
//! contracts/configuration.md, *Settings files*).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::configuration::{BaseAddress, EnvironmentName, Environments, SchemaVersion};
use domain::content::Written;
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::media::Library;
use domain::policy::ExtensionId;
use domain::setting::{
    FileValues, Refusal, SETTINGS_DIRECTORY, SettingDeclarations, SettingProblem, SettingsPlace,
};

use super::super::contents::{at, why_unreadable};
use super::super::installed::{NOT_OURS, strays};
use super::super::{Notice, NoticeCode, PackageFiles};
use super::{SettingMedium, refused};
use crate::configuration::load::read_problems;
use crate::configuration::walk::{Layer, Walk, suggestion};
use crate::configuration::{
    ConfigurationFiles, Field, FieldKind, Key, Node, Problem, ProblemCode, ReadError,
};
use crate::content::ContentEntry;
use crate::content::fields::written;

/// The most files, and folders, below the folder of settings files.
const MOST: usize = 5_000;

/// The most bytes of a settings file.
const FILE: u64 = 1 << 20;

/// The settings of a settings file. `docs/guide/extensions.md` has the same table, which a test compares.
pub const SETTINGS_FILE_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The version of this format: 1.",
    },
    Field {
        name: "settings",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The value of each setting, by its name.",
    },
];

/// Where a site keeps the settings of its extensions, and what they are for.
#[derive(Clone, Copy, Debug)]
pub struct SiteSettings<'a> {
    /// The folder `settings` of the site repository.
    pub folder: &'a Path,
    /// The environments of the site.
    pub environments: &'a Environments,
    /// The one that a server is for; `None` when nothing is served.
    pub serving: Option<&'a EnvironmentName>,
    /// The theme that shows the site. If it has a parent, what it gives the settings of that one counts.
    pub theme: Option<&'a ExtensionId>,
    /// The address of the site, with which paths on it begin.
    pub base: &'a BaseAddress,
    /// Its sources of media, to which settings can lead.
    pub library: &'a Library,
}

/// The files below the folder `settings` of a site.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsFiles {
    /// The path of each file that can have settings.
    files: BTreeMap<SettingsPlace, PathBuf>,
    /// Why it is not known which files there are.
    pub(super) unlisted: Option<Problem>,
    /// What nothing reads.
    strays: Vec<Problem>,
}

/// What there is to say of settings files that keeps no extension from being loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsReview {
    /// What is wrong with files that nothing reads, or not in the environment of the server.
    pub problems: Vec<Problem>,
    /// Files for extensions that are not installed.
    pub notices: Vec<Notice>,
}

/// What one file gives.
#[derive(Debug, Default)]
pub(super) struct Given {
    pub(super) values: FileValues,
    pub(super) problems: Vec<Problem>,
    /// The names of the settings whose values are refused.
    pub(super) refused: BTreeSet<String>,
    /// Whether its settings are known at all.
    pub(super) unread: bool,
    /// Whether there is such a file.
    pub(super) there: bool,
    /// Whether it has `[settings]`.
    pub(super) table: bool,
    /// The media that it names.
    pub(super) media: Vec<SettingMedium>,
}

impl SettingsFiles {
    /// Finds the files of `site`. Reads none of them.
    #[must_use]
    pub fn find(files: &impl PackageFiles, site: &SiteSettings<'_>) -> Self {
        let top = site.folder;
        let unlisted = |code, message: String| Self {
            unlisted: Some(Problem::new(code, top, message).help(Some(NOT_OURS.to_owned()))),
            ..Self::default()
        };
        let entries = match files.entries(top, MOST) {
            Ok(entries) if entries.complete => entries.found,
            Ok(_) => {
                let message = format!("there are more than {MOST} files or folders below this one");
                return unlisted(ProblemCode::TooManyFiles, message);
            }
            Err(ReadError::NotFound) => return Self::default(),
            Err(error) => {
                let message = format!("the folder cannot be read: {}", why_unreadable(error));
                return unlisted(ProblemCode::Unreadable, message);
            }
        };
        let mut found = Self::default();
        let mut strangers: Vec<&ContentEntry> = Vec::new();
        for entry in &entries {
            let parts = entry.path.components();
            let parts: Vec<_> = parts
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            let path = format!("{SETTINGS_DIRECTORY}/{}", parts.join("/"));
            let Some(place) = SettingsPlace::parse(&path) else {
                strangers.push(entry);
                continue;
            };
            let file = top.join(&entry.path);
            let of = place.environment.as_ref();
            match of.filter(|name| site.environments.branch(name.as_str()).is_none()) {
                Some(name) => found.strays.push(no_environment(&file, name, site)),
                None => {
                    found.files.insert(place, file);
                }
            }
        }
        found.strays.extend(strays(
            top,
            &strangers,
            "this is no settings file, and nothing reads it; an extension's are \
             `settings/<publisher>/<name>/settings.toml` and `settings.<environment>.toml` beside it",
            "rename it, or delete it if a tool left it behind, as `.DS_Store`",
            "are no settings files",
        ));
        found
    }

    /// What there is to say of files that belong to none of the extensions at the places `installed`, or
    /// are for an environment that the site does not have.
    pub(in super::super) fn review(&self, installed: &BTreeSet<String>) -> SettingsReview {
        SettingsReview {
            problems: self.unlisted.iter().chain(&self.strays).cloned().collect(),
            notices: self.without_extension(installed),
        }
    }

    /// Tells of the files for extensions that are none of `installed`.
    fn without_extension(&self, installed: &BTreeSet<String>) -> Vec<Notice> {
        let mut told = BTreeSet::new();
        let unused = self.files.iter().filter(|(place, _)| {
            !installed.contains(&format!("{EXTENSIONS_DIRECTORY}/{}", place.extension))
                && told.insert(&place.extension)
        });
        let notice = |(place, file): (&SettingsPlace, &PathBuf)| Notice {
            code: NoticeCode::SettingsNotInstalled,
            file: file.clone(),
            message: format!(
                "there are settings for `{}`, which is not installed",
                place.extension
            ),
            help: "keep them if you mean to install it again, or delete them".to_owned(),
        };
        unused.map(notice).collect()
    }

    /// The path of the file of `extension` for `environment`, whether it is there or not.
    pub(super) fn path(
        site: &SiteSettings<'_>,
        extension: &ExtensionId,
        environment: Option<&EnvironmentName>,
    ) -> PathBuf {
        let place = SettingsPlace {
            extension: extension.clone(),
            environment: environment.cloned(),
        };
        let path = place.path();
        let below = path.strip_prefix(SETTINGS_DIRECTORY).unwrap_or(&path);
        at(site.folder, below.trim_start_matches('/'))
    }

    /// What the file of `extension` for `environment`, or for all, gives to the settings `declared`.
    pub(super) fn read(
        &self,
        (files, documents): (&impl PackageFiles, &impl ConfigurationFiles),
        extension: &ExtensionId,
        environment: Option<&EnvironmentName>,
        declared: &SettingDeclarations,
    ) -> Given {
        let place = SettingsPlace {
            extension: extension.clone(),
            environment: environment.cloned(),
        };
        let Some(path) = self.files.get(&place) else {
            return Given::default();
        };
        let bytes = files.read(path, FILE);
        match bytes.and_then(|bytes| documents.parse(path, &bytes)) {
            Err(error) => Given {
                problems: unread(path, error),
                unread: true,
                there: true,
                ..Given::default()
            },
            Ok(file) => {
                let walk = Walk::new(&file, SETTINGS_FILE_SCHEMA, Layer::Values, &[]);
                if let Some(problem) = walk.unsupported_schema(SchemaVersion::extension_settings) {
                    return Given {
                        problems: vec![problem],
                        unread: true,
                        there: true,
                        ..Given::default()
                    };
                }
                let mut problems = walk.problems.clone();
                let schema = walk.leaf("schema").map(|leaf| leaf.integer().map(drop));
                problems.extend(schema.and_then(Result::err).into_iter().flatten());
                let given = walk.leaf("settings").map(|leaf| leaf.table());
                let unread = matches!(given, Some(Err(_)));
                let table = given.is_some();
                let given = match given {
                    None => &[],
                    Some(Ok(given)) => given,
                    Some(Err(found)) => {
                        problems.extend(found);
                        &[]
                    }
                };
                let (values, found) = values(declared, given);
                let refused = found.iter().map(|one| one.setting.clone()).collect();
                problems.extend(found.iter().map(|one| told(path, given, one, declared)));
                Given {
                    media: SettingMedium::all(path, given, &values),
                    values,
                    problems,
                    refused,
                    unread,
                    there: true,
                    table,
                }
            }
        }
    }
}

/// The values that `given` has for `declared`, and why the others are refused.
pub(super) fn values(
    declared: &SettingDeclarations,
    given: &[(Key, Node)],
) -> (FileValues, Vec<SettingProblem>) {
    let given = given.iter();
    let given: Vec<(&str, Written<'_>)> = given
        .map(|(key, node)| (key.name.as_str(), written(node)))
        .collect();
    declared.read(&given)
}

/// The problem that `found` is among the values `given` in `file`, at its place, with the nearest name for
/// one that is not known.
pub(super) fn told(
    file: &Path,
    given: &[(Key, Node)],
    found: &SettingProblem,
    declared: &SettingDeclarations,
) -> Problem {
    let whole = Node {
        position: crate::configuration::Position::new(1, 1),
        value: crate::configuration::Value::Boolean(false),
    };
    let written = given.iter().find(|(key, _)| key.name == found.setting);
    let node = written.map_or(&whole, |(_, node)| node);
    let shown = crate::configuration::walk::shown(&found.setting);
    let problem = refused(file, &shown, node, found);
    let (name, names) = match found.refusal {
        Refusal::UnknownSetting => (Some(&found.setting), declared.names()),
        Refusal::UnknownField => (found.field.as_ref(), declared.fields_of(&found.setting)),
        _ => return problem,
    };
    let problem = match (written, &found.refusal) {
        (Some((key, _)), Refusal::UnknownSetting) => problem.at(key.position),
        _ => problem,
    };
    if names.is_empty() {
        return problem.help(Some(
            "delete it: this version of the extension declares no settings".to_owned(),
        ));
    }
    let near = name.and_then(|name| suggestion(name, names.iter().copied()));
    let all: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    problem
        .expected(format!("one of {}", all.join(", ")))
        .help(near.map(|near| format!("did you mean `{near}`?")))
}

/// Why the settings file at `path` could not be read.
fn unread(path: &Path, error: ReadError) -> Vec<Problem> {
    if error == ReadError::IsLink {
        let message = "the file is a link, which is not followed";
        let help = "put the file itself there";
        let problem = Problem::new(ProblemCode::IsLink, path, message);
        return vec![problem.help(Some(help.to_owned()))];
    }
    read_problems(path, error)
}

/// The problem that `file` is for an environment that `site` does not have.
fn no_environment(file: &Path, name: &EnvironmentName, site: &SiteSettings<'_>) -> Problem {
    let names: Vec<_> = site.environments.iter().map(|(name, _)| name).collect();
    let near = suggestion(name.as_str(), names.iter().map(|name| name.as_str()));
    let all: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    Problem::new(
        ProblemCode::UnknownEnvironment,
        file,
        format!("the site has no environment `{name}`, so nothing reads this file"),
    )
    .expected(format!("one of {}", all.join(", ")))
    .help(Some(near.map_or_else(
        || "delete it, or add the environment to `[environments]` in site.toml".to_owned(),
        |near| format!("did you mean `settings.{near}.toml`?"),
    )))
}
