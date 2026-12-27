//! The `whisper extension` commands: build plugin projects, and check, seal, and install extension
//! packages (specs/020-extension-packages/contracts/whisper-cli.md,
//! specs/024-extension-sdk/contracts/whisper-cli.md).

mod build;
pub mod embedded;
pub mod endpoints;
pub mod install;
mod new;
pub mod places;
pub mod report;
mod seal;
pub mod services;
pub mod settings;
pub mod test;
mod validate;

use std::io;
use std::path::{Path, PathBuf};

use adapter_config::{PackageFolder, TomlFiles};
use adapter_signing::SshSignatures;
use adapter_templates::Templates;
use adapter_wasm::WasmModules;
use application::configuration::load_site;
use application::extensions::{CheckPorts, SiteSettings};
use application::telemetry::Metrics;
use domain::configuration::SiteConfiguration;
use domain::media::Library;

use crate::cli::ExtensionCommand;
use crate::extension::report::{Refusal, finish};
use crate::instance::current_directory;
use crate::report::ExitStatus;

/// What checks packages in folders.
pub type Ports<'a, M> =
    CheckPorts<'a, PackageFolder, TomlFiles, SshSignatures, WasmModules, M, Templates>;

/// What checks packages in folders, with `modules` for their modules, counting the checks in
/// `metrics`.
pub const fn ports<'a, M: Metrics>(modules: &'a WasmModules, metrics: &'a M) -> Ports<'a, M> {
    CheckPorts {
        files: &PackageFolder,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules,
        metrics,
        templates: &Templates,
        settings: None,
    }
}

/// Runs a `whisper extension` command.
pub fn run(command: &ExtensionCommand, metrics: &impl Metrics) -> ExitStatus {
    match command {
        ExtensionCommand::Validate(args) => finish(args.format, validate::run(args, metrics)),
        ExtensionCommand::Seal(args) => finish(args.format, seal::run(args, metrics)),
        ExtensionCommand::Install(args) => finish(args.format, install::run(args, metrics)),
        ExtensionCommand::Build(args) => finish(args.format, build::run(args, metrics)),
        ExtensionCommand::New(args) => finish(args.format, new::run(args, metrics)),
        ExtensionCommand::Test(args) => {
            let result = test::run(args, metrics);
            let failed = result.as_ref().is_ok_and(|done| done.outcome == "failed");
            let status = finish(args.format, result);
            if failed { ExitStatus::Failure } else { status }
        }
    }
}

/// The folder that `path` names, as an absolute path without links.
pub fn resolved(path: &Path) -> io::Result<PathBuf> {
    current_directory().join(path).canonicalize().map(plain)
}

/// The configuration of the site in the working copy `site`, if it is valid: `whisper validate` tells
/// of one that is not.
fn site_configuration(site: &Path, metrics: &impl Metrics) -> Option<SiteConfiguration> {
    let loaded = load_site(&TomlFiles, metrics, site).ok();
    loaded.map(|(site, _)| site)
}

/// The settings of the extensions of `site`, whose files are in `folder`, for all of its environments, with its
/// sources of media, `library`.
pub fn settings_of<'a>(
    site: &'a SiteConfiguration,
    folder: &'a Path,
    library: &'a Library,
) -> SiteSettings<'a> {
    SiteSettings {
        folder,
        environments: site.environments(),
        serving: None,
        theme: site.theme(),
        base: site.base_address(),
        library,
    }
}

/// The folder of the package that `path` names.
fn package_folder(path: &Path) -> Result<PathBuf, Refusal> {
    resolved(path).map_err(|error| Refusal::no_folder(path, &error))
}

/// `path` as people write it.
#[cfg(not(windows))]
const fn plain(path: PathBuf) -> PathBuf {
    path
}

/// `path` as people write it: on a drive, without the `\\?\` that Windows begins it with.
#[cfg(windows)]
fn plain(path: PathBuf) -> PathBuf {
    path.to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(path)
}
