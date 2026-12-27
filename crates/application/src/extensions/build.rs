//! Building the project of a plugin or a theme into its package folder: its settings, its module, the
//! manifest that the module's use of the host interface gives, and a theme's templates and assets
//! (specs/024-extension-sdk research R10, R11; specs/025-theme-runtime research R15).

use std::path::{Path, PathBuf};

use domain::extension::project::{Built, Language, ProjectSettings, SettingsProblem, compose};
use domain::extension::{
    ExtensionKind, HostInterface, Incompatible, Manifest, ModuleShape, PackagePath,
};
use domain::template::TemplateLanguage;

use super::check::{module_problems, parse_manifest};
use super::contents::{PackageFileList, read_presentation};
use super::requests::Wanted;
use super::templates::compile_templates;
use super::{
    FolderError, ModuleError, ModuleReader, Notice, PackageFiles, PackageFolder, Toolchain,
    ToolchainError,
};
use crate::configuration::walk::shown_up_to;
use crate::configuration::{ConfigurationFiles, Invalid, Problem, ProblemCode};
use crate::templates::TemplateEngine;
use crate::themes::ResolvedTheme;

/// What a build uses.
#[derive(Debug)]
pub struct BuildPorts<'a, T, D, W, F, P, E> {
    /// Reads and compiles projects.
    pub toolchain: &'a T,
    /// Parses the manifest that is written, as the check of packages does.
    pub documents: &'a D,
    /// Checks the module, as the host does.
    pub modules: &'a W,
    /// Writes the package folder.
    pub folder: &'a F,
    /// Reads the templates and the assets of a theme's project.
    pub files: &'a P,
    /// Compiles the templates, as the host does.
    pub templates: &'a E,
}

/// What a build wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildReport {
    /// The package folder.
    pub package: PathBuf,
    /// The project's language; `None` for a child theme, which has no code.
    pub language: Option<Language>,
    /// The manifest, as `extension.toml` has it.
    pub manifest: Manifest,
    /// The size of `module.wasm`, in bytes, if there is one.
    pub module_bytes: Option<usize>,
    /// How many templates and assets the package has.
    pub presentation: usize,
    /// What the project's author may want to know.
    pub notices: Vec<Notice>,
    /// A child theme and its parent as one theme.
    pub theme: Option<ResolvedTheme<()>>,
}

/// Why a project was not built. Nothing was written, unless the folder could not be written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BuildError {
    /// The project could not be read or compiled.
    #[error(transparent)]
    Toolchain(ToolchainError),
    /// Its settings, its module, or its manifest have problems, each with its code.
    #[error(transparent)]
    Invalid(Invalid),
    /// The package folder could not be written.
    #[error(transparent)]
    Folder(FolderError),
}

impl BuildError {
    /// The reason that the span `whisper.extension.build` records.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Toolchain(ToolchainError::NoProject { .. }) => "no-project",
            Self::Toolchain(ToolchainError::Missing { .. }) => "missing-tool",
            Self::Toolchain(ToolchainError::Failed { .. }) => "compile-failed",
            Self::Toolchain(ToolchainError::Refused { .. }) => "refused",
            Self::Invalid(invalid) => super::first_problem(invalid)
                .map_or("invalid-value", |problem| problem.code.as_str()),
            Self::Folder(FolderError::Occupied { .. }) => "occupied",
            Self::Folder(FolderError::Io { .. }) => "io",
        }
    }
}

/// Builds the project at `project` into the package folder `out`: reads its settings,
/// compiles it, checks the module as the host checks it, writes the manifest from what the module
/// uses, and replaces `extension.toml` and `module.wasm` in `out`, removing a list of files and a
/// signature that no longer fit. The templates and the assets of a theme are checked and compiled as
/// the host does, and the package gets them as they are. Never seals or signs.
///
/// Runs in the span `whisper.extension.build`, with the `language`, the `outcome`, `built` or
/// `refused`, and the `reason`, `none` or why.
///
/// # Errors
///
/// [`BuildError`].
pub fn build<T, D, W, F, P, E>(
    ports: &BuildPorts<'_, T, D, W, F, P, E>,
    project: &Path,
    out: &Path,
) -> Result<BuildReport, BuildError>
where
    T: Toolchain,
    D: ConfigurationFiles,
    W: ModuleReader,
    F: PackageFolder,
    P: PackageFiles,
    E: TemplateEngine,
{
    recorded(|span| {
        let toolchain = ports.toolchain;
        let language = toolchain.language(project).map_err(BuildError::Toolchain)?;
        span.record("language", language.as_str());
        let raw = toolchain
            .settings(project, language)
            .map_err(BuildError::Toolchain)?;
        let settings_file = project.join(language.settings_file());
        let settings = ProjectSettings::new(language, &raw)
            .map_err(|problems| settings_invalid(&settings_file, &problems))?;
        let built = toolchain
            .compile(project, language)
            .map_err(BuildError::Toolchain)?;
        let mut manifest = check(ports, &settings, &built, &settings_file, out)?;
        let (presentation, notices) = if manifest.kind == ExtensionKind::Theme {
            present(ports, project, &built, &mut manifest).map_err(BuildError::Invalid)?
        } else {
            (Vec::new(), Vec::new())
        };
        let text = manifest.to_toml();
        parse_manifest(
            ports.documents,
            &out.join(PackagePath::MANIFEST),
            text.as_bytes(),
        )
        .map_err(BuildError::Invalid)?;
        let files = [
            (PackagePath::MANIFEST, text.into_bytes()),
            (PackagePath::MODULE, built.module.clone()),
        ];
        let files: Vec<(PackagePath, Vec<u8>)> = files
            .into_iter()
            .filter_map(|(path, bytes)| PackagePath::new(path).ok().zip(Some(bytes)))
            .collect();
        let added = presentation.len();
        let files = [files, presentation].concat();
        ports
            .folder
            .replace(out, &files)
            .map_err(BuildError::Folder)?;
        Ok(BuildReport {
            package: out.to_path_buf(),
            language: Some(language),
            manifest,
            module_bytes: Some(built.module.len()),
            presentation: added,
            notices,
            theme: None,
        })
    })
}

