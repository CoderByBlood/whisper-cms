//! Installing a package in the working copy of a site (specs/020-extension-packages research R9,
//! R11).

use std::path::Path;

use domain::endpoint::{EndpointChange, EndpointName};
use domain::extension::{EXTENSIONS_DIRECTORY, ExtensionVersion, Manifest, PackagePath};
use domain::policy::{ExtensionId, PolicySet};
use domain::repository::RepositoryPath;
use domain::service::{ServiceChange, ServiceHost};
use domain::setting::{SettingChange, SettingName};

use super::check::prepare;
use super::contents::at;
use super::installed::unfit_children;
use super::matching::events_of_installed;
use super::{
    CheckError, CheckPorts, CheckedPackage, CheckedSettings, InstalledExtensions, ModuleReader,
    Notice, NoticeCode, Operation, PackageFiles, PackagePlace, PlaceError, RefusedPackage,
    check_installed, check_package,
};
use crate::configuration::{ConfigurationFiles, Invalid, Problem};
use crate::policy::{PolicyEngine, load_policy};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;
use crate::themes::Unfit;

/// What is to be installed, and where.
#[derive(Clone, Copy, Debug)]
pub struct Installation<'a> {
    /// The folder of the package, as an absolute path without links.
    pub folder: &'a Path,
    /// The top of the site repository's working copy, as an absolute path without links.
    pub site: &'a Path,
    /// Whether an installed package of the same name gives way.
    pub replace: bool,
}

/// What an install did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    /// There was none of that name.
    Installed,
    /// It took the place of another.
    Replaced {
        /// The version there was; `None` when what was there was not a valid package.
        from: Option<ExtensionVersion>,
    },
    /// The very same package was installed already, and nothing was written.
    Unchanged,
}

/// An installed package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// What was done.
    pub outcome: InstallOutcome,
    /// The package.
    pub package: CheckedPackage,
    /// Its folder in the site repository.
    pub place: RepositoryPath,
    /// Whether an earlier install that was interrupted was put right first.
    pub recovered: bool,
    /// The policy of the site, which says what the extension is granted.
    pub policy: PolicySet,
    /// What there is to say about events between it and the other installed plugins
    /// (specs/081-plugin-events FR-006), and of each endpoint that needs no proof any more.
    pub notices: Vec<Notice>,
    /// How its endpoints differ from those of the version that it took the place of.
    pub endpoints: Vec<(EndpointName, EndpointChange)>,
    /// How its services do.
    pub services: Vec<(ServiceHost, ServiceChange)>,
    /// How its settings do.
    pub setting_changes: Vec<(SettingName, SettingChange)>,
    /// The settings that the site gives it, with what is wrong with them, if the site's configuration is
    /// known. They keep nothing from being installed, as they can only be corrected with the package.
    pub settings: Option<CheckedSettings>,
}

/// Why nothing was installed. The working copy is as it was.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    /// The package was not accepted, or was changed while it was installed.
    #[error(transparent)]
    Check(CheckError),
    /// The site's policy is not valid, so it cannot say whom the site trusts.
    #[error("{}", .0.summary("the policy of the site"))]
    Policy(Invalid),
    /// Another version is installed, or something that is no valid package, and it was not to be
    /// replaced.
    #[error(
        "{id} {} is installed; to install {offered} in its place, add --replace",
        installed.as_ref().map_or_else(|| "in an unknown or damaged version".to_owned(), ToString::to_string)
    )]
    AlreadyInstalled {
        /// The extension.
        id: Box<ExtensionId>,
        /// The version there is; `None` when what is there is not a valid package.
        installed: Option<ExtensionVersion>,
        /// The version of the package.
        offered: ExtensionVersion,
    },
    /// The package is in the site's own folder of extensions.
    #[error("the folder is one of the site's own extensions; name a folder outside the site")]
    InsideSite,
    /// Child themes in the site do not fit the package, which would be their parent
    /// (specs/033-child-themes research R10).
    #[error(
        "{} would not work with {offered} any more: first install a version of the child that does, or delete it",
        .children.iter().map(|child| format!("`{child}`")).collect::<Vec<_>>().join(", ")
    )]
    ChildDoesNotFit {
        /// The names of the children.
        children: Vec<ExtensionId>,
        /// The name and the version of the package.
        offered: String,
        /// Every problem, each with the way out.
        problems: Invalid,
    },
    /// The package could not be placed.
    #[error(transparent)]
    Place(PlaceError),
}

