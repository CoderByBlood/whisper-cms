//! `whisper extension validate`: checks a package before anyone installs it.

use adapter_config::{PackageFolder, TomlFiles};
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::extensions::{
    Operation, SettingsFiles, check_package, check_settings, requests_not_observed,
};
use application::policy::load_policy;
use application::telemetry::Metrics;
use application::themes::Parts;
use domain::extension::PackagePath;
use domain::media::Library;
use domain::setting::{FileValues, SETTINGS_DIRECTORY};
use serde_json::json;

use super::report::{Done, OnSite, Refusal, description, extension_json, tell};
use super::{package_folder, ports, resolved, settings, settings_of, site_configuration};
use crate::children;
use crate::cli::{ExtensionValidateArgs, ParentArgs};
use crate::parent;
use crate::validate::{files_json, notices_json};

/// What was checked of a child theme whose parent was not found.
const CHECKED: &str = "the files, the signature, and the manifest of this package are good, but not whether it \
                       fits its parent, or its templates";

/// Checks the package, by the policy of the site if one is named.
pub fn run(args: &ExtensionValidateArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let folder = package_folder(&args.folder)?;
    let policy = args
        .site
        .as_ref()
        .map(|site| {
            let site = resolved(site).map_err(|error| Refusal::no_folder(site, &error))?;
            let policy =
                load_policy(&TomlFiles, &CedarEngine, metrics, &site).map_err(|invalid| {
                    Refusal::invalid_site("invalid-policy", invalid, "the policy of the site")
                })?;
            let configuration = site_configuration(&site, metrics);
            Ok((policy.set, configuration, site))
        })
        .transpose()?;
    let (policy, configuration) = policy.map_or((None, None), |(policy, configuration, site)| {
        (Some(policy), configuration.map(|one| (one, site)))
    });
    let checked = check_package(
        &ports(&WasmModules::default(), metrics),
        &folder,
        None,
        policy.as_ref(),
        Operation::Validate,
    );
    let checked = checked.and_then(|package| {
        let parent = package.manifest().parent.clone();
        let parts = parent.map(|parent| {
            let parts = Parts::read(&PackageFolder, &TomlFiles, &folder, &package);
            parts.map(|parts| (parent, parts))
        });
        parts.transpose().map(|parts| (package, parts))
    });
    let (package, parts) = checked.map_err(|error| Refusal::of_check(&folder, error))?;
    let child = parts.map(|(named, parts)| {
        let place = ParentArgs {
            parent: args.parent.clone(),
            site: args.site.clone(),
        };
        let found = parent::find(&named.id, &place, metrics);
        let found = found.map_err(|refusal| refusal.after(CHECKED))?;
        parent::joined(&parts, &found.parts).map(|theme| (found, theme))
    });
    let child = child.transpose()?;
    let file = args.folder.join(PackagePath::MANIFEST);
    let notice = requests_not_observed(package.manifest(), &file, policy.as_ref());
    let notices = package.notices().iter().cloned().chain(notice);
    let notices = notices.chain(child.iter().flat_map(|(_, theme)| theme.notices.clone()));
    let notices: Vec<_> = notices.collect();
    tell(args.format, &notices);
    let origin = configuration
        .as_ref()
        .map(|(one, _)| one.base_address().origin());
    let settings = configuration.map(|(one, site)| {
        let folder = site.join(SETTINGS_DIRECTORY);
        let of = settings_of(&one, &folder, Library::NONE);
        let found = SettingsFiles::find(&PackageFolder, &of);
        check_settings(
            (&PackageFolder, &TomlFiles),
            package.manifest(),
            &found,
            &of,
            &FileValues::default(),
        )
    });
    let by = OnSite {
        policy: policy.as_ref(),
        origin: origin.as_deref(),
        settings: settings.as_ref(),
    };
    let mut text = description(&package, by);
    if let Some((found, theme)) = &child {
        text.push_str(&children::lines(theme));
        text.push_str(&found.line());
    }
    let child = child.as_ref().map(|(found, theme)| (found, theme));
    Ok(Done {
        text,
        outcome: "valid",
        fields: json!({
            "extension": extension_json(&package, by),
            "notices": notices_json(&notices),
            "settings_problems": files_json(&settings::problems(settings.as_ref())),
        }),
    }
    .with(parent::fields(child)))
}
