//! Creating a new site, all or nothing (research R9; FR-020 to FR-024).

use std::path::{Path, PathBuf};

use domain::configuration::{
    InstanceSettings, RepositorySource, SITE_CONFIGURATION_FILE, SiteConfiguration, SiteDirectory,
    SiteTitle,
};

use super::{
    AddThemeError, ConfigurationFiles, InitializeError, Prepared, RepositoryInitializer,
    ThemeAdded, WriteError, WriteErrorKind,
};
use crate::policy::{
    IDENTITIES_FILE, Identities, POLICY_DIRECTORY, ROLES_FILE, SIGNERS_FILE, default_roles,
    default_signers,
};

/// What `whisper init` creates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSite {
    /// The site directory: missing, or empty.
    pub directory: SiteDirectory,
    /// The starter site configuration.
    pub site: SiteConfiguration,
    /// Where to write the local instance settings; nothing may exist there yet.
    pub settings_path: PathBuf,
    /// Where the repository comes from, if not the new working copy itself.
    pub repository: Option<RepositorySource>,
    /// The identities of the starter policy, such as [`Identities::starter`]; the roles are
    /// [`default_roles`] and the signer rules [`default_signers`].
    pub identities: Identities,
}

/// What `whisper init` created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedSite {
    /// The site directory.
    pub site_directory: SiteDirectory,
    /// The new repository's work tree.
    pub repository: PathBuf,
    /// The starter site configuration file.
    pub site_configuration: PathBuf,
    /// The policy directory, holding the starter roles, identities, and signer rules.
    pub policy: PathBuf,
    /// The local instance settings file.
    pub settings: PathBuf,
    /// What was done to have a theme in it, if it is to have one.
    pub theme: Option<ThemeAdded>,
    /// Whether the site directory was created, rather than found empty.
    pub created_directory: bool,
}

/// Why a site could not be created. Everything created before the failure has been removed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InitError {
    /// The directory exists and is not empty.
    #[error("`{}` already exists and is not empty; choose a new or empty directory", path.display())]
    NotEmpty {
        /// The directory.
        path: PathBuf,
    },
    /// A settings file already exists where the new one would go.
    #[error(
        "a settings file already exists at `{}`; name another with --settings or WHISPER_SETTINGS",
        path.display()
    )]
    SettingsExist {
        /// The existing file.
        path: PathBuf,
    },
    /// A file or directory could not be written.
    #[error("the site could not be created")]
    Write(#[source] WriteError),
    /// The repository could not be created.
    #[error("the site could not be created")]
    Repository(#[source] InitializeError),
    /// The theme could not be put in it.
    #[error("the site could not be created")]
    Theme(#[source] AddThemeError),
}

/// Creates the site `request` describes, in this order: check that no settings file exists;
/// prepare the site directory; create `repository/` in it; create the repository; write
/// `site.toml`; write `policy/roles.toml` with the default roles, `policy/identities.toml`, and
/// `policy/signers.toml` with the default signer rules; put a theme in the repository, which `theme` does,
/// if there is to be one; write the settings file. If a step fails, everything created so far is removed.
///
/// # Errors
///
/// [`InitError`] for the first step that failed.
pub fn init(
    files: &impl ConfigurationFiles,
    repositories: &impl RepositoryInitializer,
    request: &NewSite,
    theme: impl FnOnce(&Path) -> Result<Option<ThemeAdded>, AddThemeError>,
) -> Result<CreatedSite, InitError> {
    if files.exists(&request.settings_path) {
        return Err(InitError::SettingsExist {
            path: request.settings_path.clone(),
        });
    }
    let directory = request.directory.path();
    let prepared = files.prepare_directory(directory).map_err(prepare_error)?;
    let repository = request.directory.repository();
    let site_configuration = repository.join(SITE_CONFIGURATION_FILE);
    let policy = repository.join(POLICY_DIRECTORY);
    let settings = InstanceSettings::new(request.directory.clone(), request.repository.clone());
    let created = files
        .create_directory(&repository)
        .map_err(InitError::Write)
        .and_then(|()| {
            repositories
                .initialize(&repository)
                .map_err(InitError::Repository)
        })
        .and_then(|()| {
            files
                .write_site_configuration(&site_configuration, &request.site)
                .map_err(InitError::Write)
        })
        .and_then(|()| {
            files
                .write_roles(&policy.join(ROLES_FILE), &default_roles())
                .map_err(InitError::Write)
        })
        .and_then(|()| {
            files
                .write_identities(&policy.join(IDENTITIES_FILE), &request.identities)
                .map_err(InitError::Write)
        })
        .and_then(|()| {
            files
                .write_signers(&policy.join(SIGNERS_FILE), &default_signers())
                .map_err(InitError::Write)
        })
        .and_then(|()| theme(&repository).map_err(InitError::Theme))
        .and_then(|theme| {
            files
                .write_settings(&request.settings_path, &settings)
                .map_err(InitError::Write)
                .map(|()| theme)
        });
    match created {
        Ok(theme) => Ok(CreatedSite {
            site_directory: request.directory.clone(),
            repository,
            site_configuration,
            policy,
            settings: request.settings_path.clone(),
            theme,
            created_directory: prepared == Prepared::Created,
        }),
        Err(error) => {
            // The first error is the one reported; a failed clean-up cannot be reported better.
            let _ = files.remove_directory(rollback_target(prepared, directory, &repository));
            Err(error)
        }
    }
}

/// The title of a new site whose directory is named `directory_name`: the name without control
/// characters and surrounding whitespace, cut to [`SiteTitle::MAX`] characters, or `My site` when
/// nothing is left.
#[must_use]
pub fn starter_title(directory_name: &str) -> SiteTitle {
    let cleaned: String = directory_name.chars().filter(|c| !c.is_control()).collect();
    let cut: String = cleaned.trim().chars().take(SiteTitle::MAX).collect();
    SiteTitle::new(cut.trim()).unwrap_or_default()
}

/// What to remove after a failure: the site directory if it was created, else what was created in
/// it.
fn rollback_target<'a>(prepared: Prepared, directory: &'a Path, repository: &'a Path) -> &'a Path {
    match prepared {
        Prepared::Created => directory,
        Prepared::ExistedEmpty => repository,
    }
}

/// The [`InitError`] for a directory that could not be prepared.
fn prepare_error(error: WriteError) -> InitError {
    match error.kind {
        WriteErrorKind::NotEmpty => InitError::NotEmpty { path: error.path },
        _ => InitError::Write(error),
    }
}
