//! `whisper secret`: store, list, and remove the instance's secrets, and replace their protection
//! key (specs/006-secrets-store/contracts/whisper-cli.md). No command takes a value as an
//! argument, and none prints one.

use std::fmt::Write as _;
use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;

use adapter_config::{Platform, TomlFiles, standard_keys_folder};
use adapter_git::GixRepositories;
use adapter_secrets::{
    AnyKeySource, EnvironmentKey, FileKey, FileSecretsStore, KEY_VARIABLE, StandardKeys,
    write_new_key,
};
use application::configuration::{load_settings, load_site};
use application::repository::SiteRepositories;
use application::secrets::{
    KeySource, NewSecret, SecretsError, SiteEnvironments, list_secrets, rekey, remove_secret,
    set_secret, site_environment,
};
use application::telemetry::Metrics;
use domain::configuration::{EnvironmentName, InstanceSettings, InvalidValue, KeySourceSettings};
use domain::secrets::{SecretName, SecretRecord, SecretValue};
use zeroize::Zeroizing;

use crate::cli::{
    InstanceArgs, ListArgs, NewKeyArgs, RekeyArgs, ReportFormat, SecretArgs, SecretCommand,
};
use crate::instance::{current_directory, overrides, settings_location, variable};
use crate::report::ExitStatus;
use crate::validate::report_invalid;

/// Why a `secret` command failed.
#[derive(Debug, thiserror::Error)]
enum Refused {
    /// The secrets operation failed.
    #[error(transparent)]
    Secrets(#[from] SecretsError),
    /// The secret's name is not a valid name.
    #[error("`{name}` is not a valid secret name")]
    Name {
        name: String,
        #[source]
        source: InvalidValue,
    },
    /// The value is empty or too long. The value itself is never shown.
    #[error("the value was refused")]
    Value {
        #[source]
        source: InvalidValue,
    },
    /// The value could not be read.
    #[error("the value could not be read from standard input")]
    Unreadable {
        #[source]
        source: io::Error,
    },
    /// The site has several environments and none was chosen.
    #[error("the site has several environments ({defined}); choose one with --environment")]
    ChooseEnvironment { defined: String },
    /// The site directory holds no repository yet, so no environment is known (FR-016b).
    #[error(
        "the site directory holds no repository yet, so its environments are not known; name \
         the environment with --environment"
    )]
    EnvironmentRequired,
    /// The new key file could not be written.
    #[error(transparent)]
    NewKey(#[from] adapter_secrets::NewKeyError),
}

impl Refused {
    /// The exit status for this failure (data-model.md `SecretsError`).
    const fn status(&self) -> ExitStatus {
        match self {
            Self::Secrets(error) => secrets_status(error),
            Self::Unreadable { .. } => ExitStatus::Failure,
            Self::NewKey(_) => ExitStatus::CannotCreate,
            Self::Name { .. }
            | Self::Value { .. }
            | Self::ChooseEnvironment { .. }
            | Self::EnvironmentRequired => ExitStatus::Usage,
        }
    }
}

/// The instance a command works on: its store, its key source, and its site's environments,
/// `None` until the site directory holds a repository.
struct Site {
    directory: PathBuf,
    store: FileSecretsStore,
    keys: AnyKeySource,
    environments: Option<Vec<EnvironmentName>>,
}

impl Site {
    /// The environments a secret may be stored for.
    fn environments(&self) -> SiteEnvironments<'_> {
        self.environments
            .as_deref()
            .map_or(SiteEnvironments::Unknown, SiteEnvironments::Defined)
    }
}

/// Runs a `secret` command and writes its result.
pub fn run(command: &SecretCommand, metrics: &impl Metrics) -> ExitStatus {
    match command {
        SecretCommand::Set(args) => open(&args.instance, metrics)
            .map_or_else(|status| status, |site| set(&site, args, metrics)),
        SecretCommand::List(args) => open(&args.instance, metrics)
            .map_or_else(|status| status, |site| list(&site, args, metrics)),
        SecretCommand::Remove(args) => open(&args.instance, metrics)
            .map_or_else(|status| status, |site| remove(&site, args, metrics)),
        SecretCommand::Rekey(args) => open(&args.instance, metrics)
            .map_or_else(|status| status, |site| replace_key(&site, args, metrics)),
        SecretCommand::NewKey(args) => new_key(args),
    }
}

