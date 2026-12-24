//! Checking every installed package: when they are loaded, and in `whisper validate`
//! (specs/020-extension-packages research R8, R13, R14, R18).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use domain::extension::{EXTENSIONS_DIRECTORY, Manifest, ModuleLimits, PackageLimits};
use domain::policy::{ExtensionId, PolicySet};

use super::check::{Prepared, Watch, prepare};
use super::contents::{at, why_unreadable};
use super::{
    CheckError, CheckPorts, CheckedPackage, CheckedSettings, ModuleReader, Operation, PackageFiles,
    SettingsFiles, SettingsReview, SiteSettings, check_settings, first_problem,
};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{
    ConfigurationFiles, Invalid, MAX_PROBLEMS_PER_FILE, Problem, ProblemCode, ReadError,
};
use crate::content::{ContentEntry, EntryKind};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;

/// The most files, and folders, that all installed packages may have together.
const MOST: usize = 50 * PackageLimits::FILES;

/// The files with rules for Git that an install keeps beside the packages (research R12).
const RULES: [&str; 2] = [".gitattributes", ".gitignore"];

/// An installed package that is not loaded, or something among the packages that is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedPackage {
    /// Its folder in the site repository, such as `extensions/acme/gallery`, with nothing in it
    /// that could control a terminal.
    pub place: String,
    /// The first problem in the order of the checks.
    pub reason: ProblemCode,
    /// Every problem.
    pub problems: Invalid,
}

impl RefusedPackage {
    /// The package at `place`, which is refused with `error`.
    pub(super) fn of(place: String, error: CheckError) -> Self {
        Self {
            reason: error.code(),
            problems: problems(&place, error),
            place,
        }
    }

    /// What is wrong, as the first problem in the order of the checks says it.
    #[must_use]
    pub fn message(&self) -> &str {
        first_problem(&self.problems).map_or("", |problem| &problem.message)
    }

    /// What to do about it, as the same problem says it, on one line or more.
    #[must_use]
    pub fn help(&self) -> Option<&String> {
        first_problem(&self.problems).and_then(|problem| problem.help.as_ref())
    }
}

/// What the installed packages of a site are, each of them checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledExtensions {
    /// Those that passed, in the order of their names.
    pub loaded: Vec<CheckedPackage>,
    /// Those that did not, in the order of their folders, after anything that is no package.
    pub refused: Vec<RefusedPackage>,
    /// The settings of each that passed, in the same order, if the site is known.
    pub settings: Vec<CheckedSettings>,
    /// What there is to say of other settings files.
    pub review: SettingsReview,
}

/// Checks every package below `top`, the site's folder `extensions`, as
/// [`super::check_package`] does, with `publishers` as the policy. A site without that folder has
/// none. Anything there that is no package is refused too. Never fails because of a package.
///
/// Modules are checked several at a time, in portions that keep to the limits of
/// [`ModuleReader::check`].
#[must_use]
pub fn check_installed<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    top: &Path,
    publishers: Option<&PolicySet>,
) -> InstalledExtensions
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
{
    let given = Given::find(ports);
    let mut loaded = Vec::new();
    let mut settings = Vec::new();
    let mut places = BTreeSet::new();
    let refused = each_portion(ports, top, publishers, |candidates| {
        let mut refused = Vec::new();
        for candidate in candidates {
            let checked = candidate.checked;
            places.insert(candidate.place.clone());
            candidate.watch.stop(ports.metrics, checked.as_ref().err());
            match checked {
                Ok((package, _, _)) => {
                    settings.push(given.check(package.manifest()));
                    loaded.push(package);
                }
                Err(error) => refused.push(RefusedPackage::of(candidate.place, error)),
            }
        }
        refused
    });
    InstalledExtensions {
        loaded,
        refused,
        settings,
        review: given.review(&places),
    }
}

/// The settings files of a site, and what reads them.
pub(super) struct Given<'a, F, D> {
    ports: (&'a F, &'a D),
    site: Option<(SiteSettings<'a>, SettingsFiles)>,
}

impl<'a, F: PackageFiles, D: ConfigurationFiles> Given<'a, F, D> {
    /// Finds those of the site that `ports` are for, if any.
    pub(super) fn find<V, W, M, T>(ports: &CheckPorts<'a, F, D, V, W, M, T>) -> Self {
        let site = ports.settings;
        Self {
            ports: (ports.files, ports.documents),
            site: site.map(|site| (site, SettingsFiles::find(ports.files, &site))),
        }
    }

