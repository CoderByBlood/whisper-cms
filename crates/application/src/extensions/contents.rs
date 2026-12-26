//! What is in a package folder: which files, and their digests, within the limits
//! (specs/020-extension-packages/data-model.md "Order of the checks", 1 and 2).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::configuration::InvalidValue;
use domain::extension::{Digest, FileList, FileListError, FileRole, PackageLimits, PackagePath};

use super::{CheckError, PackageFiles};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{Invalid, Position, Problem, ProblemCode, ReadError};
use crate::content::{ContentEntry, EntryKind};

/// What was found in a package folder. The contents of assets are not kept.
#[derive(Debug, Default)]
pub(super) struct Contents {
    /// Every entry whose name a package's file can have, also those that cannot be used.
    present: BTreeSet<PackagePath>,
    /// The digest of every file that was read, but for the list and the signature.
    digests: BTreeMap<PackagePath, Digest>,
    /// The manifest, the module, the list, and the signature, as far as they were read.
    kept: BTreeMap<FileRole, Vec<u8>>,
    /// The templates that were read, by path.
    templates: BTreeMap<PackagePath, Vec<u8>>,
    /// The bytes of every file that has a digest.
    pub(super) sizes: BTreeMap<PackagePath, u64>,
    /// Those of all together.
    pub(super) size: u64,
}

impl Contents {
    /// The bytes of the file with `role`, if it was read.
    pub(super) fn bytes(&self, role: FileRole) -> Option<&[u8]> {
        self.kept.get(&role).map(Vec::as_slice)
    }

    /// Takes the bytes of the module away, if it was read.
    pub(super) fn take_module(&mut self) -> Option<Vec<u8>> {
        self.kept.remove(&FileRole::Module)
    }

    /// The templates that were read, in the order of their paths.
    pub(super) const fn templates(&self) -> &BTreeMap<PackagePath, Vec<u8>> {
        &self.templates
    }

    /// The paths of the assets that were read, in order.
    pub(super) fn assets(&self) -> impl Iterator<Item = &PackagePath> {
        let role = |path: &&PackagePath| path.role() == Some(FileRole::Asset);
        self.digests.keys().filter(role)
    }

    /// Whether there is an entry at `path`, usable or not.
    pub(super) fn has(&self, path: &str) -> bool {
        self.present.iter().any(|present| present.as_str() == path)
    }

    /// The first template or asset.
    pub(super) fn presentation(&self) -> Option<&PackagePath> {
        self.present
            .iter()
            .find(|path| matches!(path.role(), Some(FileRole::Template | FileRole::Asset)))
    }

    /// The problem that the file at `path` of the package in `folder` is not there, unless it is.
    fn missing(&self, folder: &Path, path: &str) -> Option<Problem> {
        (!self.has(path)).then(|| {
            Problem::new(
                ProblemCode::MissingFile,
                &at(folder, path),
                "the package does not have this file, which every extension must have",
            )
            .help(Some(
                "check that this is the folder of the package".to_owned(),
            ))
        })
    }

    /// The problem that the package in `folder` has no module, or that it is a `child` theme and has one
    /// (specs/033-child-themes research R2).
    pub(super) fn module_problem(&self, folder: &Path, child: bool) -> Option<Problem> {
        let path = PackagePath::MODULE;
        if !child {
            return self.missing(folder, path);
        }
        self.has(path).then(|| {
            let message = "a theme with a parent has code, but it is the parent's that runs";
            let problem = Problem::new(ProblemCode::ChildWithCode, &at(folder, path), message);
            problem.help(Some(
                "delete the file; to have code of its own, a theme must do without `[parent]`"
                    .to_owned(),
            ))
        })
    }

    /// The list that these files ought to have.
    ///
    /// # Errors
    ///
    /// [`FileListError::TooMany`].
    pub(super) fn list(&self) -> Result<FileList, FileListError> {
        let entries = self.digests.iter();
        FileList::new(
            entries
                .map(|(path, digest)| (path.clone(), *digest))
                .collect(),
        )
    }

