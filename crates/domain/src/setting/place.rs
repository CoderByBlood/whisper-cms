//! Where a site keeps the values of an extension.

use crate::configuration::EnvironmentName;
use crate::policy::ExtensionId;

/// The folder of the site repository that holds the settings of extensions.
pub const SETTINGS_DIRECTORY: &str = "settings";

/// The version of the format of settings files that this release reads.
pub const SETTINGS_FILE_SCHEMA: u32 = 1;

/// One settings file: that of an extension for every environment, or for one (research R2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SettingsPlace {
    /// Whose settings it has.
    pub extension: ExtensionId,
    /// The environment it is for; `None` for every one.
    pub environment: Option<EnvironmentName>,
}

impl SettingsPlace {
    /// The path from the top of the repository.
    ///
    /// ```
    /// use domain::configuration::EnvironmentName;
    /// use domain::policy::ExtensionId;
    /// use domain::setting::SettingsPlace;
    ///
    /// let place = SettingsPlace {
    ///     extension: ExtensionId::parse("acme/shop")?,
    ///     environment: Some(EnvironmentName::new("staging")?),
    /// };
    /// assert_eq!(place.path(), "settings/acme/shop/settings.staging.toml");
    /// assert_eq!(SettingsPlace::parse(&place.path()), Some(place));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn path(&self) -> String {
        let environment = self.environment.as_ref();
        let environment = environment.map(|name| format!(".{}", name.as_str()));
        format!(
            "{SETTINGS_DIRECTORY}/{}/settings{}.toml",
            self.extension,
            environment.unwrap_or_default()
        )
    }

    /// The settings file that `path`, from the top of the repository, is; `None` if it is none.
    #[must_use]
    pub fn parse(path: &str) -> Option<Self> {
        let below = path.strip_prefix(SETTINGS_DIRECTORY)?.strip_prefix('/')?;
        let (extension, file) = below.rsplit_once('/')?;
        let environment = file.strip_prefix("settings")?.strip_suffix(".toml")?;
        let environment = match environment.strip_prefix('.') {
            None if environment.is_empty() => None,
            None => return None,
            Some(name) => Some(EnvironmentName::new(name).ok()?),
        };
        ExtensionId::parse(extension).ok().map(|extension| Self {
            extension,
            environment,
        })
    }
}
