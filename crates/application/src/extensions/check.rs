//! The one check of an extension package (specs/020-extension-packages research R9).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use domain::extension::{
    Capability, Digest, ExtensionKind, FileList, FileRole, HostInterface, HostRequirement,
    Incompatible, Manifest, ModuleShape, PackageFingerprint, PackagePath,
};
use domain::policy::{ExtensionId, KeyFingerprint, PolicySet, SigningKey};
use domain::proposal::AcceptanceRule;
use domain::theme::Routes;
use tracing::Span;

use super::contents::{Contents, at, changed, limit, read_contents, read_list};
use super::manifest::{ManifestRead, read_manifest};
use super::requests::{OF_ENDPOINTS, OF_EVENTS, OF_OUTCOMES, Wanted, misuses};
use super::settings::SiteSettings;
use super::templates::compile_templates;
use super::{ModuleError, ModuleReader, Notice, PackageFiles};
use crate::configuration::load::read_problems;
use crate::configuration::walk::shown_up_to;
use crate::configuration::{ConfigurationFiles, Invalid, Position, Problem, ProblemCode};
use crate::repository::{SignatureVerifier, SignedContent};
use crate::telemetry::catalogue::{EXTENSION_CHECK_DURATION, EXTENSION_CHECKS};
use crate::telemetry::{Label, Metrics};
use crate::templates::TemplateEngine;

/// What checking a package needs.
#[derive(Debug)]
pub struct CheckPorts<'a, F, D, V, W, M, E> {
    /// Reads the packages.
    pub files: &'a F,
    /// Parses their manifests.
    pub documents: &'a D,
    /// Verifies their signatures.
    pub verifier: &'a V,
    /// Checks their modules.
    pub modules: &'a W,
    /// Where checks are counted.
    pub metrics: &'a M,
    /// Compiles the templates of themes.
    pub templates: &'a E,
    /// Where the site keeps the settings of its extensions. Without a site there are none to check, and
    /// an extension that is loaded gets none.
    pub settings: Option<SiteSettings<'a>>,
}

/// What a package is checked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// To tell whether it is good.
    Validate,
    /// To seal it.
    Seal,
    /// To install it.
    Install,
    /// To load it.
    Load,
}

impl Operation {
    /// The name in metrics and spans.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Validate => "validate",
            Self::Seal => "seal",
            Self::Install => "install",
            Self::Load => "load",
        }
    }
}

/// Why a package was not accepted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CheckError {
    /// There is no folder.
    #[error("the folder does not exist")]
    NotFound,
    /// The folder cannot be read.
    #[error("the folder cannot be read: {reason}")]
    Unreadable {
        /// Why.
        reason: String,
    },
    /// The package is refused, with every problem that was found.
    #[error("{}", .0.summary("the package"))]
    Refused(Invalid),
}

impl CheckError {
    /// The code of the problem that counts as the reason: the first in the order of the checks.
    #[must_use]
    pub fn code(&self) -> ProblemCode {
        match self {
            Self::NotFound => ProblemCode::NotFound,
            Self::Unreadable { .. } => ProblemCode::Unreadable,
            Self::Refused(invalid) => {
                first_problem(invalid).map_or(ProblemCode::Unreadable, |problem| problem.code)
            }
        }
    }
}

/// The problems of entries, contents, and signature, in the order of the checks.
const BEFORE_MANIFEST: [ProblemCode; 15] = [
    ProblemCode::TooManyFiles,
    ProblemCode::IsLink,
    ProblemCode::UnexpectedFile,
    ProblemCode::Unreadable,
    ProblemCode::BadFileName,
    ProblemCode::DuplicatePath,
    ProblemCode::TooLarge,
    ProblemCode::MissingFile,
    ProblemCode::BadFileList,
    ProblemCode::ChangedFile,
    ProblemCode::UnlistedFile,
    ProblemCode::Unsigned,
    ProblemCode::BadSignature,
    ProblemCode::UnknownPublisher,
    ProblemCode::UntrustedKey,
];

