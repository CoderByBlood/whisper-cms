//! The content of a commit that a server served before (specs/039-live-content-updates research R14).

use std::path::Path;

use domain::component::Components;
use domain::configuration::SiteConfiguration;
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::media::Library;
use domain::repository::CommitId;
use jiff::Timestamp;

use super::start::{StartError, StartPorts, load_settled};
use crate::components::site_components;
use crate::configuration::ConfigurationFiles;
use crate::content::{FrontMatter, SiteRules};
use crate::extensions::{CheckPorts, CommitPackages, ModuleReader};
use crate::index::{CommitContent, ContentIndex, IndexStore, RebuildError, index_commit};
use crate::live::Published;
use crate::markup::ContentMarkup;
use crate::media::{PictureReader, site_library};
use crate::policy::PolicyEngine;
use crate::repository::{SignatureVerifier, SiteRepository};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::visibility::Visitors;

/// The content of a commit, with the configuration that the commit has.
#[derive(Debug)]
pub struct FormerSite<I> {
    /// Its index.
    pub index: I,
    site: SiteConfiguration,
    components: Components,
    library: Library,
}

impl<I: ContentIndex> FormerSite<I> {
    /// What visitors saw at `moment`, whose bodies `markup` renders.
    pub fn published<'a, K>(&'a self, markup: &'a K, moment: Timestamp) -> Published<'a, I, K> {
        Published {
            visitors: Visitors::new(&self.index, moment),
            rules: SiteRules::of(&self.site)
                .with_components(&self.components)
                .with_library(&self.library),
            markup,
        }
    }
}

/// Builds the content of `commit`, which a server served before, into the store of `ports`, which must not be the one
/// that a server answers from. No code of an extension runs.
///
/// # Errors
///
/// [`StartError`], also when the commit is not there any more, or what it has is not valid for this version.
pub fn former_site<R, S, F, E, P, K, W, X, I, M, Y>(
    ports: &StartPorts<'_, R, S, F, E, P, K, W, X, I, M, Y>,
    repository: &impl SiteRepository,
    commit: &CommitId,
) -> Result<FormerSite<I::Index>, StartError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    P: FrontMatter,
    K: ContentMarkup + PictureReader,
    W: ModuleReader,
    I: IndexStore,
    M: Metrics,
    Y: TemplateEngine,
{
    load_settled(ports, repository, commit).and_then(|(site, _, policy)| {
        let packages = CommitPackages::new(repository, commit.clone());
        let check = CheckPorts {
            files: &packages,
            documents: ports.files,
            verifier: ports.verifier,
            modules: ports.modules,
            metrics: ports.metrics,
            templates: ports.templates,
            settings: None,
        };
        let (top, set) = (Path::new(EXTENSIONS_DIRECTORY), Some(&policy.set));
        let components = site_components(&check, top, set);
        let library = site_library(&check, top, set, &site);
        let rules = SiteRules::of(&site)
            .with_components(&components)
            .with_library(&library);
        let content = CommitContent::new(repository, commit.clone());
        let (files, formats, store) = (ports.files, ports.formats, ports.store);
        let failed = packages.failure().map(RebuildError::from);
        let built = failed.map_or_else(
            || index_commit(&content, files, formats, store, ports.metrics, rules, set),
            Err,
        );
        let index = built.and_then(|_| store.open().map_err(RebuildError::from));
        index.map_err(StartError::Index).map(|index| FormerSite {
            index,
            site,
            components,
            library,
        })
    })
}