    /// The problems between these files and `list`, whose text is in the package at `folder`.
    pub(super) fn compare(&self, folder: &Path, list: &FileList) -> Vec<Problem> {
        let listed = list.iter().filter_map(|(path, digest)| {
            if !self.present.contains(path) {
                Some(
                    Problem::new(
                        ProblemCode::MissingFile,
                        &at(folder, path.as_str()),
                        "the file is in the package's list, but not in the package",
                    )
                    .help(Some(AGAIN.to_owned())),
                )
            } else if self.digests.get(path).is_some_and(|found| found != digest) {
                Some(changed(folder, path))
            } else {
                None
            }
        });
        // Anything else that is there was refused already.
        let unlisted = self
            .digests
            .keys()
            .filter(|path| list.digest(path).is_none())
            .map(|path| {
                Problem::new(
                    ProblemCode::UnlistedFile,
                    &at(folder, path.as_str()),
                    "the file is not in the package's list, so it was added after the package was \
                     signed",
                )
                .help(Some(AGAIN.to_owned()))
            });
        listed.chain(unlisted).collect()
    }
}

/// What to do about a package that is not what was signed.
const AGAIN: &str = "get the package again from its publisher; if you are the publisher, seal and sign \
                     it again";

/// The problem of a file that is not what was signed.
pub(super) fn changed(folder: &Path, path: &PackagePath) -> Problem {
    Problem::new(
        ProblemCode::ChangedFile,
        &at(folder, path.as_str()),
        "the file was changed after the package was signed",
    )
    .help(Some(AGAIN.to_owned()))
}

/// `path`, written with `/`, below `folder`.
pub(crate) fn at(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |whole, part| whole.join(part))
}

/// The most bytes that a file with `role` may have.
pub(super) const fn limit(role: FileRole) -> u64 {
    match role {
        FileRole::Manifest => PackageLimits::MANIFEST,
        FileRole::Module => PackageLimits::MODULE,
        FileRole::List => FileList::MAX as u64,
        FileRole::Signature => PackageLimits::SIGNATURE,
        FileRole::Template | FileRole::Asset => PackageLimits::FILE,
    }
}

/// Reads the package at `folder`, and gives the problems of its entries and of reading them.
///
/// # Errors
///
/// [`CheckError`] when there is no folder, and when there is too much in it to go on.
pub(super) fn read_contents(
    files: &impl PackageFiles,
    folder: &Path,
) -> Result<(Contents, Vec<Problem>), CheckError> {
    // The list and the signature are not counted as files of the package.
    let entries = files
        .entries(folder, PackageLimits::FILES + 2)
        .map_err(|error| match error {
            ReadError::NotFound => CheckError::NotFound,
            error => CheckError::Unreadable {
                reason: why_unreadable(error),
            },
        })?;
    let mut problems = Vec::new();
    let mut contents = Contents::default();
    let usable: Vec<(PackagePath, FileRole)> = entries
        .found
        .iter()
        .filter_map(|entry| contents.entry(folder, entry, &mut problems))
        .collect();
    let counted = usable
        .iter()
        .filter(|(_, role)| !matches!(role, FileRole::List | FileRole::Signature))
        .count();
    if !entries.complete || counted > PackageLimits::FILES {
        return Err(CheckError::Refused(too_many(folder)));
    }
    for (path, role) in usable {
        contents.read(files, folder, &path, role, &mut problems)?;
    }
    problems.extend(contents.missing(folder, PackagePath::MANIFEST));
    Ok((contents, problems))
}

/// The refusal of a package with too many files.
fn too_many(folder: &Path) -> Invalid {
    refuse(
        ProblemCode::TooManyFiles,
        folder,
        format!(
            "the package has more than {} files or folders",
            PackageLimits::FILES
        ),
        "check that this is the folder of the package; a package has only what the extension needs \
         to run",
    )
}

/// The folders of a theme's project that are in its package as they are.
const PRESENTATION: [&str; 2] = ["templates", "assets"];

/// The files of a package, each with its path in it.
pub(super) type PackageFileList = Vec<(PackagePath, Vec<u8>)>;