/// The problems after those of the manifest, in the order of the checks.
const AFTER_MANIFEST: [ProblemCode; 41] = [
    ProblemCode::WrongPlace,
    ProblemCode::IncompatibleHost,
    ProblemCode::ParentNotInstalled,
    ProblemCode::ParentRefused,
    ProblemCode::ParentNotATheme,
    ProblemCode::ParentHasParent,
    ProblemCode::ParentVersion,
    ProblemCode::CaseDiffers,
    ProblemCode::SettingTaken,
    ProblemCode::ChildWithCode,
    ProblemCode::AssetType,
    ProblemCode::TemplateNotHtml,
    ProblemCode::FeedTemplate,
    ProblemCode::HierarchyWithoutIndex,
    ProblemCode::OfferWithoutTemplate,
    ProblemCode::TemplateTooMany,
    ProblemCode::TemplateTooLarge,
    ProblemCode::TemplateEncoding,
    ProblemCode::TemplateSyntax,
    ProblemCode::TemplateUnknownTag,
    ProblemCode::TemplateUnsafeOutput,
    ProblemCode::TemplateMissing,
    ProblemCode::TemplateAssetMissing,
    ProblemCode::TemplateCircle,
    ProblemCode::TemplateTooDeep,
    ProblemCode::TemplateBlockTwice,
    ProblemCode::TemplateUnsafePlace,
    ProblemCode::TemplateBranches,
    ProblemCode::ModuleIsComponent,
    ProblemCode::BadModule,
    ProblemCode::StartSection,
    ProblemCode::MemoryTooLarge,
    ProblemCode::TooComplex,
    ProblemCode::UnknownImport,
    ProblemCode::WrongImportType,
    ProblemCode::CapabilityNotRequested,
    ProblemCode::UnknownEntryPoint,
    ProblemCode::NoMemory,
    ProblemCode::PluginWithPresentation,
    ProblemCode::CapabilityNotGranted,
    ProblemCode::FailedStart,
];

/// The problem of a refused package that counts as the reason: the first in the order of the checks,
/// whatever file it is in.
#[must_use]
pub fn first_problem(invalid: &Invalid) -> Option<&Problem> {
    let rank = |code: ProblemCode| {
        let place = |codes: &[ProblemCode]| codes.iter().position(|other| *other == code);
        place(&BEFORE_MANIFEST).map_or_else(
            || (1, place(&AFTER_MANIFEST).map_or(0, |place| place + 1)),
            |place| (0, place),
        )
    };
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .min_by_key(|problem| rank(problem.code))
}

/// Whether the key that signed a package is one that a site trusts its publisher to have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trust {
    /// The policy gives the key to the publisher.
    Trusted,
    /// No policy was asked.
    NotChecked,
}

/// A package that passed every check. Only a check makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedPackage {
    manifest: Manifest,
    files: FileList,
    signer: KeyFingerprint,
    signature: Digest,
    trust: Trust,
    size: u64,
    sizes: BTreeMap<PackagePath, u64>,
    notices: Vec<Notice>,
    never_named: Vec<&'static str>,
}

impl CheckedPackage {
    /// Who and what the extension is.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The files that were checked, without the list and the signature.
    #[must_use]
    pub const fn files(&self) -> &FileList {
        &self.files
    }

    /// Identifies the package.
    #[must_use]
    pub fn fingerprint(&self) -> PackageFingerprint {
        self.files.fingerprint()
    }

    /// The key that signed it.
    #[must_use]
    pub const fn signer(&self) -> &KeyFingerprint {
        &self.signer
    }

    /// Whether the key is trusted.
    #[must_use]
    pub const fn trust(&self) -> Trust {
        self.trust
    }

    /// The bytes of the files together, without the list and the signature.
    #[must_use]
    pub const fn size(&self) -> u64 {
        self.size
    }

