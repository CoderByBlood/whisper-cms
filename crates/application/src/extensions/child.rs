//! The theme that is a child of another, for its author: read, built, and checked with its parent, whether sealed
//! or not (specs/033-child-themes research R11).

use std::path::Path;

use domain::extension::{FileRole, Manifest, PackageLimits, PackagePath};

use super::build::{BuildError, BuildReport, recorded};
use super::check::{describe, describe_problems};
use super::contents::{Contents, PackageFileList, at, read_presentation};
use super::seal::{Unsealed, unsealed};
use super::templates::compile_templates;
use super::{CheckError, ModuleReader, PackageFiles, PackageFolder};
use crate::configuration::load::read_problems;
use crate::configuration::{ConfigurationFiles, Invalid, Problem, ProblemCode, ReadError};
use crate::templates::TemplateEngine;
use crate::themes::{Parts, inherit, without_parent};

/// What reads and checks a theme that its author works on.
#[derive(Debug)]
pub struct AuthorPorts<'a, F, D, W, E> {
    /// Reads the files.
    pub files: &'a F,
    /// Parses the manifests.
    pub documents: &'a D,
    /// Checks modules.
    pub modules: &'a W,
    /// Compiles templates.
    pub templates: &'a E,
}

/// The package of a theme at `folder`, checked as [`super::seal_package`] does: it may be without a list and a
/// signature. Its templates are compiled too, unless it has a parent.
///
/// # Errors
///
/// [`CheckError`] with every problem, or what kept the folder from being read.
pub fn theme_parts<F, D, W, E>(
    ports: &AuthorPorts<'_, F, D, W, E>,
    folder: &Path,
) -> Result<Parts, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    W: ModuleReader,
    E: TemplateEngine,
{
    let read = (ports.files, ports.documents, ports.modules);
    parts(ports, folder, unsealed(read, folder)?)
}

/// The theme whose project is at `project`, with the manifest that its author wrote: that, its templates, and its
/// assets, as [`theme_parts`] has those of a package. Other files of the project do not matter.
///
/// # Errors
///
/// [`CheckError::NotFound`] when the project has no manifest, and otherwise as [`theme_parts`].
pub fn project_parts<F, D, W, E>(
    ports: &AuthorPorts<'_, F, D, W, E>,
    project: &Path,
) -> Result<Parts, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    E: TemplateEngine,
{
    read_project(ports, project).map(|(parts, _)| parts)
}

/// The same, with the files that its package has.
fn read_project<F, D, W, E>(
    ports: &AuthorPorts<'_, F, D, W, E>,
    project: &Path,
) -> Result<(Parts, PackageFileList), CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    E: TemplateEngine,
{
    let file = at(project, PackagePath::MANIFEST);
    let text = ports.files.read(&file, PackageLimits::MANIFEST);
    let text = text.map_err(|error| match error {
        ReadError::NotFound => CheckError::NotFound,
        other => CheckError::Refused(Invalid::new(read_problems(&file, other))),
    })?;
    let bytes = text.len() as u64;
    let presentation = read_presentation(ports.files, project, bytes);
    let (mut contents, mut files, mut problems) = presentation.map_err(CheckError::Refused)?;
    files.extend(PackagePath::new(PackagePath::MANIFEST).ok().map(|path| {
        contents.keep(&path, FileRole::Manifest, text.clone());
        (path, text)
    }));
    let described = describe(ports.documents, &contents, project);
    let manifest = described.manifest.clone();
    problems.extend(describe_problems(described, &contents, project));
    let read = Unsealed {
        contents,
        manifest,
        problems,
    };
    parts(ports, project, read).map(|parts| (parts, files))
}

/// The parts of the theme at `folder` that was `read`.
fn parts<F, D, W, E>(
    ports: &AuthorPorts<'_, F, D, W, E>,
    folder: &Path,
    read: Unsealed,
) -> Result<Parts, CheckError>
where
    D: ConfigurationFiles,
    E: TemplateEngine,
{
    let Unsealed {
        contents,
        manifest,
        mut problems,
    } = read;
    let compiled = compile_templates(ports.templates, manifest.as_ref(), &contents, folder);
    problems.extend(compiled.problems);
    let whole = manifest.filter(|_| problems.is_empty());
    whole
        .and_then(|manifest| taken(ports.documents, folder, manifest, &contents))
        .ok_or_else(|| CheckError::Refused(Invalid::new(problems)))
}

/// What is in `contents`, which have no problem.
fn taken(
    documents: &impl ConfigurationFiles,
    folder: &Path,
    manifest: Manifest,
    contents: &Contents,
) -> Option<Parts> {
    let file = at(folder, PackagePath::MANIFEST);
    let written = contents.bytes(FileRole::Manifest).unwrap_or_default();
    let document = documents.parse(&file, written).ok();
    document
        .zip(contents.list().ok())
        .map(|(document, files)| Parts {
            folder: folder.to_owned(),
            manifest,
            document,
            templates: contents.templates().clone(),
            files,
            sizes: contents.sizes.clone(),
        })
}

/// Builds the project of a child theme at `project` into the package folder `out`, for `parent`: the manifest
/// that its author wrote, its templates, and its assets, all as they are, if the two make one theme. What does
/// not fit is told of the files of the project. Starts no other program, and never seals or signs.
///
/// Runs in the span `whisper.extension.build`, as [`super::build`] does, with the `language` `none`.
///
/// # Errors
///
/// [`BuildError::Invalid`] with every problem of the project, or of the two themes together, and
/// [`BuildError::Folder`].
pub fn build_child<F, D, W, E>(
    ports: &AuthorPorts<'_, F, D, W, E>,
    writer: &impl PackageFolder,
    (project, out): (&Path, &Path),
    parent: Option<&Parts>,
) -> Result<BuildReport, BuildError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    E: TemplateEngine,
{
    recorded(|span| {
        span.record("language", "none");
        let read = read_project(ports, project).map_err(|error| {
            BuildError::Invalid(match error {
                CheckError::Refused(invalid) => invalid,
                error => {
                    let file = at(project, PackagePath::MANIFEST);
                    let problem = Problem::new(error.code(), &file, error.to_string());
                    Invalid::one(problem)
                }
            })
        });
        let (child, files) = read?;
        let theme = match parent {
            Some(parent) => inherit(ports.templates, &child, parent),
            None => Err(without_parent(&child, &[])),
        };
        if child.manifest.parent.is_none() {
            return Err(BuildError::Invalid(no_parent(project)));
        }
        let theme = theme.map_err(|unfit| BuildError::Invalid(unfit.problems))?;
        writer.replace(out, &files).map_err(BuildError::Folder)?;
        Ok(BuildReport {
            package: out.to_path_buf(),
            language: None,
            manifest: child.manifest,
            module_bytes: None,
            presentation: files.len() - 1,
            notices: theme.notices.clone(),
            theme: Some(theme.without_templates()),
        })
    })
}

/// The refusal of the project at `project`, whose manifest is written by hand and names no parent.
fn no_parent(project: &Path) -> Invalid {
    let file = at(project, PackagePath::MANIFEST);
    let message = "the project has a manifest of its own, and names no `[parent]` in it";
    let problem = Problem::new(ProblemCode::NotAChild, &file, message);
    Invalid::one(problem.setting("parent").help(Some(
        "name the parent of the theme; if it has code of its own, delete this file: the build writes the \
         manifest"
            .to_owned(),
    )))
}
