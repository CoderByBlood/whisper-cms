//! `whisper init`: creates a new site (contracts/whisper-cli.md).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use adapter_config::TomlFiles;
use adapter_git::GixRepositories;
use application::configuration::{CreatedSite, NewSite, Origin, init, starter_title};
use application::policy::Identities;
use application::telemetry::Metrics;
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, RepositorySource,
    SiteConfiguration, SiteDirectory, SiteTitle, TimeZoneName,
};
use domain::policy::{DisplayName, IdentityId, IdentityName, SigningKey};

use crate::cli::InitArgs;
use crate::instance::{current_directory, settings_location};
use crate::report::ExitStatus;
use crate::theme_add;

/// An option's value was refused. The value itself is never shown.
#[derive(Debug, thiserror::Error)]
#[error("the value of {option} was refused")]
struct InvalidOption {
    option: &'static str,
    #[source]
    source: InvalidValue,
}

/// The file `--signing-key` names cannot be used. Its content is never shown.
#[derive(Debug, thiserror::Error)]
enum UnusableKey {
    #[error("{} cannot be read", path.display())]
    Unreadable {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is not a supported SSH public key", path.display())]
    Refused {
        path: PathBuf,
        #[source]
        source: InvalidValue,
    },
}

impl UnusableKey {
    /// The exit status for this error.
    const fn status(&self) -> ExitStatus {
        match self {
            Self::Unreadable { .. } => ExitStatus::NoInput,
            Self::Refused { .. } => ExitStatus::InvalidInput,
        }
    }
}

/// The administrator's signing key, from the file `--signing-key` names, if it is given.
fn signing_key(args: &InitArgs, base: &Path) -> Result<Vec<SigningKey>, UnusableKey> {
    args.signing_key.as_ref().map_or(Ok(Vec::new()), |file| {
        let path = base.join(file);
        match std::fs::read(&path) {
            Ok(bytes) => SigningKey::parse(&String::from_utf8_lossy(&bytes))
                .map(|key| vec![key])
                .map_err(|source| UnusableKey::Refused { path, source }),
            Err(source) => Err(UnusableKey::Unreadable { path, source }),
        }
    })
}

/// Turns a refused value of `option` into an [`InvalidOption`].
fn refused(option: &'static str) -> impl FnOnce(InvalidValue) -> InvalidOption {
    move |source| InvalidOption { option, source }
}

/// Runs `init` and writes what it created.
pub fn run(args: &InitArgs, metrics: &impl Metrics) -> ExitStatus {
    let base = current_directory();
    let location = match settings_location(args.settings.as_deref(), &base) {
        Ok(location) => location,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let keys = match signing_key(args, &base) {
        Ok(keys) => keys,
        Err(error) => return crate::fail(&error, error.status()),
    };
    let request = match request(args, &base, &location.path, keys) {
        Ok(request) => request,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let theme = |repository: &Path| {
        let wanted = (!args.no_theme).then_some(repository);
        let added = wanted.map(|repository| theme_add::add(repository, metrics));
        added.transpose()
    };
    match init(&TomlFiles, &GixRepositories::default(), &request, theme) {
        Ok(created) => {
            let administrator = request
                .identities
                .admins
                .first()
                .map_or_else(String::new, |admin| {
                    IdentityId::Admin(admin.name().clone()).to_string()
                });
            let default = location.origin == Origin::Default;
            let _ = io::stdout().write_all(output(&created, &administrator, default).as_bytes());
            ExitStatus::Success
        }
        Err(error) => crate::fail(&error, ExitStatus::CannotCreate),
    }
}

/// The site `args` describe.
fn request(
    args: &InitArgs,
    base: &Path,
    settings: &Path,
    keys: Vec<SigningKey>,
) -> Result<NewSite, InvalidOption> {
    let directory = base.join(&args.directory);
    let title = match &args.title {
        Some(title) => SiteTitle::new(title.as_str()).map_err(refused("--title"))?,
        None => starter_title(
            &directory
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        ),
    };
    let base_address = BaseAddress::parse(&args.base_address).map_err(refused("--base-address"))?;
    let time_zone = TimeZoneName::parse(&args.time_zone).map_err(refused("--time-zone"))?;
    let admin = IdentityName::new(args.admin.as_str()).map_err(refused("--admin"))?;
    let display = DisplayName::new(args.admin_name.as_deref().unwrap_or(&args.admin))
        .map_err(refused("--admin-name"))?;
    let repository = args
        .repository
        .as_deref()
        .map(|source| RepositorySource::parse(source, base))
        .transpose()
        .map_err(refused("--repository"))?;
    SiteDirectory::new(directory)
        .and_then(|directory| starter_environments().map(|environments| (directory, environments)))
        .map(|(directory, environments)| NewSite {
            directory,
            site: SiteConfiguration::new(title, None, base_address, time_zone, environments),
            settings_path: settings.to_path_buf(),
            repository,
            identities: Identities::starter(admin, display, keys),
        })
        .map_err(refused("<DIRECTORY>"))
}

/// `production = "main"`, the environment of a new site.
fn starter_environments() -> Result<Environments, InvalidValue> {
    EnvironmentName::new("production")
        .and_then(|name| BranchName::new("main").map(|branch| (name, branch)))
        .and_then(|entry| Environments::new(BTreeMap::from([entry])))
}

/// What was created, then the next steps.
fn output(created: &CreatedSite, administrator: &str, default_settings: bool) -> String {
    let directory = created.site_directory.path().display();
    let repository = created.repository.display();
    let mut text = String::new();
    let verb = if created.created_directory {
        "created"
    } else {
        "using empty"
    };
    let _ = writeln!(text, "{verb} site directory {directory}");
    let _ = writeln!(
        text,
        "created repository {repository} (branch main, no commits)"
    );
    let _ = writeln!(
        text,
        "created site configuration {}",
        created.site_configuration.display()
    );
    let _ = writeln!(
        text,
        "created policy {} (administrator {administrator})",
        created.policy.display()
    );
    let _ = writeln!(text, "created settings {}", created.settings.display());
    let theme = created.theme.as_ref();
    let theme = theme.map(|added| theme_add::lines(added, &created.repository));
    text.extend(theme);
    let extensions = if created.theme.is_some() {
        " extensions"
    } else {
        ""
    };
    let validate = if default_settings {
        "whisper validate".to_owned()
    } else {
        format!("whisper validate --settings {}", created.settings.display())
    };
    let _ = write!(
        text,
        "\nnext steps:\n  1. review {} and {}\n  2. make the first signed commit:\n       git -C \
         {repository} add site.toml policy{extensions}\n       git -C {repository} commit -S -m \"Create \
         site\"\n  3. {validate}\n",
        created.site_configuration.display(),
        created.policy.display()
    );
    text
}
