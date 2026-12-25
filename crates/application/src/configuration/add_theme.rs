//! Putting the theme that comes with WhisperCMS in a site, all or nothing
//! (specs/032-default-theme research R12, R13; FR-032 to FR-034).

use std::path::{Path, PathBuf};

use domain::configuration::SITE_CONFIGURATION_FILE;
use domain::extension::{EXTENSIONS_DIRECTORY, ExtensionVersion};
use domain::policy::{ExtensionId, IdentityName, PolicySet, Publisher};

use super::load::read_problems;
use super::{
    ConfigurationFiles, Invalid, Links, NotAdded, ThemeSettingFile, WriteError, validate_site,
};
use crate::extensions::{
    CheckError, CheckPorts, CheckedPackage, InstallError, Installation, Installed, ModuleReader,
    Operation, PackageFiles, PackagePlace, check_package, install_package,
};
use crate::policy::{POLICY_DIRECTORY, PolicyEngine, load_policy};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;

/// A theme to be put in a site, with what the site must say of it.
#[derive(Clone, Copy, Debug)]
pub struct NewTheme<'a> {
    /// The folder of its package.
    pub folder: &'a Path,
    /// Its id.
    pub id: &'a ExtensionId,
    /// Its publisher, with the key that signed the package.
    pub publisher: &'a Publisher,
    /// The text of the policy file that trusts the publisher.
    pub trust: &'a str,
    /// The text of the policy file with what the theme is granted.
    pub grants: &'a str,
}

/// What was done with a part of the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// It was not there, and is now.
    Added,
    /// It took the place of this version.
    Replaced(ExtensionVersion),
    /// It was there already.
    Unchanged,
    /// The site names this other theme, which stays.
    Left(ExtensionId),
}

impl Change {
    /// The word for it in a report.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Replaced(_) => "replaced",
            Self::Unchanged => "unchanged",
            Self::Left(_) => "left",
        }
    }

    /// What was there before: the version that gave way, or the theme that stays.
    #[must_use]
    pub fn before(&self) -> Option<String> {
        match self {
            Self::Replaced(version) => Some(version.to_string()),
            Self::Left(theme) => Some(theme.to_string()),
            Self::Added | Self::Unchanged => None,
        }
    }
}

/// What was done with each part of a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeAdded {
    /// The package.
    pub package: Change,
    /// The trust in its publisher.
    pub publisher: Change,
    /// What it is granted.
    pub grants: Change,
    /// The setting that names the theme.
    pub theme: Change,
    /// The policy files that trust the publisher and have the grants, whether they were written or not.
    pub files: [PathBuf; 2],
    /// The package in the site.
    pub installed: Installed,
}

impl ThemeAdded {
    /// The word for all of it: `replaced` for another version of the package, `unchanged` when nothing was
    /// written, and else `added`.
    #[must_use]
    pub fn outcome(&self) -> &'static str {
        let parts = [&self.package, &self.publisher, &self.grants, &self.theme];
        let same = |part: &&Change| matches!(part, Change::Unchanged | Change::Left(_));
        match &self.package {
            Change::Replaced(_) => self.package.name(),
            _ if parts.iter().all(same) => Change::Unchanged.name(),
            _ => Change::Added.name(),
        }
    }

    /// What was done with the package, for a person.
    #[must_use]
    pub fn headline(&self) -> String {
        let manifest = self.installed.package.manifest();
        let (id, version) = (manifest.id(), &manifest.version);
        match &self.package {
            Change::Replaced(before) => format!("replaced {id} {before} with {version}"),
            _ => format!("added the theme {id} {version}"),
        }
    }
}

