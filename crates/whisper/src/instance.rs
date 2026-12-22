//! Resolving the local instance settings a command uses: the settings file's location and the
//! overrides from options and environment variables (docs/guide/configuration.md).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use adapter_config::{Platform, default_settings_path};
use application::configuration::{Origin, Overrides, SettingsLocation};

use crate::cli::InstanceArgs;

/// The environment variable naming the settings file.
const SETTINGS: &str = "WHISPER_SETTINGS";

/// The settings file could not be located.
#[derive(Debug, thiserror::Error)]
#[error(
    "the default settings location is unknown because HOME (APPDATA on Windows) is not set; give \
     --settings or WHISPER_SETTINGS"
)]
pub struct NoSettingsLocation;

/// The environment variable `name`, unless it is unset or empty.
pub fn variable(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// The directory relative paths on the command line are resolved against.
pub fn current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
}

/// The settings file: `option`, else `WHISPER_SETTINGS`, else the platform's default, made
/// absolute against `base`.
///
/// # Errors
///
/// [`NoSettingsLocation`] when only the default could apply and it cannot be determined.
pub fn settings_location(
    option: Option<&Path>,
    base: &Path,
) -> Result<SettingsLocation, NoSettingsLocation> {
    option
        .map(|path| (path.to_path_buf(), Origin::Option))
        .or_else(|| variable(SETTINGS).map(|path| (PathBuf::from(path), Origin::Environment)))
        .or_else(|| {
            default_settings_path(Platform::current(), |name| std::env::var_os(name))
                .map(|path| (path, Origin::Default))
        })
        .map(|(path, origin)| SettingsLocation {
            path: base.join(path),
            origin,
        })
        .ok_or(NoSettingsLocation)
}

/// The overrides `args` and the environment give, resolved against `base`.
pub fn overrides(args: &InstanceArgs, base: PathBuf) -> Overrides {
    Overrides {
        base,
        site_directory: args
            .site_dir
            .clone()
            .or_else(|| variable("WHISPER_SITE_DIR").map(PathBuf::from)),
        repository: args.repository.clone().or_else(|| {
            variable("WHISPER_REPOSITORY").map(|value| value.to_string_lossy().into_owned())
        }),
        ..Overrides::default()
    }
}
