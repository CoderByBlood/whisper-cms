//! `whisper extension validate`: checks a package before anyone installs it.

use adapter_config::TomlFiles;
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::extensions::{Operation, check_package, requests_not_observed};
use application::policy::load_policy;
use application::telemetry::Metrics;
use domain::extension::PackagePath;
use serde_json::json;

use super::report::{Done, Refusal, description, extension_json, tell};
use super::{package_folder, ports, resolved, site_origin};
use crate::cli::ExtensionValidateArgs;
use crate::validate::notices_json;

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
            Ok((policy.set, site_origin(&site, metrics)))
        })
        .transpose()?;
    let (policy, origin) = policy.map_or((None, None), |(policy, origin)| (Some(policy), origin));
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
    let notices: Vec<_> = notice.into_iter().collect();
    tell(args.format, &notices);
    let by = (policy.as_ref(), origin.as_deref());
    Ok(Done {
        text: description(&package, by),
        outcome: "valid",
        fields: json!({
            "extension": extension_json(&package, by),
            "notices": notices_json(&notices),
        }),
    })
}