/// Reads the templates and the assets of the project of a theme at `project`, as its package would
/// have them beside `others` bytes, and gives the problems of its entries and of reading them.
///
/// # Errors
///
/// [`Invalid`] when there is too much to go on.
pub(super) fn read_presentation(
    files: &impl PackageFiles,
    project: &Path,
    others: u64,
) -> Result<(Contents, PackageFileList, Vec<Problem>), Invalid> {
    let mut problems = Vec::new();
    let mut contents = Contents {
        size: others,
        ..Contents::default()
    };
    let mut usable = Vec::new();
    for name in PRESENTATION {
        match files.entries(&project.join(name), PackageLimits::FILES) {
            Ok(entries) if entries.complete => {
                usable.extend(entries.found.into_iter().filter_map(|entry| {
                    let entry = ContentEntry {
                        path: Path::new(name).join(&entry.path),
                        ..entry
                    };
                    contents.entry(project, &entry, &mut problems)
                }));
            }
            Ok(_) => return Err(too_many(&project.join(name))),
            Err(ReadError::NotFound) => {}
            Err(error) => problems.push(
                Problem::new(
                    ProblemCode::Unreadable,
                    &project.join(name),
                    format!("the folder cannot be read: {}", why_unreadable(error)),
                )
                .help(Some("put the folder itself in its place".to_owned())),
            ),
        }
    }
    // The manifest and the module are files of the package too.
    if usable.len() + 2 > PackageLimits::FILES {
        return Err(too_many(project));
    }
    let mut kept = Vec::new();
    for (path, role) in usable {
        let most = contents.most(role);
        let read = files.read(&at(project, path.as_str()), most);
        kept.extend(read.iter().map(|bytes| (path.clone(), bytes.clone())));
        contents.take(project, &path, role, (most, read), &mut problems)?;
    }
    Ok((contents, kept, problems))
}

/// Why a folder that is there was not listed: it is a link, unless `error` has a reason.
pub(super) fn why_unreadable(error: ReadError) -> String {
    if let ReadError::Unreadable { reason } = error {
        reason
    } else {
        "it is a link, which is not followed".to_owned()
    }
}

/// The refusal of the package at `folder` for a single reason.
fn refuse(code: ProblemCode, folder: &Path, message: String, help: &str) -> Invalid {
    Invalid::one(Problem::new(code, folder, message).help(Some(help.to_owned())))
}

impl Contents {
    /// Notes `entry`, or the problem it is, and gives its path and role if it can be read.
    fn entry(
        &mut self,
        folder: &Path,
        entry: &ContentEntry,
        problems: &mut Vec<Problem>,
    ) -> Option<(PackagePath, FileRole)> {
        let parts: Vec<_> = entry
            .path
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect();
        let name = parts.join("/");
        let file = at(folder, &shown_up_to(&name, usize::MAX));
        let mut problem = |code, message: String, help: &str| {
            problems.push(Problem::new(code, &file, message).help(Some(help.to_owned())));
            None
        };
        let path = PackagePath::new(&name);
        if let Ok(path) = &path {
            let small = path.folded();
            let twice = self.present.iter().any(|other| other.folded() == small);
            self.present.insert(path.clone());
            if twice {
                return problem(
                    ProblemCode::DuplicatePath,
                    "another file has the same name but for capitals, which not every platform \
                     can hold"
                        .to_owned(),
                    "rename one of them",
                );
            }
        }
        match (&entry.kind, path) {
            (EntryKind::Link, _) => problem(
                ProblemCode::IsLink,
                "this is a link, which a package must not have".to_owned(),
                "put the file itself in its place",
            ),
            (EntryKind::Other, _) => problem(
                ProblemCode::UnexpectedFile,
                "this is neither a file nor a folder".to_owned(),
                "delete it",
            ),
            (EntryKind::Unreadable(reason), _) => problem(
                ProblemCode::Unreadable,
                format!("the folder cannot be read: {reason}"),
                "let the user who runs WhisperCMS read it",
            ),
            (EntryKind::File, Err(error)) => problem(
                ProblemCode::BadFileName,
                bad_name(&error),
                "rename it, or delete it if a tool left it behind, as `.DS_Store`",
            ),
            (EntryKind::File, Ok(path)) => path.role().map_or_else(
                || {
                    problem(
                        ProblemCode::UnexpectedFile,
                        "a package has no place for this file".to_owned(),
                        "delete it; a package has `extension.toml`, `module.wasm`, the list and \
                         its signature, and a theme also `templates/` and `assets/`",
                    )
                },
                |role| Some((path.clone(), role)),
            ),
        }
    }