    /// The settings of the extension with `manifest`, in every environment.
    pub(super) fn check(&self, manifest: &Manifest) -> CheckedSettings {
        let site = self.site.as_ref();
        site.map_or_default(|(site, files)| check_settings(self.ports, manifest, files, site))
    }

    /// What there is to say of the other files, where extensions are at `places`.
    pub(super) fn review(&self, places: &BTreeSet<String>) -> SettingsReview {
        let site = self.site.as_ref();
        site.map_or_default(|(_, files)| files.review(places))
    }
}

/// A folder where a package must be.
pub(super) struct Candidate<T> {
    /// Where it is in the site repository.
    pub(super) place: String,
    /// Where it was read.
    pub(super) folder: PathBuf,
    /// Its check, which the one who gets it stops.
    pub(super) watch: Watch,
    /// The package with the bytes of its module and its compiled templates, if it passed.
    pub(super) checked: Result<(CheckedPackage, Vec<u8>, Option<T>), CheckError>,
}

/// Checks every package below `top`, and gives them to `judge` in portions and in the order of their
/// folders. Gives what is refused: what is among the packages and is none, and after it what `judge`
/// gives.
pub(super) fn each_portion<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    top: &Path,
    publishers: Option<&PolicySet>,
    mut judge: impl FnMut(Vec<Candidate<T::Templates>>) -> Vec<RefusedPackage>,
) -> Vec<RefusedPackage>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    T: TemplateEngine,
{
    let entries = match ports.files.entries(top, MOST) {
        Ok(entries) if entries.complete => entries.found,
        Ok(_) => {
            let reason = format!("there are more than {MOST} files or folders below this one");
            return none_of(top, ProblemCode::TooManyFiles, reason);
        }
        Err(ReadError::NotFound) => return Vec::new(),
        Err(error) => {
            let reason = format!("the folder cannot be read: {}", why_unreadable(error));
            return none_of(top, ProblemCode::Unreadable, reason);
        }
    };
    let mut refused = Vec::new();
    let (folders, strangers) = sort(&entries);
    if !strangers.is_empty() {
        refused.push(refused_strangers(top, &strangers));
    }
    let mut waiting = Waiting::default();
    for (publisher, name) in folders {
        let folder = top.join(&publisher).join(&name);
        let shown = shown_up_to(&format!("{publisher}/{name}"), usize::MAX);
        let place = format!("{EXTENSIONS_DIRECTORY}/{shown}");
        let watch = Watch::start(Operation::Load, &folder);
        let prepared = watch.span.in_scope(|| {
            ExtensionId::parse(&format!("{publisher}/{name}"))
                .map_err(|error| misnamed(&at(top, &shown), &error.to_string()))
                .and_then(|id| prepare(ports, &folder, Some(&id), publishers))
        });
        let more = prepared.as_ref().map_or(0, size);
        if waiting.bytes > 0 && waiting.bytes + more > ModuleLimits::TOGETHER {
            refused.extend(judge(std::mem::take(&mut waiting).check(ports.modules)));
        }
        waiting.bytes += more;
        waiting.packages.push((place, folder, watch, prepared));
    }
    refused.extend(judge(waiting.check(ports.modules)));
    refused
}

/// The bytes of the module that waits to be checked.
fn size<T>(prepared: &Prepared<T>) -> usize {
    prepared.module.as_ref().map_or(0, Vec::len)
}

/// Packages whose modules are checked together.
/// A package that waits for its module to be checked: its place, its folder, its watch, and what
/// was found.
type Held<T> = (String, PathBuf, Watch, Result<Prepared<T>, CheckError>);

struct Waiting<T> {
    packages: Vec<Held<T>>,
    bytes: usize,
}

impl<T> Default for Waiting<T> {
    fn default() -> Self {
        Self {
            packages: Vec::new(),
            bytes: 0,
        }
    }
}

impl<T> Waiting<T> {
    /// Checks the modules, and gives each package.
    fn check(self, modules: &impl ModuleReader) -> Vec<Candidate<T>> {
        let waiting: Vec<&[u8]> = self
            .packages
            .iter()
            .filter_map(|(_, _, _, prepared)| prepared.as_ref().ok()?.module.as_deref())
            .collect();
        let mut found = modules.check(&waiting).into_iter();
        let mut conclude = |mut prepared: Prepared<T>| {
            let module = prepared.module.take();
            let templates = prepared.templates.take();
            let found = module.as_ref().and_then(|_| found.next());
            let package = prepared.conclude(found)?;
            Ok((package, module.unwrap_or_default(), templates))
        };
        self.packages
            .into_iter()
            .map(|(place, folder, watch, prepared)| Candidate {
                place,
                folder,
                watch,
                checked: prepared.and_then(&mut conclude),
            })
            .collect()
    }
}

