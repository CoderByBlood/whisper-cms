//! Finding the parent of a child theme for the commands of its author (specs/033-child-themes research R12):
//! the folder that is named, else the site, else the default theme that `whisper` holds.

use std::path::{Path, PathBuf};

use adapter_config::{PackageFolder, TomlFiles};
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::extensions::{AuthorPorts, CheckError, project_parts, theme_parts};
use application::telemetry::Metrics;
use application::themes::{Parts, ResolvedTheme, Unfit, inherit, named_parent, without_parent};
use domain::extension::{EXTENSIONS_DIRECTORY, PackagePath};
use domain::policy::ExtensionId;
use serde_json::{Value, json};

use crate::cli::{InstanceArgs, ParentArgs};
use crate::extension::embedded::{DEFAULT_THEME, Embedded, PACKAGE};
use crate::extension::install::site_of;
use crate::extension::report::Refusal;
use crate::extension::resolved;
use crate::report::ExitStatus;

/// What reads folders, and the default theme that `whisper` holds.
pub const FILES: &Embedded<PackageFolder> = &Embedded(PackageFolder);

/// What reads and checks the themes that authors work on.
pub type Ports<'a> = AuthorPorts<'a, Embedded<PackageFolder>, TomlFiles, WasmModules, Templates>;

/// What reads and checks the themes that authors work on, with `modules` for their modules.
pub const fn ports(modules: &WasmModules) -> Ports<'_> {
    AuthorPorts {
        files: FILES,
        documents: &TomlFiles,
        modules,
        templates: &Templates,
    }
}

/// Where a parent was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// In the folder that was named.
    Folder,
    /// In a site.
    Site,
    /// In `whisper`.
    Program,
}

/// A parent, and where it was found.
pub struct Found {
    /// What it has.
    pub parts: Parts,
    place: Place,
}

impl Found {
    /// The line for people on where it was found.
    pub fn line(&self) -> String {
        let folder = self.parts.folder().display();
        let place = match self.place {
            Place::Folder | Place::Site => format!("in {folder}"),
            Place::Program => "the one that comes with whisper".to_owned(),
        };
        let manifest = self.parts.manifest();
        format!(
            "parent     {} {}, {place}\n",
            manifest.id(),
            manifest.version
        )
    }

    /// The same for programs.
    pub fn json(&self) -> Value {
        let manifest = self.parts.manifest();
        json!({
            "id": manifest.id().to_string(),
            "version": manifest.version.to_string(),
            "from": match self.place {
                Place::Folder => "folder",
                Place::Site => "site",
                Place::Program => "whisper",
            },
        })
    }
}

/// The refusal when a parent was not found, for `why`.
fn not_found(why: String) -> Refusal {
    Refusal::new(ExitStatus::NoInput, "parent-not-found", why)
}

/// The parent `named` of a child theme, where `args` say.
pub fn find(
    named: &ExtensionId,
    args: &ParentArgs,
    metrics: &impl Metrics,
) -> Result<Found, Refusal> {
    let Some(folder) = &args.parent else {
        return by_name(named, args.site.as_deref(), metrics);
    };
    let found = in_folder(folder)?;
    let id = found.parts.manifest().id();
    if id == named {
        return Ok(found);
    }
    Err(not_found(format!(
        "{}: this is {id}, and the parent is {named}",
        folder.display()
    )))
}

/// The theme that `parent` is: a package folder, or the name of a theme in `site` or in `whisper`.
pub fn given(parent: &Path, site: Option<&Path>, metrics: &impl Metrics) -> Result<Found, Refusal> {
    if resolved(&parent.join(PackagePath::MANIFEST)).is_ok() {
        return in_folder(parent);
    }
    let shown = parent.display().to_string();
    match ExtensionId::parse(&shown) {
        Ok(named) => by_name(&named, site, metrics),
        Err(_) => Err(not_found(format!(
            "{shown}: this is neither the folder of a package nor the name of a theme, such as {DEFAULT_THEME}"
        ))),
    }
}

/// The theme in the package folder `folder`.
fn in_folder(folder: &Path) -> Result<Found, Refusal> {
    match resolved(folder) {
        Ok(folder) => read(&folder, Place::Folder),
        Err(error) => Err(not_found(format!("{}: {error}", folder.display()))),
    }
}