    /// Reads the file at `path` in `folder`, within what its `role` and the package may have.
    fn read(
        &mut self,
        files: &impl PackageFiles,
        folder: &Path,
        path: &PackagePath,
        role: FileRole,
        problems: &mut Vec<Problem>,
    ) -> Result<(), CheckError> {
        let most = self.most(role);
        let read = files.read(&at(folder, path.as_str()), most);
        self.take(folder, path, role, (most, read), problems)
            .map_err(CheckError::Refused)
    }

    /// The most bytes that the next file may have, with its `role` and what was read already.
    fn most(&self, role: FileRole) -> u64 {
        if matches!(role, FileRole::List | FileRole::Signature) {
            limit(role)
        } else {
            limit(role).min(PackageLimits::PACKAGE - self.size)
        }
    }

    /// Takes in the `bytes` of the file at `path`, which has `role`.
    pub(super) fn keep(&mut self, path: &PackagePath, role: FileRole, bytes: Vec<u8>) {
        if !matches!(role, FileRole::List | FileRole::Signature) {
            self.size += bytes.len() as u64;
            self.digests.insert(path.clone(), Digest::of(&bytes));
            self.sizes.insert(path.clone(), bytes.len() as u64);
        }
        match role {
            FileRole::Template => {
                self.templates.insert(path.clone(), bytes);
            }
            FileRole::Asset => {}
            role => {
                self.kept.insert(role, bytes);
            }
        }
    }

    /// Takes in what reading at most `most` bytes of the file at `path` gave.
    fn take(
        &mut self,
        folder: &Path,
        path: &PackagePath,
        role: FileRole,
        (most, read): (u64, Result<Vec<u8>, ReadError>),
        problems: &mut Vec<Problem>,
    ) -> Result<(), Invalid> {
        let file = at(folder, path.as_str());
        match read {
            Ok(bytes) => {
                self.keep(path, role, bytes);
                Ok(())
            }
            Err(ReadError::TooLarge { .. }) if most < limit(role) => Err(too_large(folder)),
            Err(ReadError::TooLarge { .. }) => {
                // What was read of it counts, so that a package of large files ends too.
                if !matches!(role, FileRole::List | FileRole::Signature) {
                    self.size += most;
                }
                problems.push(
                    Problem::new(
                        ProblemCode::TooLarge,
                        &file,
                        format!("the file is larger than the {most} bytes that it may have"),
                    )
                    .help(Some("make it smaller".to_owned())),
                );
                Ok(())
            }
            Err(error) => {
                problems.extend(crate::configuration::load::read_problems(&file, error));
                Ok(())
            }
        }
    }
}

/// The refusal of a package with too many bytes.
fn too_large(folder: &Path) -> Invalid {
    refuse(
        ProblemCode::TooLarge,
        folder,
        format!(
            "the files of the package have more than {} bytes together",
            PackageLimits::PACKAGE
        ),
        "a package has only what the extension needs to run",
    )
}

/// What is wrong with a name that a package's file cannot have.
fn bad_name(error: &InvalidValue) -> String {
    format!("the name of a file in a package {error}")
}

/// The list in `bytes`, or the problem it is in the package at `folder`.
pub(super) fn read_list(folder: &Path, bytes: &[u8]) -> Result<FileList, Box<Problem>> {
    FileList::parse(bytes).map_err(|error| Box::new(list_problem(folder, error)))
}

/// The problem of a list of files in the package at `folder` that is none.
fn list_problem(folder: &Path, error: FileListError) -> Problem {
    let problem = |message| {
        Problem::new(
            ProblemCode::BadFileList,
            &at(folder, PackagePath::LIST),
            message,
        )
        .help(Some(
            "only `whisper extension seal` writes this file; if you are the publisher, run it \
                 again, and sign the result"
                .to_owned(),
        ))
    };
    match error {
        FileListError::Line { line, reason } => {
            problem(format!("this is not a list of files: {reason}"))
                .at(Position::new(u32::try_from(line).unwrap_or(u32::MAX), 1))
        }
        error => problem(format!("the list of files {error}")),
    }
}
