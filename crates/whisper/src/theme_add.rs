//! `whisper theme add`: puts the default theme, which `whisper` holds, in the working copy of a site; and
//! the last part of `whisper init`, which does the same (specs/032-default-theme/contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use adapter_config::{PackageFolder, TomlFiles};
use adapter_git::GixRepositories;
use adapter_policy::CedarEngine;
use adapter_signing::SshSignatures;
use adapter_templates::Templates;
use adapter_wasm::WasmModules;
use application::configuration::{AddThemeError, Change, NewTheme, ThemeAdded, add_theme};
use application::extensions::{CheckError, CheckPorts};
use application::repository::SiteRepositories;
use application::telemetry::Metrics;
use domain::configuration::{InvalidValue, SITE_CONFIGURATION_FILE};
use domain::extension::{EXTENSIONS_DIRECTORY, Templates as Said};
use domain::policy::{ExtensionId, Publisher, SigningKey};
use serde_json::{Value, json};

use crate::cli::ThemeAddArgs;
use crate::extension::embedded::{DEFAULT_THEME, Embedded, PACKAGE, PUBLISHER_KEY};
use crate::extension::install::{refusal as install_refusal, site_of, tell_recovered};
use crate::extension::places;
use crate::extension::report::{Done, Refusal, finish};
use crate::extension::resolved;
use crate::report::ExitStatus;

/// The policy file with what the theme is granted.
const GRANTS: &str = "\
# What the theme that comes with WhisperCMS may use.
schema = 1
kind = \"grants\"

