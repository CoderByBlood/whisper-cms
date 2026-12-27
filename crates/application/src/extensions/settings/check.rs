//! Checking the values that a site gives an extension, for all of its environments at once
//! (specs/029-extension-configuration research R6).

use std::collections::BTreeSet;
use std::sync::Arc;

use domain::configuration::EnvironmentName;
use domain::extension::Manifest;
use domain::setting::{
    FileValues, SettingDeclaration, SettingName, Settings, Shape, Source, Unresolved,
};

use super::SettingMedium;
use super::files::{Given, SettingsFiles, SiteSettings};
use crate::configuration::{ConfigurationFiles, Problem, ProblemCode};

use super::super::PackageFiles;

/// The settings of an extension in each environment of a site, checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckedSettings {
    /// The environments of the site, in the order of their names.
    pub environments: Vec<InEnvironment>,
    /// Every problem, with the environments in which it keeps the extension from being loaded.
    pub problems: Vec<(Problem, BTreeSet<EnvironmentName>)>,
    /// The media that the files of the site name.
    pub media: Vec<SettingMedium>,
}

/// The settings of an extension in one environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InEnvironment {
    /// The environment.
    pub name: EnvironmentName,
    /// Where the value of each setting comes from, in the order of the manifest.
    pub sources: Vec<(SettingName, Source)>,
    /// The settings; `None` if there is a problem with them.
    pub settings: Option<Arc<Settings>>,
}

impl CheckedSettings {
    /// Its settings in `environment`; `None` if there is a problem with them.
    #[must_use]
    pub fn settings(&self, environment: &EnvironmentName) -> Option<&Arc<Settings>> {
        let mut all = self.environments.iter();
        all.find(|one| one.name == *environment)
            .and_then(|one| one.settings.as_ref())
    }

    /// The problems that concern `environment`, and those that do not.
    #[must_use]
    pub fn split(&self, environment: &EnvironmentName) -> (Vec<Problem>, Vec<Problem>) {
        let all = self.problems.iter().cloned();
        let (own, others): (Vec<_>, Vec<_>) = all.partition(|(_, of)| of.contains(environment));
        let only = |some: Vec<(Problem, _)>| some.into_iter().map(|(problem, _)| problem).collect();
        (only(own), only(others))
    }
}

