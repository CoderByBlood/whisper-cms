//! The components that a site has.

use std::collections::BTreeSet;
use std::path::Path;

use domain::component::Components;
use domain::extension::{PackageLimits, PackagePath};
use domain::policy::PolicySet;

use crate::configuration::ConfigurationFiles;
use crate::extensions::{
    CheckPorts, CheckedPackage, ModuleReader, PackageFiles, check_installed, parse_manifest,
};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;

/// The components of the sound and trusted plugins among the packages below `top`, the site's folder
/// `extensions`, with `publishers` as the policy: the same as those of a server, which has checked every package
/// when it loads them. If no manifest there has components, no other file is read.
#[must_use]
pub fn site_components<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    top: &Path,
    publishers: Option<&PolicySet>,
) -> Components
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
{
    if some_has_components(ports.files, ports.documents, top) {
        components_of(&check_installed(ports, top, publishers).loaded)
    } else {
        Components::default()
    }
}

/// The components of the `packages` that passed their check.
#[must_use]
pub fn components_of(packages: &[CheckedPackage]) -> Components {
    let manifests = packages.iter().map(CheckedPackage::manifest);
    Components::new(manifests.map(|one| (one.id().clone(), one.components.clone())))
}

/// Whether the manifest of any package below `top` has components, sound or not.
fn some_has_components(
    files: &impl PackageFiles,
    documents: &impl ConfigurationFiles,
    top: &Path,
) -> bool {
    let entries = files.entries(top, PackageLimits::INSTALLED);
    let entries = entries.map_or_default(|entries| entries.found);
    let folders = entries.iter().filter_map(|entry| {
        let mut parts = entry.path.components();
        let folder = parts.next().zip(parts.next());
        folder.zip(parts.next()).map(|(folder, _)| folder)
    });
    let folders: BTreeSet<_> = folders.collect();
    folders.into_iter().any(|(publisher, name)| {
        let path = top.join(publisher).join(name).join(PackagePath::MANIFEST);
        let bytes = files.read(&path, PackageLimits::MANIFEST);
        let manifest = bytes.map(|bytes| parse_manifest(documents, &path, &bytes));
        manifest.is_ok_and(|manifest| manifest.is_ok_and(|one| !one.components.is_empty()))
    })
}