/// What `build` gives, which runs in the span `whisper.extension.build`.
pub(super) fn recorded(
    build: impl FnOnce(&tracing::Span) -> Result<BuildReport, BuildError>,
) -> Result<BuildReport, BuildError> {
    let span = tracing::info_span!(
        "whisper.extension.build",
        language = tracing::field::Empty,
        outcome = tracing::field::Empty,
        reason = tracing::field::Empty,
    );
    let result = span.in_scope(|| build(&span));
    let (outcome, reason) = result.as_ref().map_or_else(
        |error: &BuildError| ("refused", error.reason()),
        |_| ("built", "none"),
    );
    span.record("outcome", outcome);
    span.record("reason", reason);
    result
}

/// The manifest of the module `built`, with `settings`, if the host would load the module with
/// it; the module's problems otherwise.
fn check<T, D, W, F, P, E>(
    ports: &BuildPorts<'_, T, D, W, F, P, E>,
    settings: &ProjectSettings,
    built: &Built,
    settings_file: &Path,
    out: &Path,
) -> Result<Manifest, BuildError>
where
    W: ModuleReader,
{
    let module_path = out.join(PackagePath::MODULE);
    let unchecked = Err(ModuleError::Invalid {
        offset: 0,
        reason: "it was not checked".to_owned(),
    });
    let checked = ports
        .modules
        .check(&[&built.module])
        .into_iter()
        .next()
        .unwrap_or(unchecked);
    let shape: ModuleShape = checked.map_err(|error| {
        BuildError::Invalid(Invalid::new(module_problems(
            &module_path,
            Err(error),
            &Wanted::default(),
        )))
    })?;
    let manifest = compose(settings, built, &shape)
        .map_err(|problems| settings_invalid(settings_file, &problems))?;
    let wanted = Wanted::of(&manifest);
    let mut problems = module_problems(&module_path, Ok(shape), &wanted);
    problems.extend(incompatible(&manifest, &module_path));
    if problems.is_empty() {
        Ok(manifest)
    } else {
        Err(BuildError::Invalid(Invalid::new(problems)))
    }
}

/// The templates and the assets of the theme at `project`, with what there is to know of them, which its `manifest` then names the language
/// of, if the host would accept them; their problems otherwise.
fn present<T, D, W, F, P, E>(
    ports: &BuildPorts<'_, T, D, W, F, P, E>,
    project: &Path,
    built: &Built,
    manifest: &mut Manifest,
) -> Result<(PackageFileList, Vec<Notice>), Invalid>
where
    P: PackageFiles,
    E: TemplateEngine,
{
    let others = u64::try_from(built.module.len()).unwrap_or(u64::MAX);
    let (contents, files, mut problems) = read_presentation(ports.files, project, others)?;
    if !contents.templates().is_empty() {
        manifest.template_language = Some(TemplateLanguage::Jinja);
    }
    let compiled = compile_templates(ports.templates, Some(manifest), &contents, project);
    problems.extend(compiled.problems);
    if !compiled.later.is_empty() {
        manifest.host = manifest.host.with_discovery();
    }
    if problems.is_empty() {
        Ok((files, compiled.notices))
    } else {
        Err(Invalid::new(problems))
    }
}

/// The problem that the SDK of the module at `path` works with no host interface of this version
/// of WhisperCMS, if it does not.
pub(super) fn incompatible(manifest: &Manifest, path: &Path) -> Option<Problem> {
    let offered = HostInterface::CURRENT;
    manifest.host.check(&offered).err().map(|incompatible| {
        let help = match incompatible {
            Incompatible::WhisperTooOld => {
                "update WhisperCMS, or use a version of the SDK made for this one"
            }
            Incompatible::ExtensionTooOld => {
                "update the SDK to one made for this version of WhisperCMS"
            }
        };
        Problem::new(
            ProblemCode::IncompatibleHost,
            path,
            format!(
                "the SDK works with the host interface {}, and this version of WhisperCMS has \
                 {offered}",
                manifest.host
            ),
        )
        .setting("host_interface")
        .help(Some(help.to_owned()))
    })
}

/// The codes that settings problems have.
const SETTINGS_CODES: [ProblemCode; 7] = [
    ProblemCode::MissingSetting,
    ProblemCode::CredentialInAddress,
    ProblemCode::UnknownCapability,
    ProblemCode::UnknownSetting,
    ProblemCode::PluginTemplates,
    ProblemCode::PluginAccepts,
    ProblemCode::InvalidValue,
];

/// The settings `problems` of the project file `file`, as problems with their manifest codes.
fn settings_invalid(file: &Path, problems: &[SettingsProblem]) -> BuildError {
    let all = problems.iter().map(|problem| {
        let code = SETTINGS_CODES
            .into_iter()
            .find(|code| code.as_str() == problem.code())
            .unwrap_or(ProblemCode::InvalidValue);
        // The message may quote what the project's files say.
        let message = shown_up_to(&problem.to_string(), usize::MAX);
        Problem::new(code, file, message).setting(problem.source())
    });
    BuildError::Invalid(Invalid::new(all.collect()))
}
