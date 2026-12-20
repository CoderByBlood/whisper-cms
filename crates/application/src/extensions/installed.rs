//! Checking every installed package: at each start, and in `whisper validate`
//! (specs/020-extension-packages research R8, R13, R14, R18).

use std::collections::BTreeSet;
use std::path::Path;

use domain::configuration::Fingerprint;
use domain::extension::{EXTENSIONS_DIRECTORY, ModuleLimits, PackageLimits};
use domain::policy::{ExtensionId, PolicySet};

use super::check::{Prepared, Watch, prepare};
use super::contents::{at, why_unreadable};
use super::{
    CheckError, CheckPorts, CheckedPackage, ModuleReader, Operation, PackageFiles, first_problem,
};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{
    ConfigurationFiles, Invalid, MAX_PROBLEMS_PER_FILE, Problem, ProblemCode, ReadError,
};
use crate::content::{ContentEntry, EntryKind};
use crate::repository::SignatureVerifier;
use crate::telemetry::Metrics;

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
    /// What is wrong, as the first problem in the order of the checks says it.
    #[must_use]
    pub fn message(&self) -> &str {
        first_problem(&self.problems).map_or("", |problem| &problem.message)
    }
}

/// What the installed packages of a site are, each of them checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledExtensions {
    /// Those that passed, in the order of their names.
    pub loaded: Vec<CheckedPackage>,
    /// Those that did not, in the order of their folders, after anything that is no package.
    pub refused: Vec<RefusedPackage>,
}

impl InstalledExtensions {
    /// Identifies which packages are loaded, and which are refused for what reason.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        let loaded = self
            .loaded
            .iter()
            .map(|package| format!("{} {}\n", package.manifest().id(), package.fingerprint()));
        let refused = self
            .refused
            .iter()
            .map(|package| format!("{} refused {}\n", package.place, package.reason));
        let text: String = loaded.chain(refused).collect();
        Fingerprint::of(text.as_bytes())
    }
}

/// Checks every package below `top`, the site's folder `extensions`, as
/// [`super::check_package`] does, with `publishers` as the policy. A site without that folder has
/// none. Anything there that is no package is refused too. Never fails because of a package.
///
/// Modules are checked several at a time, in portions that keep to the limits of
/// [`ModuleReader::check`].
pub fn check_installed<F, D, V, W, M>(
    ports: &CheckPorts<'_, F, D, V, W, M>,
    top: &Path,
    publishers: Option<&PolicySet>,
) -> InstalledExtensions
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
{
    let entries = match ports.files.entries(top, MOST) {
        Ok(entries) if entries.complete => entries.found,
        Ok(_) => {
            let reason = format!("there are more than {MOST} files or folders below this one");
            return none_of(top, ProblemCode::TooManyFiles, reason);
        }
        Err(ReadError::NotFound) => return InstalledExtensions::default(),
        Err(error) => {
            let reason = format!("the folder cannot be read: {}", why_unreadable(error));
            return none_of(top, ProblemCode::Unreadable, reason);
        }
    };
    let mut installed = InstalledExtensions::default();
    let (folders, strangers) = sort(&entries);
    if !strangers.is_empty() {
        installed.refused.push(refused_strangers(top, &strangers));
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
            std::mem::take(&mut waiting).finish(ports, &mut installed);
        }
        waiting.bytes += more;
        waiting.packages.push((place, watch, prepared));
    }
    waiting.finish(ports, &mut installed);
    installed
}

/// The bytes of the module that waits to be checked.
fn size(prepared: &Prepared) -> usize {
    prepared.module.as_ref().map_or(0, Vec::len)
}

/// Packages whose modules are checked together.
#[derive(Default)]
struct Waiting {
    packages: Vec<(String, Watch, Result<Prepared, CheckError>)>,
    bytes: usize,
}

impl Waiting {
    /// Checks the modules, and adds each package to those that are loaded or refused.
    fn finish<F, D, V, W: ModuleReader, M: Metrics>(
        self,
        ports: &CheckPorts<'_, F, D, V, W, M>,
        installed: &mut InstalledExtensions,
    ) {
        let modules: Vec<&[u8]> = self
            .packages
            .iter()
            .filter_map(|(_, _, prepared)| prepared.as_ref().ok()?.module.as_deref())
            .collect();
        let mut found = ports.modules.check(&modules).into_iter();
        for (place, watch, prepared) in self.packages {
            let result = prepared.and_then(|prepared| {
                let module = prepared.module.as_ref().and_then(|_| found.next());
                prepared.conclude(module)
            });
            watch.stop(ports.metrics, result.as_ref().err());
            match result {
                Ok(package) => installed.loaded.push(package),
                Err(error) => {
                    let reason = error.code();
                    installed.refused.push(RefusedPackage {
                        problems: problems(&place, error),
                        place,
                        reason,
                    });
                }
            }
        }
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

/// The refusal of everything in `top` that is in no package's folder: at most 50 of them by name.
fn refused_strangers(top: &Path, strangers: &[&ContentEntry]) -> RefusedPackage {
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
                EntryKind::File | EntryKind::Other => (
                    ProblemCode::UnexpectedFile,
                    "this belongs to no extension; each is in a folder \
                     `extensions/<publisher>/<name>`"
                        .to_owned(),
                ),
            };
            Problem::new(code, &file, message).help(Some("move or remove it".to_owned()))
        })
        .collect();
    if let Some(more) = strangers.len().checked_sub(MAX_PROBLEMS_PER_FILE + 1) {
        problems.push(Problem::new(
            ProblemCode::UnexpectedFile,
            top,
            format!("{} more entries belong to no extension", more + 1),
        ));
    }
    let problems = Invalid::new(problems);
    RefusedPackage {
        place: EXTENSIONS_DIRECTORY.to_owned(),
        reason: first_problem(&problems).map_or(ProblemCode::UnexpectedFile, |first| first.code),
        problems,
    }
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
fn none_of(top: &Path, reason: ProblemCode, message: String) -> InstalledExtensions {
    let problem = Problem::new(reason, top, message).help(Some("move or remove it".to_owned()));
    InstalledExtensions {
        loaded: Vec::new(),
        refused: vec![RefusedPackage {
            place: EXTENSIONS_DIRECTORY.to_owned(),
            reason,
            problems: Invalid::one(problem),
        }],
    }
}