[grants.\"whispercms/default\"]
# It asks for what its pages link to, such as the other pages of the site, and writes to the log only when
# it fails.
capabilities = [\"log\", \"read-content\"]
";

/// The policy file that trusts `publisher`.
fn trust(publisher: &Publisher) -> String {
    let keys: Vec<_> = publisher
        .keys()
        .iter()
        .map(|key| format!("\"{key}\""))
        .collect();
    format!(
        "# Who makes the theme that comes with WhisperCMS. The site accepts what is signed with this key.\n\
         # To trust it no longer, delete this file, and the theme in site.toml if it is whispercms/default.\n\
         schema = 1\nkind = \"publishers\"\n\n[publishers.{}]\nkeys = [{}]\n",
        publisher.name(),
        keys.join(", ")
    )
}

/// The id of the default theme, and its publisher.
fn known() -> Result<(ExtensionId, Publisher), InvalidValue> {
    ExtensionId::parse(DEFAULT_THEME).and_then(|id| {
        SigningKey::parse(PUBLISHER_KEY)
            .and_then(|key| Publisher::new(id.publisher().clone(), vec![key]))
            .map(|publisher| (id, publisher))
    })
}

/// Puts the default theme in the working copy at `site`, an absolute path without links.
pub fn add(site: &Path, metrics: &impl Metrics) -> Result<ThemeAdded, AddThemeError> {
    let modules = WasmModules::default();
    let ports = CheckPorts {
        files: &Embedded(PackageFolder),
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &modules,
        metrics,
        templates: &Templates,
        settings: None,
    };
    let opened = GixRepositories::default()
        .open(site)
        .map_err(|error| error.to_string())
        .and_then(|found| found.ok_or_else(|| "this is not the repository of a site".to_owned()))
        .map_err(AddThemeError::NoSite);
    // `whisper` holds both, and its tests use them.
    let known = known().or(Err(AddThemeError::Package(CheckError::NotFound)));
    opened.and_then(|working_copy| {
        known.and_then(|(id, publisher)| {
            let theme = NewTheme {
                folder: Path::new(PACKAGE),
                id: &id,
                publisher: &publisher,
                trust: &trust(&publisher),
                grants: GRANTS,
            };
            add_theme(
                &ports,
                &CedarEngine,
                &working_copy,
                &TomlFiles,
                site,
                &theme,
            )
        })
    })
}

/// `whisper theme add`.
pub fn run(args: &ThemeAddArgs, metrics: &impl Metrics) -> ExitStatus {
    finish(args.format, put(args, metrics))
}

/// Puts the theme in the site that `args` name.
fn put(args: &ThemeAddArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let named = site_of(args.site.as_deref(), &args.instance, metrics)?;
    let site = resolved(&named).map_err(|error| Refusal::no_folder(&named, &error))?;
    let added = add(&site, metrics).map_err(|error| refusal(&named, error))?;
    tell_recovered(&added.installed);
    let version = &added.installed.package.manifest().version;
    let outcome = added.outcome();
    let text = match outcome {
        "unchanged" => {
            format!("{DEFAULT_THEME} {version} is in the site already; nothing was changed\n")
        }
        _ => format!(
            "{}\nIt takes effect once it is committed and a server starts with that commit.\n",
            lines(&added, &site)
        ),
    };
    Ok(Done {
        text: text + &other(&added),
        outcome,
        fields: json!({
            "theme": DEFAULT_THEME,
            "version": version.to_string(),
            "package": change(&added.package, &folder(&site)),
            "publisher": change(&added.publisher, &added.files[0]),
            "grants": change(&added.grants, &added.files[1]),
            "locations": places::json_of(said(&added).locations.all()),
            "regions": places::json_of(said(&added).regions.all()),
            "setting": change(&added.theme, &site.join(SITE_CONFIGURATION_FILE)),
        }),
    })
}

/// What the theme says of its templates, among it where it can show menus and widgets.
const fn said(added: &ThemeAdded) -> &Said {
    &added.installed.package.manifest().templates
}

/// Where the package is, in the site at `site`.
fn folder(site: &Path) -> PathBuf {
    let parts = DEFAULT_THEME.split('/');
    parts.fold(site.join(EXTENSIONS_DIRECTORY), |path, part| {
        path.join(part)
    })
}

/// What was done with one part, for a report in JSON, as docs/schemas/theme-add.schema.json says.
fn change(change: &Change, path: &Path) -> Value {
    json!({
        "change": change.name(),
        "before": change.before(),
        "path": path.display().to_string(),
    })
}

/// What was put in the site at `site`, what each part means, and how to take it back.
pub fn lines(added: &ThemeAdded, site: &Path) -> String {
    let mut text = added.headline() + "\n";
    let folder = folder(site);
    let configuration = site.join(SITE_CONFIGURATION_FILE);
    let parts = [
        (
            &added.package,
            &folder,
            "its files, as their publisher signed them",
        ),
        (
            &added.publisher,
            &added.files[0],
            "trusts whispercms: the site accepts what is signed with this key",
        ),
        (
            &added.grants,
            &added.files[1],
            "lets the theme look published content up, and write to the log",
        ),
        (
            &added.theme,
            &configuration,
            "names the theme that shows the site",
        ),
    ];
    let written = parts
        .into_iter()
        .filter(|(change, ..)| matches!(change, Change::Added | Change::Replaced(_)));
    for (_, path, meaning) in written {
        let _ = writeln!(text, "  {}\n      {meaning}", path.display());
    }
    text.push_str(&places::lines_of(said(added)));
    text + "To take it back, delete the line `theme` in site.toml, and these files.\n"
}

/// What there is to say of another theme, if the site names one.
fn other(added: &ThemeAdded) -> String {
    match &added.theme {
        Change::Left(named) => format!(
            "The site is still shown through {named}. To use the default theme, write in site.toml:\n  \
             theme = \"{DEFAULT_THEME}\"\n"
        ),
        _ => String::new(),
    }
}

/// The exit status of a refusal that is not 1. A table, as not every system can be made to give each of them.
const STATUSES: [(&str, ExitStatus); 2] = [
    ("no-site", ExitStatus::NoInput),
    ("unwritable", ExitStatus::CannotCreate),
];

/// What is said of `error`, for the site at `site`.
fn refusal(site: &Path, error: AddThemeError) -> Refusal {
    let (reason, message) = (error.reason(), error.to_string());
    let status = STATUSES
        .iter()
        .find(|(of, _)| *of == reason)
        .map_or(ExitStatus::Failure, |(_, status)| *status);
    match error {
        AddThemeError::Site(invalid) => {
            Refusal::invalid_site(reason, invalid, "the site configuration")
        }
        AddThemeError::Policy(invalid) => {
            Refusal::invalid_site(reason, invalid, "the policy of the site")
        }
        AddThemeError::Install(error) => install_refusal(Path::new(PACKAGE), error),
        AddThemeError::NoSite(why) => {
            let message = format!("{}: {why}", site.display());
            Refusal::new(status, reason, message)
        }
        _ => Refusal::new(status, reason, message),
    }
}