    /// The bytes of each of these files.
    pub(crate) const fn sizes(&self) -> &BTreeMap<PackagePath, u64> {
        &self.sizes
    }

    /// What its author may want to know, though nothing is wrong.
    #[must_use]
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// The lists of media of an item, `gallery` and `attachments`, that none of its templates names; none of them
    /// without templates, as nobody can see what its code reads.
    #[must_use]
    pub fn never_named(&self) -> &[&'static str] {
        &self.never_named
    }

    /// Whether `other` is the same package, with the same signature.
    #[must_use]
    pub fn is_same_as(&self, other: &Self) -> bool {
        (&self.files, self.signature) == (&other.files, other.signature)
    }

    /// The digest that every file of the package must have, the list and the signature among them.
    pub(super) fn digests(&self) -> Vec<(PackagePath, Digest)> {
        let more = [
            (PackagePath::LIST, Digest::of(self.files.text().as_bytes())),
            (PackagePath::SIGNATURE, self.signature),
        ];
        let more = more
            .into_iter()
            .filter_map(|(path, digest)| PackagePath::new(path).ok().zip(Some(digest)));
        self.files.iter().cloned().chain(more).collect()
    }

    /// The file at `path` of the package at `folder`, exactly as it was checked.
    ///
    /// # Errors
    ///
    /// [`CheckError::Refused`] with `changed-file` when it is no longer what was checked, and with
    /// `unlisted-file` when the package has no such file.
    pub fn read(
        &self,
        files: &impl PackageFiles,
        folder: &Path,
        path: &PackagePath,
    ) -> Result<Vec<u8>, CheckError> {
        let refused = |problem| CheckError::Refused(Invalid::one(problem));
        let others = || {
            let mut all = self.digests().into_iter();
            all.find_map(|(other, digest)| (other == *path).then_some(digest))
        };
        let digest = self.files.digest(path).copied().or_else(others);
        let digest = digest.ok_or_else(|| {
            refused(Problem::new(
                ProblemCode::UnlistedFile,
                &at(folder, path.as_str()),
                "the package has no such file",
            ))
        })?;
        path.role()
            .and_then(|role| files.read(&at(folder, path.as_str()), limit(role)).ok())
            .filter(|bytes| Digest::of(bytes) == digest)
            .ok_or_else(|| refused(changed(folder, path)))
    }
}

/// Checks the package at `folder` completely: its files, their list, the signature over it, the
/// manifest, the host interface it requires, and its module. `expected` is the extension whose place
/// `folder` is, if it is one. `publishers` is the policy that decides whether the key is trusted;
/// without one, that is not checked. Nothing of the package is run.
///
/// Runs in the span `whisper.extension.check`, and counts the outcome for `operation`.
///
/// # Errors
///
/// [`CheckError`]; a package is refused with every problem that can be found.
pub fn check_package<F, D, V, W, M, E>(
    ports: &CheckPorts<'_, F, D, V, W, M, E>,
    folder: &Path,
    expected: Option<&ExtensionId>,
    publishers: Option<&PolicySet>,
    operation: Operation,
) -> Result<CheckedPackage, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
    E: TemplateEngine,
{
    let watch = Watch::start(operation, folder);
    let result = watch.span.in_scope(|| {
        prepare(ports, folder, expected, publishers)
            .and_then(|prepared| prepared.finish(ports.modules))
    });
    watch.stop(ports.metrics, result.as_ref().err());
    result
}

/// The span and the time of one check.
#[derive(Debug)]
pub(super) struct Watch {
    pub(super) span: Span,
    operation: Operation,
    started: Instant,
}

impl Watch {
    /// Begins to watch the check of the package at `folder`.
    pub(super) fn start(operation: Operation, folder: &Path) -> Self {
        Self {
            span: tracing::info_span!(
                "whisper.extension.check",
                operation = operation.as_str(),
                folder = shown_up_to(&folder.to_string_lossy(), usize::MAX),
                outcome = tracing::field::Empty,
                reason = tracing::field::Empty,
                settings = tracing::field::Empty,
            ),
            operation,
            started: Instant::now(),
        }
    }

