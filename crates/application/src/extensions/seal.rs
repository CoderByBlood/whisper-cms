//! Sealing a package: writing the list of its files for its publisher to sign
//! (specs/020-extension-packages research R3).

use std::path::Path;

use domain::extension::{FileList, FileRole, Manifest, PackagePath};
use domain::theme::Assets;

use super::check::{Watch, describe, describe_problems, module_problems};
use super::contents::{Contents, at, read_contents};
use super::requests::Wanted;
use super::templates::compile_templates;
use super::{CheckError, CheckPorts, ModuleReader, Operation, PackageFiles, PackageSeal};
use crate::configuration::{ConfigurationFiles, Invalid, Problem, WriteError};
use crate::repository::{SignatureVerifier, SignedContent};
use crate::telemetry::Metrics;
use crate::templates::TemplateEngine;

/// What sealing did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SealOutcome {
    /// The list was written; there was no signature.
    Sealed,
    /// The list was written, and a signature removed that did not fit it.
    SignatureRemoved,
    /// The package was sealed and signed already, and nothing was written.
    AlreadySigned,
}

/// A sealed package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    /// What was done.
    pub outcome: SealOutcome,
    /// The list.
    pub list: FileList,
}

/// Why a package was not sealed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SealError {
    /// The package has problems. Nothing was written.
    #[error(transparent)]
    Check(CheckError),
    /// The list could not be written. The folder has no signature that does not fit it.
    #[error(transparent)]
    Write(WriteError),
}

/// Checks the package at `folder` as [`super::check_package`] does, but for its list and its
/// signature. Only if there is no problem, writes the list with `writer`, and removes a signature
/// that does not fit it; one that fits stays, and then nothing is written. Never asks for a private
/// key.
///
/// # Errors
///
/// [`SealError`].
pub fn seal_package<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    writer: &impl PackageSeal,
    folder: &Path,
) -> Result<Sealed, SealError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
    M: Metrics,
{
    let watch = Watch::start(Operation::Seal, folder);
    let checked = watch.span.in_scope(|| check(ports, folder));
    watch.stop(ports.metrics, checked.as_ref().err());
    let (list, signature) = checked.map_err(SealError::Check)?;
    let outcome = match signature {
        Signature::Fits => SealOutcome::AlreadySigned,
        Signature::DoesNotFit => SealOutcome::SignatureRemoved,
        Signature::None => SealOutcome::Sealed,
    };
    if outcome != SealOutcome::AlreadySigned {
        writer.seal(folder, &list).map_err(SealError::Write)?;
    }
    Ok(Sealed { outcome, list })
}

/// The signature that a package has before it is sealed.
enum Signature {
    Fits,
    DoesNotFit,
    None,
}

/// The package at `folder` before it is sealed: what it holds, its manifest, and every problem but
/// those of its list and signature.
pub(super) struct Unsealed {
    pub(super) contents: Contents,
    pub(super) manifest: Option<Manifest>,
    pub(super) problems: Vec<Problem>,
}

/// Reads and checks the package at `folder` as it is before sealing.
pub(super) fn unsealed(
    (files, documents, modules): (
        &impl PackageFiles,
        &impl ConfigurationFiles,
        &impl ModuleReader,
    ),
    folder: &Path,
) -> Result<Unsealed, CheckError> {
    let (mut contents, mut problems) = read_contents(files, folder)?;
    let described = describe(documents, &contents, folder);
    let manifest = described.manifest.clone();
    let wanted = Wanted {
        kind: described.kind,
        requests: described.requests.clone(),
        handles: described.handles,
        answers: described.answers,
        calls: described.calls,
    };
    problems.extend(contents.module_problem(folder, described.child));
    problems.extend(describe_problems(described, &contents, folder));
    let path = at(folder, PackagePath::MODULE);
    let module = contents
        .take_module()
        .and_then(|module| modules.check(&[&module]).pop())
        .map(|module| module_problems(&path, module, &wanted));
    problems.extend(module.into_iter().flatten());
    Ok(Unsealed {
        contents,
        manifest,
        problems,
    })
}

/// Checks the package at `folder` as [`seal_package`] does before signing, without needing a
/// signature, and compiles its templates. Gives its assets too.
///
/// # Errors
///
/// [`CheckError`] with every problem, the templates' among them, or what kept the folder from being
/// read.
pub fn try_templates<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    folder: &Path,
) -> Result<(Manifest, Option<T::Templates>, Assets), CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    W: ModuleReader,
    T: TemplateEngine,
{
    let Unsealed {
        contents,
        manifest,
        mut problems,
    } = unsealed((ports.files, ports.documents, ports.modules), folder)?;
    let compiled = compile_templates(ports.templates, manifest.as_ref(), &contents, folder);
    problems.extend(compiled.problems);
    match manifest.filter(|_| problems.is_empty()) {
        Some(manifest) => {
            let assets = contents.list().map_or_default(|files| Assets::of(&files));
            Ok((manifest, compiled.templates, assets))
        }
        None => Err(CheckError::Refused(Invalid::new(problems))),
    }
}

/// The list that the package at `folder` ought to have, and whether its signature fits that.
fn check<F, D, V, W, M, T>(
    ports: &CheckPorts<'_, F, D, V, W, M, T>,
    folder: &Path,
) -> Result<(FileList, Signature), CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
{
    let Unsealed {
        contents, problems, ..
    } = unsealed((ports.files, ports.documents, ports.modules), folder)?;
    let list = contents
        .list()
        .ok()
        .filter(|_| problems.is_empty())
        .ok_or_else(|| CheckError::Refused(Invalid::new(problems)))?;
    let text = list.text();
    let is_there = contents.bytes(FileRole::List) == Some(text.as_bytes());
    let signature = match contents.bytes(FileRole::Signature) {
        None => Signature::None,
        Some(signature)
            if is_there
                && ports
                    .verifier
                    .verify(SignedContent::ExtensionPackage, signature, text.as_bytes())
                    .is_ok() =>
        {
            Signature::Fits
        }
        Some(_) => Signature::DoesNotFit,
    };
    Ok((list, signature))
}