/// Installs the package of `installation`: puts right what an interrupted install left, checks the
/// package by the policy in the working copy as [`check_package`] does, compares it with what is
/// installed, and places it. Nothing but `extensions/` is written, and nothing at all unless every
/// check passed. Nothing is committed, and nothing of the package is run.
///
/// # Errors
///
/// [`InstallError`].
pub fn install_package<F, D, V, W, M, E, L, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    engine: &E,
    working_copy: &L,
    installation: Installation<'_>,
) -> Result<Installed, InstallError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    E: PolicyEngine,
    L: PackagePlace,
    T: TemplateEngine,
{
    let Installation {
        folder,
        site,
        replace,
    } = installation;
    if folder.starts_with(site.join(EXTENSIONS_DIRECTORY)) {
        return Err(InstallError::InsideSite);
    }
    let policy = load_policy(ports.documents, engine, ports.metrics, site)
        .map_err(InstallError::Policy)?
        .set;
    let recovered = working_copy.recover().map_err(InstallError::Place)?;
    let package = check_package(ports, folder, None, Some(&policy), Operation::Install)
        .map_err(InstallError::Check)?;
    let place = package.manifest().place().clone();
    let mut endpoints = Vec::new();
    let mut services = Vec::new();
    let mut setting_changes = Vec::new();
    let outcome = match present(ports, &at(site, place.as_str()), &package, &policy) {
        Present::Nothing => InstallOutcome::Installed,
        Present::Same => InstallOutcome::Unchanged,
        Present::Other(installed) => {
            if let Some(before) = &installed {
                endpoints = package.manifest().endpoints.changes(&before.endpoints);
                services = package.manifest().services.changes(&before.services);
                setting_changes = package.manifest().settings.changes(&before.settings);
            }
            let installed = installed.map(|before| before.version);
            if !replace {
                return Err(InstallError::AlreadyInstalled {
                    id: Box::new(package.manifest().id().clone()),
                    installed,
                    offered: package.manifest().version.clone(),
                });
            }
            InstallOutcome::Replaced { from: installed }
        }
    };
    let top = site.join(EXTENSIONS_DIRECTORY);
    if outcome != InstallOutcome::Unchanged {
        let unfit = unfit_children(ports, &top, &policy, (folder, &package));
        let unfit = unfit.map_err(InstallError::Check)?;
        if !unfit.is_empty() {
            return Err(does_not_fit(unfit, package.manifest()));
        }
        let files = package.digests().into_iter().map(|(path, _)| {
            package
                .read(ports.files, folder, &path)
                .map(|bytes| (path, bytes))
        });
        let replace = outcome != InstallOutcome::Installed;
        working_copy
            .place(&place, files, replace)
            .map_err(not_placed)?;
    }
    let installed = check_installed(ports, &top, Some(&policy));
    let id = package.manifest().id();
    let known = ports.settings.is_some();
    let all = installed.loaded.iter().zip(&installed.settings);
    let own = all.filter(|(one, _)| known && one.manifest().id() == id);
    let settings = own.map(|(_, settings)| settings.clone()).next();
    let mut notices = events_of_installed(&installed, &top, &policy, package.manifest().id());
    let manifest = at(&at(site, place.as_str()), PackagePath::MANIFEST);
    let dropped = endpoints
        .iter()
        .filter(|(_, change)| *change == EndpointChange::Unproven);
    notices.extend(dropped.map(|(name, _)| Notice {
        code: NoticeCode::ProofDropped,
        file: manifest.clone(),
        message: format!(
            "anybody can now send messages to the endpoint `{name}` of `{}`, where the version \
             before needed a proof of who sent them",
            package.manifest().id()
        ),
        help: "ask its publisher why, before you commit this version".to_owned(),
    }));
    notices.extend(package.notices().iter().cloned());
    notices.extend(parent_needed(&installed, &package, &manifest));
    Ok(Installed {
        outcome,
        package,
        place,
        recovered,
        policy,
        notices,
        endpoints,
        services,
        setting_changes,
        settings,
    })
}

/// Why `offered` is not installed: the children in `unfit` would not work with it.
fn does_not_fit(unfit: Vec<Unfit>, offered: &Manifest) -> InstallError {
    let mut children = Vec::new();
    let mut told: Vec<Problem> = Vec::new();
    for Unfit { child, problems } in unfit {
        let way =
            format!("or first install a version of `{child}` that fits, or delete its folder");
        let files = problems.files.iter();
        told.extend(files.flat_map(|(_, all)| all.iter()).map(|problem| {
            let help = problem.help.iter().chain([&way]);
            let help: Vec<_> = help.map(String::as_str).collect();
            problem.clone().help(Some(help.join("; ")))
        }));
        children.push(child);
    }
    InstallError::ChildDoesNotFit {
        children,
        offered: format!("{} {}", offered.id(), offered.version),
        problems: Invalid::new(told),
    }
}

/// What there is to say of the child theme `package`, whose `manifest` is in the site, if its parent there, among
/// those that are `installed`, does not fit it or is missing.
fn parent_needed(
    installed: &InstalledExtensions,
    package: &CheckedPackage,
    manifest: &Path,
) -> Option<Notice> {
    let parent = package.manifest().parent.as_ref()?;
    let place = package.manifest().place();
    let refused = installed.refused.iter();
    let refused = refused.filter(|one| one.place == place.as_str());
    let why = refused.map(RefusedPackage::message).next()?;
    Some(Notice {
        code: NoticeCode::ParentNeeded,
        file: manifest.to_owned(),
        message: format!("the theme cannot be shown yet: {why}"),
        help: format!(
            "install a version of `{}` that fits, before you commit; `whisper validate` tells whether it does",
            parent.id
        ),
    })
}

/// Why a package was not installed that could not be placed: a file of it that has changed since the
/// check is a problem of the package.
fn not_placed(error: PlaceError) -> InstallError {
    match error {
        PlaceError::Source(error) => InstallError::Check(error),
        error => InstallError::Place(error),
    }
}

/// What is where a package belongs.
enum Present {
    Nothing,
    /// The very same package.
    Same,
    /// Another, with this manifest; `None` for something that is no valid package.
    Other(Option<Box<Manifest>>),
}

/// What is at `folder`, where `package` belongs. A version whose publisher's key has been withdrawn is a package.
fn present<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    folder: &Path,
    package: &CheckedPackage,
    policy: &PolicySet,
) -> Present
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    T: TemplateEngine,
{
    let id = package.manifest().id();
    let check = |policy| {
        prepare(ports, folder, Some(id), policy).and_then(|prepared| prepared.finish(ports.modules))
    };
    match check(Some(policy)).or_else(|_| check(None)) {
        Err(CheckError::NotFound) => Present::Nothing,
        Ok(installed) if installed.is_same_as(package) => Present::Same,
        found => Present::Other(found.ok().map(|found| Box::new(found.manifest().clone()))),
    }
}