    /// Counts the check, which ended with `error` or without one.
    pub(super) fn stop(self, metrics: &impl Metrics, error: Option<&CheckError>) {
        let outcome = if error.is_some() {
            "refused"
        } else {
            "accepted"
        };
        let reason = error.map_or("none", |error| error.code().as_str());
        self.span.record("outcome", outcome);
        self.span.record("reason", reason);
        let operation = Label::new("operation", self.operation.as_str());
        metrics.add(
            &EXTENSION_CHECKS,
            1,
            &[
                operation,
                Label::new("outcome", outcome),
                Label::new("reason", reason),
            ],
        );
        metrics.record(
            &EXTENSION_CHECK_DURATION,
            self.started.elapsed().as_secs_f64(),
            &[operation],
        );
    }
}

/// A package that was checked but for its module, whose bytes are still there, with the compiled
/// templates `T` of a theme.
#[derive(Debug)]
pub(super) struct Prepared<T> {
    /// The module, if it could be read.
    pub(super) module: Option<Vec<u8>>,
    /// The compiled templates of a theme that has them.
    pub(super) templates: Option<T>,
    notices: Vec<Notice>,
    never_named: Vec<&'static str>,
    module_path: std::path::PathBuf,
    wanted: Wanted,
    problems: Vec<Problem>,
    manifest: Option<Manifest>,
    files: Option<FileList>,
    signer: Option<(KeyFingerprint, Digest)>,
    trust: Trust,
    size: u64,
    sizes: BTreeMap<PackagePath, u64>,
}

impl<T> Prepared<T> {
    /// Checks the module with `modules`, and concludes.
    pub(super) fn finish(self, modules: &impl ModuleReader) -> Result<CheckedPackage, CheckError> {
        let found = self
            .module
            .as_deref()
            .and_then(|module| modules.check(&[module]).pop());
        self.conclude(found)
    }

    /// The package, if it has no problem, and `module` is what checking its module gave.
    pub(super) fn conclude(
        mut self,
        module: Option<Result<ModuleShape, ModuleError>>,
    ) -> Result<CheckedPackage, CheckError> {
        let is_child = |manifest: &Manifest| manifest.parent.is_some();
        let checked = module.is_some() || self.manifest.as_ref().is_some_and(is_child);
        if let Some(module) = module {
            self.problems
                .extend(module_problems(&self.module_path, module, &self.wanted));
        }
        let whole = self
            .manifest
            .zip(self.files)
            .zip(self.signer)
            .filter(|_| self.problems.is_empty() && checked);
        let Some(((manifest, files), (signer, signature))) = whole else {
            return Err(CheckError::Refused(Invalid::new(self.problems)));
        };
        Ok(CheckedPackage {
            manifest,
            files,
            signer,
            signature,
            trust: self.trust,
            size: self.size,
            sizes: self.sizes,
            notices: self.notices,
            never_named: self.never_named,
        })
    }
}

/// The most characters of what is wrong with a module that are shown.
const MODULE_REASON: usize = 300;

/// The problems of the module at `path`, if checking it gave `module`, and the manifest asks for
/// what is `wanted`.
pub(super) fn module_problems(
    path: &Path,
    module: Result<ModuleShape, ModuleError>,
    wanted: &Wanted,
) -> Vec<Problem> {
    module.map_or_else(
        |error| vec![refused_module(path, &error)],
        |shape| {
            let handlers = [
                (&OF_EVENTS, wanted.handles),
                (&OF_ENDPOINTS, wanted.answers),
                (&OF_OUTCOMES, wanted.calls),
            ];
            let handlers = handlers
                .into_iter()
                .filter_map(|(handler, wanted)| handler.unmatched(path, &shape, wanted?));
            let mut problems = misuses(path, &shape, wanted.kind, wanted.requests.as_ref());
            problems.extend(handlers);
            problems
        },
    )
}