/// Loads the settings of the instance `instance` names, and its site configuration when its site
/// directory holds a repository, and opens its secrets store and key source. Reports a failure
/// and returns its status.
fn open(instance: &InstanceArgs, metrics: &impl Metrics) -> Result<Site, ExitStatus> {
    let base = current_directory();
    let location = settings_location(instance.settings.as_deref(), &base)
        .map_err(|error| crate::fail(&error, ExitStatus::Usage))?;
    let invalid = |invalid| {
        report_invalid(&invalid, "configuration");
        ExitStatus::InvalidConfiguration
    };
    let settings = load_settings(&TomlFiles, metrics, &location, &overrides(instance, base))
        .map_err(invalid)?;
    let repository = settings.site_directory().repository();
    let environments = if matches!(GixRepositories::default().open(&repository), Ok(None)) {
        None
    } else {
        let (site, _) = load_site(&TomlFiles, metrics, &repository).map_err(invalid)?;
        Some(
            site.environments()
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
        )
    };
    Ok(Site {
        directory: settings.site_directory().path().to_path_buf(),
        store: FileSecretsStore::new(settings.site_directory().path()),
        keys: key_source(&settings),
        environments,
    })
}

/// The protection key's source that `settings` name.
pub fn key_source(settings: &InstanceSettings) -> AnyKeySource {
    let directory = settings.site_directory().path();
    match settings.secrets() {
        KeySourceSettings::Standard => {
            let folder = standard_keys_folder(Platform::current(), |name| std::env::var_os(name));
            AnyKeySource::Standard(StandardKeys::new(folder, directory))
        }
        KeySourceSettings::File(path) => AnyKeySource::File(FileKey::new(path, directory)),
        KeySourceSettings::Environment => AnyKeySource::Environment(EnvironmentKey::from_variable(
            variable(KEY_VARIABLE).and_then(|value| value.into_string().ok()),
        )),
    }
}

/// The exit status for `error` (data-model.md `SecretsError`).
pub const fn secrets_status(error: &SecretsError) -> ExitStatus {
    match error {
        SecretsError::KeyUnavailable { .. } => ExitStatus::Unavailable,
        SecretsError::KeyInvalid { .. }
        | SecretsError::KeyFileExposed { .. }
        | SecretsError::KeyFileForeign { .. } => ExitStatus::InvalidConfiguration,
        SecretsError::WrongKey => ExitStatus::NoPermission,
        SecretsError::Damaged { .. }
        | SecretsError::UnsupportedVersion { .. }
        | SecretsError::Missing { .. } => ExitStatus::InvalidInput,
        SecretsError::UnknownEnvironment { .. }
        | SecretsError::InvalidEnvironment { .. }
        | SecretsError::Reserved { .. }
        | SecretsError::Unfit { .. }
        | SecretsError::KeyNotReplaceable => ExitStatus::Usage,
        SecretsError::Full { .. } => ExitStatus::CannotCreate,
        SecretsError::Io { .. } => ExitStatus::Failure,
    }
}

/// Reports `error` and returns its exit status.
fn failed(error: &Refused) -> ExitStatus {
    crate::fail(error, error.status())
}

/// Writes `text` to standard output, ignoring write failures (FR-013), and returns success.
fn print(text: &str) -> ExitStatus {
    let _ = io::stdout().write_all(text.as_bytes());
    ExitStatus::Success
}

/// The secret name `name`.
fn name(name: &str) -> Result<SecretName, Refused> {
    SecretName::new(name).map_err(|source| Refused::Name {
        name: name.to_owned(),
        source,
    })
}