/// The problems of the package at `place` that `error` stands for.
fn problems(place: &str, error: CheckError) -> Invalid {
    let code = error.code();
    match error {
        CheckError::Refused(invalid) => invalid,
        error => Invalid::one(Problem::new(code, Path::new(place), error.to_string())),
    }
}

/// The publishers' folders with their packages' in `entries`, in order, and everything that is in
/// neither.
fn sort(entries: &[ContentEntry]) -> (BTreeSet<(String, String)>, Vec<&ContentEntry>) {
    let mut folders = BTreeSet::new();
    let mut strangers = Vec::new();
    for entry in entries {
        let parts: Vec<_> = entry
            .path
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        match parts.as_slice() {
            [publisher, name, _, ..] => {
                folders.insert((publisher.clone(), name.clone()));
            }
            [file] if entry.kind == EntryKind::File && RULES.contains(&file.as_str()) => {}
            _ => strangers.push(entry),
        }
    }
    (folders, strangers)
}

/// What to do with something that is not where it belongs.
pub(super) const NOT_OURS: &str = "move or remove it";

/// The refusal of everything in `top` that is in no package's folder: at most 50 of them by name.
fn refused_strangers(top: &Path, strangers: &[&ContentEntry]) -> RefusedPackage {
    let problems = Invalid::new(strays(
        top,
        strangers,
        "this belongs to no extension; each is in a folder `extensions/<publisher>/<name>`",
        NOT_OURS,
        "belong to no extension",
    ));
    RefusedPackage {
        place: EXTENSIONS_DIRECTORY.to_owned(),
        reason: first_problem(&problems).map_or(ProblemCode::UnexpectedFile, |first| first.code),
        problems,
    }
}

/// The problems of the `strangers` in `top`: at most 50 of them by name, each with `why` it does not
/// belong there and the `help`, and how many `more` there are.
pub(super) fn strays(
    top: &Path,
    strangers: &[&ContentEntry],
    why: &str,
    help: &str,
    more: &str,
) -> Vec<Problem> {
    let mut problems: Vec<Problem> = strangers
        .iter()
        .take(MAX_PROBLEMS_PER_FILE)
        .map(|entry| {
            let file = top.join(shown_up_to(&entry.path.to_string_lossy(), usize::MAX));
            let (code, message) = match &entry.kind {
                EntryKind::Link => (
                    ProblemCode::IsLink,
                    "this is a link, which is not followed".to_owned(),
                ),
                EntryKind::Unreadable(reason) => (
                    ProblemCode::Unreadable,
                    format!("the folder cannot be read: {reason}"),
                ),
                EntryKind::File | EntryKind::Other => (ProblemCode::UnexpectedFile, why.to_owned()),
            };
            Problem::new(code, &file, message).help(Some(help.to_owned()))
        })
        .collect();
    if let Some(others) = strangers.len().checked_sub(MAX_PROBLEMS_PER_FILE + 1) {
        problems.push(Problem::new(
            ProblemCode::UnexpectedFile,
            top,
            format!("{} more entries {more}", others + 1),
        ));
    }
    problems
}

/// The error of a folder that no extension can be named after.
fn misnamed(folder: &Path, error: &str) -> CheckError {
    CheckError::Refused(Invalid::one(
        Problem::new(
            ProblemCode::WrongPlace,
            folder,
            format!("no extension can be in this folder, as its name {error}"),
        )
        .help(Some(
            "install extensions with `whisper extension install`, which puts each in its folder"
                .to_owned(),
        )),
    ))
}

/// Nothing is loaded, because of one problem of the folder `top`.
fn none_of(top: &Path, reason: ProblemCode, message: String) -> Vec<RefusedPackage> {
    let problem = Problem::new(reason, top, message).help(Some("move or remove it".to_owned()));
    vec![RefusedPackage {
        place: EXTENSIONS_DIRECTORY.to_owned(),
        reason,
        problems: Invalid::one(problem),
    }]
}