/// The problem of the module at `path` that is refused with `error`.
fn refused_module(path: &Path, error: &ModuleError) -> Problem {
    let (code, help) = match error {
        ModuleError::Component => (
            ProblemCode::ModuleIsComponent,
            "build the extension as a core module, for example for the target \
             `wasm32-unknown-unknown`",
        ),
        ModuleError::Invalid { .. } => (
            ProblemCode::BadModule,
            "build the extension again as a core module of WebAssembly 2.0, without vector \
             instructions (`simd128`), and without later proposals such as threads or exceptions",
        ),
        ModuleError::StartSection => (
            ProblemCode::StartSection,
            "export the function as `whispercms_start` instead, which the host calls once when a \
             server starts",
        ),
        ModuleError::MemoryTooLarge { .. } => (
            ProblemCode::MemoryTooLarge,
            "lower the memory that the module begins with, for example with the linker's option \
             `--initial-memory`",
        ),
        ModuleError::TooComplex { .. } => (
            ProblemCode::TooComplex,
            "make the module smaller, or split very large functions",
        ),
    };
    // The reason may quote names from the module.
    let reason = shown_up_to(&error.to_string(), MODULE_REASON);
    Problem::new(code, path, format!("the module is refused: {reason}")).help(Some(help.to_owned()))
}

/// Checks everything of the package at `folder` but its module.
pub(super) fn prepare<F, D, V, W, M, E>(
    ports: &CheckPorts<'_, F, D, V, W, M, E>,
    folder: &Path,
    expected: Option<&ExtensionId>,
    publishers: Option<&PolicySet>,
) -> Result<Prepared<E::Templates>, CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    E: TemplateEngine,
{
    let (mut contents, mut problems) = read_contents(ports.files, folder)?;
    let described = describe(ports.documents, &contents, folder);
    problems.extend(contents.module_problem(folder, described.child));
    let files = listed(&contents, folder, &mut problems);
    let key = signed(ports.verifier, &contents, folder, &mut problems);
    if let (Some(key), Some(policy), Some((id, position))) = (&key, publishers, &described.id) {
        problems.extend(distrust(policy, id, *position, key, folder));
    }
    let id = described.id.as_ref();
    let misplaced = id
        .zip(expected)
        .filter(|((id, _), expected)| id != *expected);
    problems.extend(misplaced.map(|((id, position), expected)| {
        Problem::new(
            ProblemCode::WrongPlace,
            &at(folder, PackagePath::MANIFEST),
            format!("this is the extension `{id}`, in the folder that belongs to `{expected}`"),
        )
        .at(*position)
        .setting("id")
        .help(Some(
            "install extensions with `whisper extension install`, which puts each in its folder"
                .to_owned(),
        ))
    }));
    let manifest = described.manifest.clone();
    let wanted = Wanted {
        kind: described.kind,
        requests: described.requests.clone(),
        handles: described.handles,
        answers: described.answers,
        calls: described.calls,
    };
    problems.extend(describe_problems(described, &contents, folder));
    let compiled = compile_templates(ports.templates, manifest.as_ref(), &contents, folder);
    problems.extend(compiled.problems);
    let signature = contents.bytes(FileRole::Signature).map(Digest::of);
    Ok(Prepared {
        module: contents.take_module(),
        templates: compiled.templates,
        notices: [compiled.notices, compiled.later].concat(),
        never_named: compiled.never_named,
        module_path: at(folder, PackagePath::MODULE),
        wanted,
        problems,
        manifest,
        files,
        signer: key.map(|key| key.fingerprint().clone()).zip(signature),
        trust: publishers.map_or(Trust::NotChecked, |_| Trust::Trusted),
        size: contents.size,
        sizes: contents.sizes,
    })
}

