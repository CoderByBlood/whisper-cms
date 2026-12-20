//! `whisper extension seal`: writes the list of a package's files, for its publisher to sign.

use adapter_config::PackageFolder;
use adapter_signing::namespace;
use adapter_wasm::WasmModules;
use application::extensions::{SealError, SealOutcome, seal_package};
use application::repository::SignedContent;
use application::telemetry::Metrics;
use domain::extension::PackagePath;
use serde_json::json;

use super::report::{Done, Refusal};
use super::{package_folder, ports};
use crate::cli::ExtensionSealArgs;
use crate::report::ExitStatus;

/// The key in the line that is shown, which the publisher replaces with their own.
const KEY: &str = "~/.ssh/id_ed25519";

/// The quotes of this platform's shells, and how one is written within them.
const QUOTES: (&str, &str) = if cfg!(windows) {
    ("\"", "\"\"")
} else {
    ("'", "'\\''")
};

/// What a path may have besides letters and digits without being quoted.
const PLAIN: &str = if cfg!(windows) { "/._-:\\" } else { "/._-" };

/// Seals the package.
pub fn run(args: &ExtensionSealArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let folder = package_folder(&args.folder)?;
    let sealed = seal_package(
        &ports(&WasmModules::default(), metrics),
        &PackageFolder,
        &folder,
    )
    .map_err(|error| match error {
        SealError::Check(error) => Refusal::of_check(&folder, error),
        SealError::Write(error) => {
            Refusal::new(ExitStatus::CannotCreate, "unwritable", error.to_string())
        }
    })?;
    let list = folder.join(PackagePath::LIST).display().to_string();
    let count = sealed.list.len();
    let purpose = namespace(SignedContent::ExtensionPackage);
    let line = ["ssh-keygen", "-Y", "sign", "-f", KEY, "-n", purpose, &list];
    let (outcome, text) = match sealed.outcome {
        SealOutcome::AlreadySigned => ("already_signed", "already sealed and signed\n".to_owned()),
        SealOutcome::Sealed => ("sealed", instructions(&list, count, "", purpose)),
        SealOutcome::SignatureRemoved => {
            let removed = "removed the signature, which no longer fitted; sign it again\n";
            (
                "signature_removed",
                instructions(&list, count, removed, purpose),
            )
        }
    };
    Ok(Done {
        text,
        outcome,
        fields: json!({
            "list": list,
            "files": count,
            "package": sealed.list.fingerprint().to_string(),
            "sign": line,
        }),
    })
}

/// What was written, and how to go on.
fn instructions(list: &str, count: usize, removed: &str, purpose: &str) -> String {
    format!(
        "wrote {list}, {count} files\n\
         {removed}Sign it with the publisher's key:\n\n  \
         ssh-keygen -Y sign -f {KEY} -n {purpose} {}\n\n\
         Replace {KEY} with your key. Then check the package with `whisper extension validate`.\n",
        quoted(list)
    )
}

/// `path` as a shell needs it.
fn quoted(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || PLAIN.contains(c);
    if path.chars().all(plain) {
        path.to_owned()
    } else {
        let (quote, inner) = QUOTES;
        format!("{quote}{}{quote}", path.replace(quote, inner))
    }
}