/// Checks what `found` has for the extension with `manifest`, for every environment of `site`, and gives
/// every problem at once. `child` has the values of the child theme that shows the site, for its parent. Never
/// fails because of a file.
pub fn check_settings(
    ports: (&impl PackageFiles, &impl ConfigurationFiles),
    manifest: &Manifest,
    found: &SettingsFiles,
    site: &SiteSettings<'_>,
    child: &FileValues,
) -> CheckedSettings {
    let (id, declared) = (manifest.id(), &manifest.settings);
    let names: Vec<_> = site.environments.iter().map(|(name, _)| name).collect();
    let everywhere: BTreeSet<_> = names.iter().map(|name| (*name).clone()).collect();
    let mut problems: Vec<(Problem, BTreeSet<EnvironmentName>)> = Vec::new();
    let unlisted = found.unlisted.iter().filter(|_| !declared.is_empty());
    problems.extend(unlisted.map(|problem| (problem.clone(), everywhere.clone())));
    let mut shared = found.read(ports, id, None, declared);
    let mut media = std::mem::take(&mut shared.media);
    let of_shared = shared.problems.iter().cloned();
    problems.extend(of_shared.map(|problem| (problem, everywhere.clone())));
    let mut missing: Vec<(SettingName, BTreeSet<EnvironmentName>)> = Vec::new();
    let mut too_large: Vec<(usize, BTreeSet<EnvironmentName>)> = Vec::new();
    let mut environments = Vec::new();
    for name in names {
        let mut own = found.read(ports, id, Some(name), declared);
        media.append(&mut own.media);
        let of_own = own.problems.iter().cloned();
        problems.extend(of_own.map(|problem| (problem, [name.clone()].into())));
        let all = declared.all().iter();
        let sources = all.map(|one| {
            let source = Source::of(one, &own.values, &shared.values, child);
            (one.name().clone(), source)
        });
        let sources = sources.collect();
        let values: FileValues = own.values.over(&shared.values).over(child);
        let settings = match Settings::new(declared, &values, site.base, site.library) {
            Ok(settings) => Some(Arc::new(settings)),
            Err(Unresolved::Missing(names)) => {
                let told = names
                    .into_iter()
                    .filter(|name| !hidden(name, [&own, &shared]));
                for setting in told {
                    note(&mut missing, setting, name);
                }
                None
            }
            Err(Unresolved::TooLarge(bytes)) => {
                note(&mut too_large, bytes, name);
                None
            }
        };
        environments.push(InEnvironment {
            name: name.clone(),
            sources,
            settings,
        });
    }
    let file = SettingsFiles::path(site, id, None);
    // In the order of the manifest.
    for one in declared.all() {
        let concerned = missing.iter().find(|(name, _)| name == one.name());
        let problem = concerned.map(|(name, of)| {
            let place = (*of != everywhere).then(|| within(of));
            let message = format!(
                "`{name}` needs a value, and has none{}",
                place.unwrap_or_default()
            );
            let lines = declared.to_set(std::slice::from_ref(name));
            let whole = format!("{}/{id}/settings.toml", domain::setting::SETTINGS_DIRECTORY);
            let help = if shared.there {
                // A second `[settings]` would make the file invalid.
                let below = lines.strip_prefix("[settings]\n").filter(|_| shared.table);
                let place = match below {
                    Some(lines) if !lines.trim_start().starts_with("[[") => " below `[settings]`",
                    _ => " at its end",
                };
                let lines = below.unwrap_or(&lines).trim_start();
                format!("add this to `{whole}`{place}, with your value:\n{lines}")
            } else {
                format!("write `{whole}`, with your value:\nschema = 1\n\n{lines}")
            };
            let problem = Problem::new(ProblemCode::MissingSetting, &file, message)
                .setting(name.as_str())
                .expected(expected(one))
                .help(Some(help));
            (problem, of.clone())
        });
        problems.extend(problem);
    }
    problems.extend(too_large.into_iter().map(|(bytes, of)| {
        let message = format!(
            "the values of `{id}` take {bytes} bytes{}, and may take {}",
            within(&of),
            Settings::MAX
        );
        let problem = Problem::new(ProblemCode::SettingsTooLarge, &file, message);
        let help = "make them shorter; what is long belongs in content or in a data file";
        (problem.help(Some(help.to_owned())), of)
    }));
    for one in &mut environments {
        if problems.iter().any(|(_, of)| of.contains(&one.name)) {
            one.settings = None;
        }
    }
    CheckedSettings {
        environments,
        problems,
        media,
    }
}

/// The words for the environments `of`.
fn within(of: &BTreeSet<EnvironmentName>) -> String {
    let names: Vec<_> = of.iter().map(|name| format!("`{name}`")).collect();
    format!(" in {}", names.join(", "))
}

/// Whether it is no news that `name` has no value, as something is wrong with one of `files`.
fn hidden(name: &SettingName, files: [&Given; 2]) -> bool {
    files
        .iter()
        .any(|file| file.unread || file.refused.contains(name.as_str()))
}

/// Adds `environment` to those of `what`.
fn note<T: PartialEq>(
    all: &mut Vec<(T, BTreeSet<EnvironmentName>)>,
    what: T,
    environment: &EnvironmentName,
) {
    match all.iter_mut().find(|(one, _)| *one == what) {
        Some((_, of)) => {
            of.insert(environment.clone());
        }
        None => all.push((what, [environment.clone()].into())),
    }
}

/// What the value of `one` is, for messages.
fn expected(one: &SettingDeclaration) -> String {
    match one.shape() {
        Shape::Single(single) if single.is_list() => {
            format!("an array of {}", single.setting_type().expected())
        }
        Shape::Single(single) => single.setting_type().expected().to_owned(),
        Shape::Group(_) => "an array of tables".to_owned(),
    }
}