/// The environment `option` names, or the site's only environment.
fn environment(site: &Site, option: Option<&str>) -> Result<String, Refused> {
    let environments = site.environments();
    match (option, environments, environments.only()) {
        (Some(environment), _, _) => Ok(environment.to_owned()),
        (None, _, Some(only)) => Ok(only.to_string()),
        (None, SiteEnvironments::Defined(defined), None) => Err(Refused::ChooseEnvironment {
            defined: defined
                .iter()
                .map(EnvironmentName::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        }),
        (None, SiteEnvironments::Unknown, None) => Err(Refused::EnvironmentRequired),
    }
}

/// Reads the value: from a prompt that does not echo when standard input is a terminal, else
/// all of standard input. A final line ending is removed. The buffer is wiped when dropped.
fn read_value(prompt: &str) -> Result<SecretValue, Refused> {
    let stdin = io::stdin();
    let mut bytes = Zeroizing::new(Vec::new());
    let read = if stdin.is_terminal() {
        let _ = io::stderr().write_all(prompt.as_bytes());
        rpassword::read_password().map(|typed| *bytes = typed.into_bytes())
    } else {
        // Room for the largest value and a line ending, so the buffer never grows (and so never
        // leaves a copy behind).
        bytes.reserve_exact(SecretValue::MAX + 3);
        stdin
            .lock()
            .take(u64::try_from(SecretValue::MAX + 3).unwrap_or(u64::MAX))
            .read_to_end(&mut bytes)
            .map(drop)
    };
    read.map_err(|source| Refused::Unreadable { source })?;
    let keep = bytes
        .strip_suffix(b"\r\n")
        .or_else(|| bytes.strip_suffix(b"\n"))
        .map_or(bytes.len(), <[u8]>::len);
    bytes.truncate(keep);
    SecretValue::new(std::mem::take(&mut *bytes)).map_err(|source| Refused::Value { source })
}

/// The secret and the environment a command names. The environment must be one of the site's,
/// so the operator is never asked for a value that cannot be stored.
fn target(site: &Site, args: &SecretArgs) -> Result<(SecretName, EnvironmentName), Refused> {
    let name = name(&args.name)?;
    let environment = environment(site, args.environment.as_deref())?;
    Ok((name, site_environment(site.environments(), &environment)?))
}

/// `secret set`.
fn set(site: &Site, args: &SecretArgs, metrics: &impl Metrics) -> ExitStatus {
    let result = target(site, args).and_then(|(name, environment)| {
        let value = read_value(&format!("value for {name} ({environment}): "))?;
        let shown = format!("stored {name} for {environment}\n");
        let secret = NewSecret {
            environment: environment.as_str(),
            name,
            value,
            now: jiff::Timestamp::now(),
        };
        let made = set_secret(
            &site.store,
            &site.keys,
            metrics,
            site.environments(),
            secret,
        )?;
        Ok((shown, made))
    });
    result.map_or_else(
        |error| failed(&error),
        |(shown, made)| {
            if let Some(place) = made {
                let told = format!(
                    "made the protection key {place}; nothing opens this site's secrets without it, so back \
                     it up, apart from the secrets\n"
                );
                let _ = io::stderr().write_all(told.as_bytes());
            }
            print(&shown)
        },
    )
}

/// `secret list`.
fn list(site: &Site, args: &ListArgs, metrics: &impl Metrics) -> ExitStatus {
    match list_secrets(&site.store, &site.keys, metrics) {
        Ok(records) => match args.format {
            ReportFormat::Human => print(&table(&records)),
            ReportFormat::Json => print(&format!("{}\n", json(&records))),
        },
        Err(error) => failed(&error.into()),
    }
}

/// When `record` changed, to the second, in UTC.
fn changed(record: &SecretRecord) -> String {
    record.changed.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The records as a table with a header, or `no secrets`.
fn table(records: &[SecretRecord]) -> String {
    if records.is_empty() {
        return "no secrets\n".to_owned();
    }
    let header = ("ENVIRONMENT", "NAME");
    let width = |column: fn(&SecretRecord) -> &str, title: &str| {
        records
            .iter()
            .map(|record| column(record).len())
            .chain([title.len()])
            .max()
            .unwrap_or_default()
    };
    let environments = width(|record| record.environment.as_str(), header.0);
    let names = width(|record| record.name.as_str(), header.1);
    let mut text = format!("{:environments$}  {:names$}  CHANGED\n", header.0, header.1);
    for record in records {
        let _ = writeln!(
            text,
            "{:environments$}  {:names$}  {}",
            record.environment.as_str(),
            record.name.as_str(),
            changed(record)
        );
    }
    text
}

/// The records as the JSON list, format 1.
fn json(records: &[SecretRecord]) -> serde_json::Value {
    serde_json::json!({
        "format": 1,
        "secrets": records
            .iter()
            .map(|record| serde_json::json!({
                "environment": record.environment.as_str(),
                "name": record.name.as_str(),
                "changed": changed(record),
            }))
            .collect::<Vec<_>>(),
    })
}

/// `secret remove`.
fn remove(site: &Site, args: &SecretArgs, metrics: &impl Metrics) -> ExitStatus {
    let result = target(site, args).and_then(|(name, environment)| {
        remove_secret(&site.store, &site.keys, metrics, &environment, &name)?;
        Ok(format!("removed {name} from {environment}\n"))
    });
    result.map_or_else(|error| failed(&error), |shown| print(&shown))
}

/// `secret rekey`.
fn replace_key(site: &Site, args: &RekeyArgs, metrics: &impl Metrics) -> ExitStatus {
    let base = current_directory();
    let file = args.new_key_file.as_ref().map(|path| base.join(path));
    let result = file
        .as_ref()
        .map(|path| FileKey::new(path, &site.directory).key(None))
        .transpose()
        .and_then(|new| rekey(&site.store, &site.keys, metrics, new));
    let store = site.store.path();
    match (result, file) {
        (Ok(_), Some(file)) => print(&format!(
            "re-sealed {} with the key in {}\nnext: set secrets.key_file (or {KEY_VARIABLE}) to \
             the new key; the old key no longer opens the store\n",
            store.display(),
            file.display()
        )),
        (Ok(place), None) => print(&format!(
            "re-sealed {} with a new key in {}; the old key is gone, and a copy of this site's folder that \
             uses it no longer opens\n",
            store.display(),
            place.unwrap_or_default()
        )),
        (Err(error), _) => failed(&error.into()),
    }
}

/// `secret new-key`.
fn new_key(args: &NewKeyArgs) -> ExitStatus {
    let path = current_directory().join(&args.path);
    match write_new_key(&path) {
        Ok(_) => print(&format!("created key {}\n", path.display())),
        Err(error) => failed(&error.into()),
    }
}
