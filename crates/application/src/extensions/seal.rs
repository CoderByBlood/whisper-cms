//! Sealing a package: writing the list of its files for its publisher to sign
//! (specs/020-extension-packages research R3).

use std::path::Path;

use domain::extension::{FileList, FileRole, PackagePath};

use super::check::{Watch, describe, describe_problems, module_problems};
use super::contents::{at, read_contents};
use super::requests::Wanted;
use super::{CheckError, CheckPorts, ModuleReader, Operation, PackageFiles, PackageSeal};
use crate::configuration::{ConfigurationFiles, Invalid, WriteError};
use crate::repository::{SignatureVerifier, SignedContent};
use crate::telemetry::Metrics;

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
pub fn seal_package<F, D, V, W, M>(
    ports: &CheckPorts<'_, F, D, V, W, M>,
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

/// The list that the package at `folder` ought to have, and whether its signature fits that.
fn check<F, D, V, W, M>(
    ports: &CheckPorts<'_, F, D, V, W, M>,
    folder: &Path,
) -> Result<(FileList, Signature), CheckError>
where
    F: PackageFiles,
    D: ConfigurationFiles,
    V: SignatureVerifier,
    W: ModuleReader,
{
    let (mut contents, mut problems) = read_contents(ports.files, folder)?;
    let described = describe(ports.documents, &contents, folder);
    let wanted = Wanted {
        requests: described.requests.clone(),
        events: described.events.clone(),
    };
    problems.extend(describe_problems(described, &contents, folder));
    let path = at(folder, PackagePath::MODULE);
    let module = contents
        .take_module()
        .and_then(|module| ports.modules.check(&[&module]).pop())
        .map(|module| module_problems(&path, module, &wanted));
    problems.extend(module.into_iter().flatten());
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