/// The package's list, and the problems between it and its files. A package that has neither a list
/// nor a signature is only unsigned.
fn listed(contents: &Contents, folder: &Path, problems: &mut Vec<Problem>) -> Option<FileList> {
    if let Some(bytes) = contents.bytes(FileRole::List) {
        match read_list(folder, bytes) {
            Ok(list) => {
                problems.extend(contents.compare(folder, &list));
                Some(list)
            }
            Err(problem) => {
                problems.push(*problem);
                None
            }
        }
    } else {
        if contents.has(PackagePath::SIGNATURE) && !contents.has(PackagePath::LIST) {
            problems.push(
                Problem::new(
                    ProblemCode::MissingFile,
                    &at(folder, PackagePath::LIST),
                    "the package has a signature, but not the list of files that it signs",
                )
                .help(Some(
                    "get the package again from its publisher; if you are the publisher, seal it \
                     with `whisper extension seal` and sign it"
                        .to_owned(),
                )),
            );
        }
        None
    }
}

/// The key that signed the package's list, or the problem that there is none.
fn signed(
    verifier: &impl SignatureVerifier,
    contents: &Contents,
    folder: &Path,
    problems: &mut Vec<Problem>,
) -> Option<SigningKey> {
    let file = at(folder, PackagePath::SIGNATURE);
    let Some(signature) = contents.bytes(FileRole::Signature) else {
        if !contents.has(PackagePath::SIGNATURE) {
            problems.push(
                Problem::new(
                    ProblemCode::Unsigned,
                    &file,
                    "the package is not signed",
                )
                .help(Some(
                    "ask its publisher for a signed package; if you are the publisher, run `whisper \
                     extension seal` and then the line that it shows"
                        .to_owned(),
                )),
            );
        }
        return None;
    };
    let list = contents.bytes(FileRole::List)?;
    verifier
        .verify(SignedContent::ExtensionPackage, signature, list)
        .map_err(|error| {
            problems.push(
                Problem::new(
                    ProblemCode::BadSignature,
                    &file,
                    format!("the signature is {error}"),
                )
                .help(Some(
                    "get the package again from its publisher; if you are the publisher, sign it \
                     again with the line that `whisper extension seal` shows"
                        .to_owned(),
                )),
            );
        })
        .ok()
}

/// The manifest of the package at `folder`, as far as it can be read.
pub(super) fn describe(
    documents: &impl ConfigurationFiles,
    contents: &Contents,
    folder: &Path,
) -> ManifestRead {
    contents
        .bytes(FileRole::Manifest)
        .map_or_else(ManifestRead::default, |bytes| {
            read_bytes(documents, &at(folder, PackagePath::MANIFEST), bytes)
        })
}

/// The manifest `bytes`, read from `path`, as far as they can be read.
fn read_bytes(documents: &impl ConfigurationFiles, path: &Path, bytes: &[u8]) -> ManifestRead {
    match documents.parse(path, bytes) {
        Ok(file) => read_manifest(&file),
        Err(error) => ManifestRead {
            problems: read_problems(path, error),
            ..ManifestRead::default()
        },
    }
}

/// Reads the manifest `bytes` of `path` as the check of packages reads `extension.toml`: its
/// schema, and every value. What it says is not compared with a package.
///
/// # Errors
///
/// [`Invalid`] with every problem of the manifest.
pub fn parse_manifest(
    documents: &impl ConfigurationFiles,
    path: &Path,
    bytes: &[u8],
) -> Result<Manifest, Invalid> {
    let read = read_bytes(documents, path, bytes);
    read.manifest.ok_or_else(|| Invalid::new(read.problems))
}

