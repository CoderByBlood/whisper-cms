//! `whisper extension install`: puts a package in the working copy of a site.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use adapter_config::TomlFiles;
use adapter_git::GixRepositories;
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::configuration::load_settings;
use application::extensions::{
    CheckPorts, InstallError, InstallOutcome, Installation, Installed, install_package,
};
use application::repository::SiteRepositories;
use application::telemetry::Metrics;
use domain::media::Library;
use domain::setting::SETTINGS_DIRECTORY;
use serde_json::json;

use super::report::{
    Done, OnSite, Refusal, capabilities, events, extension_json, origin, plugin_events_of,
    refusals, routes, tell, title,
};
use super::{
    endpoints, package_folder, places, ports, resolved, services, settings, settings_of,
    site_configuration,
};
use crate::cli::{ExtensionInstallArgs, InstanceArgs};
use crate::component;
use crate::instance::{current_directory, overrides, settings_location};
use crate::library;
use crate::report::ExitStatus;
use crate::validate::{files_json, notices_json};

/// Installs the package.
pub fn run(args: &ExtensionInstallArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let folder = package_folder(&args.folder)?;
    let named = site_of(args.site.as_deref(), &args.instance, metrics)?;
    let no_site = |why: String| {
        Refusal::new(
            ExitStatus::NoInput,
            "no-site",
            format!("{}: {why}", named.display()),
        )
    };
    let site = resolved(&named).map_err(|error| Refusal::no_folder(&named, &error))?;
    let repository = GixRepositories::default()
        .open(&site)
        .map_err(|error| no_site(error.to_string()))?
        .ok_or_else(|| no_site("this is not the repository of a site".to_owned()))?;
    let installation = Installation {
        folder: &folder,
        site: &site,
        replace: args.replace,
    };
    let configuration = site_configuration(&site, metrics);
    let settings = site.join(SETTINGS_DIRECTORY);
    let modules = WasmModules::default();
    let ports = CheckPorts {
        settings: configuration
            .as_ref()
            .map(|configuration| settings_of(configuration, &settings, Library::NONE)),
        ..ports(&modules, metrics)
    };
    let installed = install_package(&ports, &CedarEngine, &repository, installation)
        .map_err(|error| refusal(&folder, error))?;
    tell_recovered(&installed);
    tell(args.format, &installed.notices);
    let origin = configuration.map(|one| one.base_address().origin());
    let path = installed
        .place
        .as_str()
        .split('/')
        .fold(site, |path, part| path.join(part))
        .display()
        .to_string();
    let (outcome, replaced) = match &installed.outcome {
        InstallOutcome::Installed => ("installed", None),
        InstallOutcome::Replaced { from } => ("replaced", from.as_ref().map(ToString::to_string)),
        InstallOutcome::Unchanged => ("unchanged", None),
    };
    let checked = installed.settings.as_ref();
    let by = OnSite {
        policy: Some(&installed.policy),
        origin: origin.as_deref(),
        settings: checked,
    };
    Ok(Done {
        text: text(&installed, &path, origin.as_deref()),
        outcome,
        fields: json!({
            "extension": extension_json(&installed.package, by),
            "path": path,
            "replaced_version": replaced,
            "recovered": installed.recovered,
            "notices": notices_json(&installed.notices),
            "endpoint_changes": installed.endpoints.iter().map(|(name, change)| json!({
                "name": name.as_str(),
                "change": change.as_str(),
            })).collect::<Vec<_>>(),
            "settings_problems": files_json(&settings::problems(checked)),
            "setting_changes": installed.setting_changes.iter().map(|(name, change)| json!({
                "name": name.as_str(),
                "change": change.as_str(),
            })).collect::<Vec<_>>(),
            "service_changes": installed.services.iter().map(|(host, change)| json!({
                "host": host.as_str(),
                "change": change.as_str(),
            })).collect::<Vec<_>>(),
        }),
    })
}

/// Says that what an earlier install left was put right, if it was.
pub fn tell_recovered(installed: &Installed) {
    if installed.recovered {
        let _ = io::stderr().write_all(
            b"warning: an earlier install had been interrupted; the extension that it had taken \
              away was put back first\n",
        );
    }
}

/// The top of the site repository's working copy that `site` names, or else the settings of `instance`.
pub fn site_of(
    site: Option<&Path>,
    instance: &InstanceArgs,
    metrics: &impl Metrics,
) -> Result<PathBuf, Refusal> {
    if let Some(site) = site {
        return Ok(site.to_path_buf());
    }
    let base = current_directory();
    let location = settings_location(instance.settings.as_deref(), &base)
        .map_err(|error| Refusal::new(ExitStatus::Usage, "no-settings", error.to_string()))?;
    load_settings(&TomlFiles, metrics, &location, &overrides(instance, base))
        .map(|settings| settings.site_directory().repository())
        .map_err(|invalid| Refusal::invalid_site("invalid-settings", invalid, "configuration"))
}

/// What is said of `error`, for the package at `folder`.
pub fn refusal(folder: &Path, error: InstallError) -> Refusal {
    let message = error.to_string();
    match error {
        InstallError::Check(error) => Refusal::of_check(folder, error),
        InstallError::Policy(invalid) => {
            Refusal::invalid_site("invalid-policy", invalid, "the policy of the site")
        }
        InstallError::AlreadyInstalled { .. } => {
            Refusal::new(ExitStatus::InvalidInput, "already-installed", message)
        }
        InstallError::ChildDoesNotFit { problems, .. } => Refusal::of_children(message, problems),
        InstallError::InsideSite => Refusal::new(ExitStatus::Usage, "inside-site", message),
        InstallError::Place(error) => Refusal::of_place(&error),
    }
}

/// The report for people on what was `installed` at `path`, on the site that is `at` an address.
fn text(installed: &Installed, path: &str, at: Option<&str>) -> String {
    let package = &installed.package;
    let manifest = package.manifest();
    let (id, version) = (manifest.id(), &manifest.version);
    let granted = services::granted(&installed.policy, manifest);
    let requests = match capabilities(package, Some(&installed.policy)) {
        none if none.is_empty() => none,
        some => format!("capabilities\n{some}"),
    } + &events(package)
        + &plugin_events_of(manifest)
        + &endpoints::lines_of(manifest, at)
        + &endpoints::changes(&installed.endpoints)
        + &services::lines_of(manifest, Some(&granted))
        + &services::changes(&installed.services)
        + &settings::lines_of(manifest, installed.settings.as_ref())
        + &settings::changes(&installed.setting_changes)
        + &settings::problems_text(installed.settings.as_ref())
        + &routes(package)
        + &places::lines_of(&manifest.templates)
        + &places::widgets_of([manifest])
        + &component::lines_of([manifest])
        + &library::lines_of(manifest)
        + &library::use_of(manifest)
        + &refusals(manifest);
    let what = match &installed.outcome {
        InstallOutcome::Unchanged => {
            return format!("{id} {version} is already installed; nothing was changed\n{requests}");
        }
        InstallOutcome::Installed => format!("installed {}", title(package)),
        InstallOutcome::Replaced { from } => {
            let from = from
                .as_ref()
                .map_or_else(|| "(damaged)".to_owned(), ToString::to_string);
            format!("replaced {id} {from} with {version}, {}", origin(package))
        }
    };
    format!(
        "{what}, signed by {}\n\
         in        {path}\n\
         It takes effect once it is committed and a server starts with that commit.\n\
         A signature says who made an extension, not that it is safe.\n\
         {requests}",
        package.signer()
    )
}