/// The theme `named` in `site`, or else in the site of the local settings, or else in `whisper`.
fn by_name(
    named: &ExtensionId,
    site: Option<&Path>,
    metrics: &impl Metrics,
) -> Result<Found, Refusal> {
    let site = match site {
        Some(site) => Some(resolved(site).map_err(|error| Refusal::no_folder(site, &error))?),
        // Authors need no site, so whatever is wrong with one that nobody named does not matter here.
        None => site_of(None, &InstanceArgs::default(), metrics).ok(),
    };
    let installed = site.as_deref().map(|site| place(site, named));
    if let Some(folder) = installed.filter(|folder| folder.is_dir()) {
        return read(&folder, Place::Site);
    }
    if named.to_string() == DEFAULT_THEME {
        return read(Path::new(PACKAGE), Place::Program);
    }
    let missing = site.map_or_else(String::new, |site| {
        format!("it is not installed in {}; ", site.display())
    });
    Err(not_found(format!(
        "the parent {named} was not found: {missing}name its package folder with --parent, or a site that has it \
         with --site"
    )))
}

/// The theme in the package at `folder`, which is in `place`.
fn read(folder: &Path, place: Place) -> Result<Found, Refusal> {
    theme_parts(&ports(&WasmModules::default()), folder)
        .map(|parts| Found { parts, place })
        .map_err(|error| Refusal::of_theme(folder, error, "the parent"))
}

/// The child theme in the package at `folder` and the parent that is installed in `site`, where servers find it.
pub fn installed(folder: &Path, site: &Path) -> Result<(Parts, Parts), Refusal> {
    let modules = WasmModules::default();
    let ports = ports(&modules);
    let child = theme_parts(&ports, folder).map_err(|error| Refusal::of_check(folder, error))?;
    let parents = child.manifest().parent.iter();
    let parents = parents.map(|parent| place(site, &parent.id));
    let place: PathBuf = parents.collect();
    match theme_parts(&ports, &place) {
        Ok(parent) => Ok((child, parent)),
        Err(CheckError::NotFound) => Err(unfit(&child, without_parent(&child, &[]))),
        Err(error) => Err(Refusal::of_theme(&place, error, "the parent")),
    }
}

/// Where the theme `id` is installed in `site`.
fn place(site: &Path, id: &ExtensionId) -> PathBuf {
    site.join(EXTENSIONS_DIRECTORY)
        .join(id.publisher().as_str())
        .join(id.name().as_str())
}

/// The refusal of `child`, which does not fit its parent.
fn unfit(child: &Parts, unfit: Unfit) -> Refusal {
    let error = CheckError::Refused(unfit.problems);
    Refusal::of_theme(child.folder(), error, "the theme with its parent")
}

/// The name of the parent of the theme in `folder`, a project or a package, if its manifest has one.
pub fn of(folder: &Path) -> Option<ExtensionId> {
    named_parent(FILES, &TomlFiles, folder)
}

/// `child` and `parent` as one theme.
pub fn joined(child: &Parts, parent: &Parts) -> Result<ResolvedTheme<Compiled>, Refusal> {
    inherit(&Templates, child, parent).map_err(|problems| unfit(child, problems))
}

/// The child theme in the project at `path`, with the parent that `args` find.
pub fn project(
    path: &Path,
    args: &ParentArgs,
    metrics: &impl Metrics,
) -> Result<(Parts, Found), Refusal> {
    let project = resolved(path).map_err(|error| Refusal::no_folder(path, &error))?;
    let refused = |error| Refusal::of_theme(&project, error, "the project");
    let child = project_parts(&ports(&WasmModules::default()), &project).map_err(refused)?;
    let parent = child.manifest().parent.as_ref();
    let named = parent.map(|parent| parent.id.clone()).ok_or_else(|| {
        let says = "this theme has no parent, so there is nothing to take from one";
        let message = format!("{}: {says}", project.display());
        Refusal::new(ExitStatus::InvalidInput, "not-a-child", message)
    })?;
    find(&named, args, metrics).map(|found| (child, found))
}

/// The fields of a report on a theme: the parent that was found and what the child overrides and adds, if it is a
/// child.
pub fn fields<T>(child: Option<(&Found, &ResolvedTheme<T>)>) -> [(&'static str, Value); 3] {
    let files = |of: fn(&ResolvedTheme<T>) -> &Vec<PackagePath>| -> Value {
        let files = child.iter().flat_map(|(_, theme)| of(theme));
        files.map(ToString::to_string).collect()
    };
    [
        (
            "parent",
            child.map_or(Value::Null, |(found, _)| found.json()),
        ),
        ("overrides", files(|theme| &theme.overrides)),
        ("adds", files(|theme| &theme.adds)),
    ]
}