/// Why nothing was done. The site is as it was.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddThemeError {
    /// There is no working copy of a site.
    #[error("{0}")]
    NoSite(String),
    /// The site configuration is not valid.
    #[error("{}", .0.summary("the site configuration"))]
    Site(Invalid),
    /// The policy of the site is not valid.
    #[error("{}", .0.summary("the policy of the site"))]
    Policy(Invalid),
    /// The site trusts the publisher with other keys only.
    #[error(
        "the site trusts `{0}` with another key than the one that signed this theme; put the key into the \
         policy yourself if you trust it"
    )]
    PublisherDiffers(IdentityName),
    /// What is installed is not what its publisher signed.
    #[error(
        "the files of `{0}` in this site were changed, and are left alone; keep your changes as a theme \
         of your own, and delete the folder to have the original again"
    )]
    Changed(Box<ExtensionId>),
    /// A newer version is installed.
    #[error("{id} {installed} is installed, which is newer than {offered}; use a newer `whisper`")]
    Newer {
        /// The theme.
        id: Box<ExtensionId>,
        /// The version there is.
        installed: ExtensionVersion,
        /// The version that comes with this `whisper`.
        offered: ExtensionVersion,
    },
    /// The setting could not be added.
    #[error(
        "site.toml cannot be changed, because {0}; write `theme = \"{1}\"` into the table `[site]` yourself"
    )]
    Setting(NotAdded, Box<ExtensionId>),
    /// The package was not accepted.
    #[error(transparent)]
    Package(CheckError),
    /// A file could not be written.
    #[error(transparent)]
    Write(WriteError),
    /// The package was not installed.
    #[error(transparent)]
    Install(InstallError),
}

impl AddThemeError {
    /// The word for it in a report.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::NoSite(_) => "no-site",
            Self::Site(_) => "invalid-configuration",
            Self::Policy(_) => "invalid-policy",
            Self::PublisherDiffers(_) => "publisher-differs",
            Self::Changed(_) => "package-changed",
            Self::Newer { .. } => "package-newer",
            Self::Write(_) => "unwritable",
            Self::Setting(..) | Self::Package(_) | Self::Install(_) => "not-added",
        }
    }
}

/// What undoes a change to a file.
enum Undo {
    Remove(PathBuf),
    Restore(PathBuf, String),
}

/// Puts `theme` in the working copy at `site`: trusts its publisher, grants it what it needs, names it in
/// `site.toml`, and installs its package. Writes only what is missing, or an older version of the package;
/// another theme that the site names stays. If a step fails, every file has the text that it had.
///
/// # Errors
///
/// [`AddThemeError`].
pub fn add_theme<F, D, V, W, M, T, E, L, S>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    engine: &E,
    working_copy: &L,
    setting: &S,
    site: &Path,
    theme: &NewTheme<'_>,
) -> Result<ThemeAdded, AddThemeError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
    E: PolicyEngine,
    L: PackagePlace,
    S: ThemeSettingFile,
{
    let policy = load_policy(ports.documents, engine, ports.metrics, site)
        .map_err(AddThemeError::Policy)?
        .set;
    let publisher = trusted(&policy, theme.publisher)?;
    let package = compared(ports, site, theme, &policy)?;
    let named = Path::new(SITE_CONFIGURATION_FILE);
    let (setting, texts) = named_in(ports.documents, setting, &site.join(named), theme.id)?;
    let of = theme.id.publisher();
    let directory = site.join(POLICY_DIRECTORY);
    let files = ["publisher", "grants"].map(|kind| directory.join(format!("{of}-{kind}.toml")));
    let grants = match policy.grants_for(theme.id) {
        Some(_) => Change::Unchanged,
        None => Change::Added,
    };
    let policies = [(&publisher, theme.trust), (&grants, theme.grants)];
    let new = files.iter().zip(policies);
    let new = new.filter(|(_, (change, _))| **change == Change::Added);
    let new: Vec<_> = new
        .map(|(path, (_, text))| (path.as_path(), text))
        .collect();
    let mut done = Vec::new();
    let installed = write(ports.documents, &new, texts, &mut done)
        .map_err(AddThemeError::Write)
        .and_then(|()| {
            let installation = Installation {
                folder: theme.folder,
                site,
                replace: true,
            };
            install_package(ports, engine, working_copy, installation)
                .map_err(AddThemeError::Install)
        });
    if installed.is_err() {
        undo(ports.documents, done);
    }
    installed.map(|installed| ThemeAdded {
        package,
        publisher,
        grants,
        theme: setting,
        files,
        installed,
    })
}

