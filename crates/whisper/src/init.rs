//! `whisper init`: creates a new site (contracts/whisper-cli.md).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use adapter_config::TomlFiles;
use adapter_git::GixRepositories;
use application::configuration::{CreatedSite, NewSite, Origin, init, starter_title};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, RepositorySource,
    SiteConfiguration, SiteDirectory, SiteTitle, TimeZoneName,
};

use crate::cli::InitArgs;
use crate::instance::{current_directory, settings_location};
use crate::report::ExitStatus;

/// An option's value was refused. The value itself is never shown.
#[derive(Debug, thiserror::Error)]
#[error("the value of {option} was refused")]
struct InvalidOption {
    option: &'static str,
    #[source]
    source: InvalidValue,
}

/// Turns a refused value of `option` into an [`InvalidOption`].
fn refused(option: &'static str) -> impl FnOnce(InvalidValue) -> InvalidOption {
    move |source| InvalidOption { option, source }
}

/// Runs `init` and writes what it created.
pub fn run(args: &InitArgs) -> ExitStatus {
    let base = current_directory();
    let location = match settings_location(args.settings.as_deref(), &base) {
        Ok(location) => location,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let request = match request(args, &base, &location.path) {
        Ok(request) => request,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    match init(&TomlFiles, &GixRepositories, &request) {
        Ok(created) => {
            let _ = io::stdout()
                .write_all(output(&created, location.origin == Origin::Default).as_bytes());
            ExitStatus::Success
        }
        Err(error) => crate::fail(&error, ExitStatus::CannotCreate),
    }
}

/// The site `args` describe.
fn request(args: &InitArgs, base: &Path, settings: &Path) -> Result<NewSite, InvalidOption> {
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
fn output(created: &CreatedSite, default_settings: bool) -> String {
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
    let _ = writeln!(text, "created settings {}", created.settings.display());
    let validate = if default_settings {
        "whisper validate".to_owned()
    } else {
        format!("whisper validate --settings {}", created.settings.display())
    };
    let _ = write!(
        text,
        "\nnext steps:\n  1. review {}\n  2. make the first signed commit:\n       git -C \
         {repository} add site.toml\n       git -C {repository} commit -S -m \"Create site\"\n  \
         3. {validate}\n",
        created.site_configuration.display()
    );
    text
}