/// The problem of a manifest that says something which came with a later host interface than the `host` that it
/// names, in the package in `folder`.
fn too_early(
    manifest: Option<&Manifest>,
    host: Option<&(HostRequirement, Position)>,
    folder: &Path,
) -> Option<Problem> {
    let routes = manifest.into_iter().flat_map(|manifest| &manifest.routes);
    let says =
        { manifest.into_iter() }.any(|manifest| manifest.accepts.of_feeds().next().is_some());
    let feeds = says || { routes.flat_map(Routes::all) }.any(|route| route.target.is_feed());
    let chooses = { manifest.into_iter() }.any(|manifest| manifest.templates.is_used());
    let parent = (
        "has a parent, which came with host interface 0.3.10",
        HostRequirement::with_parent as _,
    );
    let child = { manifest.into_iter() }.any(|manifest| manifest.parent.is_some());
    let templates = (
        "says something about its templates, which came with host interface 0.3.9",
        HostRequirement::with_templates as _,
    );
    let feeds = feeds.then_some((
            "has a route for feeds or says what it accepts for them, which came with host interface 0.3.8",
            HostRequirement::with_feeds as _,
        ));
    let places =
        { manifest.into_iter() }.any(|manifest| !manifest.templates.locations.all().is_empty());
    let accepts = { manifest.into_iter() }.flat_map(|manifest| manifest.accepts.of_pages());
    let accepts: Vec<_> = accepts.map(|(rule, _)| rule).collect();
    let places = places || accepts.contains(&AcceptanceRule::Menus);
    let menus: (_, fn(&HostRequirement) -> HostRequirement) = (
        "declares locations for menus or says whether plugins may add to them, which came with host interface 0.3.11",
        HostRequirement::with_menus,
    );
    let regions =
        { manifest.into_iter() }.any(|manifest| !manifest.templates.regions.all().is_empty());
    let regions = regions || accepts.contains(&AcceptanceRule::Widgets);
    let offers = { manifest.into_iter() }.any(|manifest| !manifest.widgets.all().is_empty());
    let widgets: (_, fn(&HostRequirement) -> HostRequirement) = (
        if offers {
            "offers widgets, which came with host interface 0.3.12"
        } else {
            "declares regions for widgets or says whether plugins may give them, which came with host interface 0.3.12"
        },
        HostRequirement::with_widgets,
    );
    let has = { manifest.into_iter() }.any(|manifest| !manifest.components.is_empty());
    let components: (_, fn(&HostRequirement) -> HostRequirement) = (
        "has components, which came with host interface 0.3.13",
        HostRequirement::with_components,
    );
    let provides = { manifest.into_iter() }.any(|manifest| manifest.media.is_some());
    let media: (_, fn(&HostRequirement) -> HostRequirement) = (
        "provides media, which came with host interface 0.3.14",
        HostRequirement::with_media,
    );
    let requests = |capability| {
        { manifest.into_iter() }.any(|manifest| manifest.capabilities.contains_key(&capability))
    };
    let plugin = { manifest.into_iter() }.any(|manifest| manifest.kind == ExtensionKind::Plugin);
    let reads = plugin && requests(Capability::ReadContent);
    let guides = requests(Capability::GuideCrawlers);
    let content: (_, fn(&HostRequirement) -> HostRequirement) = (
        if guides {
            "guides crawlers, which came with host interface 0.3.15"
        } else {
            "reads published content, which plugins can since host interface 0.3.15"
        },
        HostRequirement::with_discovery,
    );
    let follows = requests(Capability::FollowContent);
    let changes: (_, fn(&HostRequirement) -> HostRequirement) = (
        "follows changes of content, which came with host interface 0.3.16",
        HostRequirement::with_changes,
    );
    let needs = follows
        .then_some(changes)
        .or((reads || guides).then_some(content))
        .or(provides.then_some(media))
        .or(has.then_some(components))
        .or((regions || offers).then_some(widgets))
        .or(places.then_some(menus));
    let needs = needs.or(child.then_some(parent));
    let needs = needs.or(chooses.then_some(templates)).or(feeds);
    let what = match manifest.map(|manifest| manifest.kind) {
        Some(ExtensionKind::Plugin) => "plugin",
        _ => "theme",
    };
    let early = host.zip(needs);
    let early = early.and_then(|((range, position), (why, since))| {
        let needed = Some(since(range)).filter(|needed| needed != range)?;
        Some((range, *position, why, needed))
    });
    early.map(|(range, position, why, needed)| {
        Problem::new(
            ProblemCode::IncompatibleHost,
            &at(folder, PackagePath::MANIFEST),
            format!("the {what} {why}, but `host_interface` is {range}"),
        )
        .at(position)
        .setting("host_interface")
        .help(Some(format!("write `host_interface = \"{needed}\"`")))
    })
}