/// Whether `policy` trusts `publisher` already.
fn trusted(policy: &PolicySet, publisher: &Publisher) -> Result<Change, AddThemeError> {
    let known = policy.publisher(publisher.name());
    match known {
        None => Ok(Change::Added),
        Some(known)
            if publisher
                .keys()
                .iter()
                .all(|key| known.keys().contains(key)) =>
        {
            Ok(Change::Unchanged)
        }
        Some(known) => Err(AddThemeError::PublisherDiffers(known.name().clone())),
    }
}

/// What installing the package of `theme` will do, compared with what is installed in `site`.
fn compared<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    site: &Path,
    theme: &NewTheme<'_>,
    policy: &PolicySet,
) -> Result<Change, AddThemeError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
{
    let ours = match policy.publisher(theme.publisher.name()) {
        Some(_) => None,
        None => Some(theme.publisher.clone()),
    };
    let publishers = policy.publishers().cloned().chain(ours).collect();
    // A key that another publisher has too is a problem of the policy, which is found once it is written.
    let trusting = policy.clone().with_publishers(publishers).ok();
    let check = |folder: &Path| -> Result<CheckedPackage, CheckError> {
        let of = Some(theme.id);
        check_package(ports, folder, of, trusting.as_ref(), Operation::Install)
    };
    let offered = check(theme.folder).map_err(AddThemeError::Package)?;
    let folder = site.join(EXTENSIONS_DIRECTORY);
    let folder = folder.join(theme.id.publisher().as_str());
    let installed = match check(&folder.join(theme.id.name().as_str())) {
        Ok(installed) => installed,
        Err(CheckError::NotFound) => return Ok(Change::Added),
        Err(_) => return Err(AddThemeError::Changed(Box::new(theme.id.clone()))),
    };
    let (before, now) = (&installed.manifest().version, &offered.manifest().version);
    if installed.is_same_as(&offered) {
        Ok(Change::Unchanged)
    } else if before > now {
        Err(AddThemeError::Newer {
            id: Box::new(theme.id.clone()),
            installed: before.clone(),
            offered: now.clone(),
        })
    } else {
        Ok(Change::Replaced(before.clone()))
    }
}

/// The text of a file before, and after.
type Texts = (PathBuf, String, String);

/// What becomes of the setting `theme` of the site configuration at `path`, and its texts if they differ.
fn named_in(
    documents: &impl ConfigurationFiles,
    setting: &impl ThemeSettingFile,
    path: &Path,
    id: &ExtensionId,
) -> Result<(Change, Option<Texts>), AddThemeError> {
    let read = documents.read_text(path, Links::Refused).and_then(|text| {
        let file = documents.parse(path, text.as_bytes());
        file.map(|file| (text, file))
    });
    let (text, file) = read
        .map_err(|error| Invalid::new(read_problems(path, error)))
        .map_err(AddThemeError::Site)?;
    let site = validate_site(&file).map_err(AddThemeError::Site)?;
    match site.theme() {
        Some(named) if named == id => Ok((Change::Unchanged, None)),
        Some(named) => Ok((Change::Left(named.clone()), None)),
        None => setting
            .with_theme(&text, id)
            .map(|new| (Change::Added, Some((path.to_path_buf(), text, new))))
            .map_err(|error| AddThemeError::Setting(error, Box::new(id.clone()))),
    }
}

/// Writes the files of `new`, and then the changed one of `texts`. What was written is added to `done`.
fn write(
    documents: &impl ConfigurationFiles,
    new: &[(&Path, &str)],
    texts: Option<Texts>,
    done: &mut Vec<Undo>,
) -> Result<(), WriteError> {
    for (path, text) in new {
        documents.write_text(path, text)?;
        done.push(Undo::Remove(path.to_path_buf()));
    }
    if let Some((path, before, after)) = texts {
        documents.replace_text(&path, &after)?;
        done.push(Undo::Restore(path, before));
    }
    Ok(())
}

/// Undoes what was `done`. The error before is the one that is reported; one of these cannot be reported
/// better.
fn undo(documents: &impl ConfigurationFiles, done: Vec<Undo>) {
    for change in done {
        let _ = match change {
            Undo::Remove(path) => documents.remove_file(&path),
            Undo::Restore(path, text) => documents.replace_text(&path, &text),
        };
    }
}
