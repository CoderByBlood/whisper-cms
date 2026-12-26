//! `whisper extension validate`: checks a package before anyone installs it.

use adapter_config::{PackageFolder, TomlFiles};
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::extensions::{
    Operation, SettingsFiles, check_package, check_settings, requests_not_observed,
};
use application::policy::load_policy;
use application::telemetry::Metrics;
use domain::extension::PackagePath;
use domain::setting::SETTINGS_DIRECTORY;
use serde_json::json;

use super::report::{Done, OnSite, Refusal, description, extension_json, tell};
use super::{package_folder, ports, resolved, settings, settings_of, site_configuration};
use crate::cli::ExtensionValidateArgs;
use crate::validate::{files_json, notices_json};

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
    let package = check_package(
        &ports(&WasmModules::default(), metrics),
        &folder,
        None,
        policy.as_ref(),
        Operation::Validate,
    )
    .map_err(|error| Refusal::of_check(&folder, error))?;
    let file = args.folder.join(PackagePath::MANIFEST);
    let notice = requests_not_observed(package.manifest(), &file, policy.as_ref());
    let notices = package.notices().iter().cloned().chain(notice);
    let notices: Vec<_> = notices.collect();
    tell(args.format, &notices);
    let origin = configuration
        .as_ref()
        .map(|(one, _)| one.base_address().origin());
    let settings = configuration.map(|(one, site)| {
        let folder = site.join(SETTINGS_DIRECTORY);
        let of = settings_of(&one, &folder);
        let found = SettingsFiles::find(&PackageFolder, &of);
        check_settings(
            (&PackageFolder, &TomlFiles),
            package.manifest(),
            &found,
            &of,
        )
    });
    let by = OnSite {
        policy: policy.as_ref(),
        origin: origin.as_deref(),
        settings: settings.as_ref(),
    };
    Ok(Done {
        text: description(&package, by),
        outcome: "valid",
        fields: json!({
            "extension": extension_json(&package, by),
            "notices": notices_json(&notices),
            "settings_problems": files_json(&settings::problems(settings.as_ref())),
        }),
    })
}
