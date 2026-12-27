//! The sources of media of a site, by its installed plugins and its policy (specs/037-media-references research R8).

use std::collections::BTreeMap;
use std::path::Path;

use domain::extension::PackageLimits;
use domain::media::{Library, MediaHosts, MediaPlugin};
use domain::policy::{ExtensionId, PolicySet};

use crate::configuration::{ConfigurationFiles, ReadError};
use crate::extensions::{CheckPorts, ModuleReader, Operation, PackageFiles, check_package};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use domain::configuration::SiteConfiguration;

/// The sources that `site` names, each with what it can do by the packages below `top`, the site's folder
/// `extensions`, and the `policy`; without one, none is granted. Of the packages, only those that a source names are
/// read, each checked completely, and nothing is read if the site names no source. That a plugin is in quarantine, or
/// that its code may not run, changes nothing: no code is behind an address.
#[must_use]
pub fn site_library<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    top: &Path,
    policy: Option<&PolicySet>,
    site: &SiteConfiguration,
) -> Library
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
{
    let mut plugins: BTreeMap<ExtensionId, MediaPlugin> = BTreeMap::new();
    for (_, source) in site.library().iter() {
        let id = &source.plugin;
        if plugins.contains_key(id) {
            continue;
        }
        let folder = top.join(id.publisher().as_str()).join(id.name().as_str());
        if ports.files.entries(&folder, PackageLimits::INSTALLED).err() == Some(ReadError::NotFound)
        {
            continue;
        }
        let checked = check_package(ports, &folder, Some(id), policy, Operation::Load);
        let plugin = checked.map_or(MediaPlugin::Refused, |package| {
            let grants = policy.and_then(|policy| policy.grants_for(id));
            let hosts = grants.map_or_else(MediaHosts::default, |one| one.media().clone());
            MediaPlugin::Sound(package.manifest().media.clone().map(Box::new), hosts)
        });
        plugins.insert(id.clone(), plugin);
    }
    Library::new(site.library(), &plugins)
}