/// The problems of the manifest, and of what it says.
pub(super) fn describe_problems(
    described: ManifestRead,
    contents: &Contents,
    folder: &Path,
) -> Vec<Problem> {
    let ManifestRead {
        kind,
        host,
        manifest,
        mut problems,
        ..
    } = described;
    problems.extend(too_early(manifest.as_ref(), host.as_ref(), folder));
    let offered = HostInterface::CURRENT;
    let refused = host.and_then(|(range, position)| {
        range
            .check(&offered)
            .err()
            .map(|incompatible| (range, position, incompatible))
    });
    problems.extend(refused.map(|(range, position, incompatible)| {
        let help = match incompatible {
            Incompatible::WhisperTooOld => {
                "update WhisperCMS, or use an older version of the extension"
            }
            Incompatible::ExtensionTooOld => {
                "use a newer version of the extension, made for this version of WhisperCMS"
            }
        };
        Problem::new(
            ProblemCode::IncompatibleHost,
            &at(folder, PackagePath::MANIFEST),
            format!(
                "the extension requires the host interface {range}, and this version of WhisperCMS \
                 has {offered}"
            ),
        )
        .at(position)
        .setting("host_interface")
        .help(Some(help.to_owned()))
    }));
    let presentation = contents
        .presentation()
        .filter(|_| kind == Some(ExtensionKind::Plugin));
    problems.extend(presentation.map(|path| {
        Problem::new(
            ProblemCode::PluginWithPresentation,
            &at(folder, path.as_str()),
            "a plugin must not have templates or assets; only a theme presents the site",
        )
        .help(Some(
            "delete `templates/` and `assets/`, or make it a theme with `kind = \"theme\"`"
                .to_owned(),
        ))
    }));
    problems
}

/// The problem that `policy` does not give `key` to the publisher of the extension `id`, which the
/// manifest of the package at `folder` names at `position`.
fn distrust(
    policy: &PolicySet,
    id: &ExtensionId,
    position: Position,
    key: &SigningKey,
    folder: &Path,
) -> Option<Problem> {
    let publisher = id.publisher();
    let compare = format!(
        "the package was signed by {}. Compare this with the fingerprint that the publisher gives \
         in a place you trust.",
        key.fingerprint()
    );
    match policy.publisher(publisher) {
        Some(known) if known.signs_with(key.fingerprint()) => None,
        Some(_) => Some(
            Problem::new(
                ProblemCode::UntrustedKey,
                &at(folder, PackagePath::SIGNATURE),
                format!(
                    "the package is signed with a key that is not one of those that the policy of \
                     this site gives to `{publisher}`"
                ),
            )
            .help(Some(format!(
                "{compare} If it is the same, the publisher has a new key: add this to `keys` of \
                 `[publishers.{publisher}]` in the policy, and try again:\n\n\"{key}\""
            ))),
        ),
        None => {
            let head = if policy.publishers().next().is_none() {
                "schema = 1\nkind = \"publishers\"\n\n"
            } else {
                ""
            };
            Some(
                Problem::new(
                    ProblemCode::UnknownPublisher,
                    &at(folder, PackagePath::MANIFEST),
                    format!("the policy of this site does not trust the publisher `{publisher}`"),
                )
                .at(position)
                .setting("id")
                .help(Some(format!(
                    "{compare} If it is the same, add this to policy/publishers.toml, and try \
                     again:\n\n{head}[publishers.{publisher}]\nkeys = [\"{key}\"]"
                ))),
            )
        }
    }
}
